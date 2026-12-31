//! The watch lists of a career and the notices of the players in them (see `fmlibre_core::Watch`): a file for each
//! career in the app's data folder, named as its history is, and the commands the window keeps them with. The lists are
//! looked at when the app reads the game, when the user changes one, and with every record of the players' development,
//! as the game's days go by.

use fmlibre_core::{Keeps, Notice, PlayerSummary, Watch, WatchedRow, World};
use serde::{Deserialize, Serialize};
use tauri::State;

use crate::career_file::CareerFile;
use crate::careers::clean_name;
use crate::planner::growth_edited;
use crate::{AppState, Connection, Entity, Failure, not_connected, not_found};

/// The folder in the app's data folder that keeps the watch lists of each career.
pub(crate) const WATCH_FOLDER: &str = "watch";

/// The watch lists of the career the game has loaded, and the file they are kept in.
pub(crate) type WatchFile = CareerFile<Watch>;

/// A list as the window's column of lists shows it.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ListView {
    id: u32,
    name: String,
    keeps: Option<Keeps>,
    /// The name of the club whose youngsters it keeps.
    club: Option<String>,
    count: usize,
    /// Whom the user put in it, by UID; nobody in a list that keeps itself.
    uids: Vec<u32>,
}

/// The watch lists of the career and its notices.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct WatchView {
    lists: Vec<ListView>,
    notices: Vec<Notice>,
    unread: usize,
    revision: u32,
    /// Whether lists can be kept: not in a save with no human manager.
    kept: bool,
}

/// What the window asks for every little while: how many notices are not read, and whether the lists have changed.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct WatchNews {
    unread: usize,
    revision: u32,
}

impl Connection {
    /// Calls `look` with the save as it is on the game's date: the players as `players` read them just now, or as the
    /// lists have them; `fresh` as in `World`. Nothing where the game's date is not known.
    fn with_world<T>(
        &self,
        players: Option<&[PlayerSummary]>,
        fresh: bool,
        look: impl FnOnce(&World<'_>) -> T,
    ) -> Option<T> {
        let today = self.session.game_date()?;
        let club = self.human_clubs.first().and_then(|&uid| self.clubs.get(uid));
        let own = club.and_then(|club| self.session.own_club(club, &self.players));
        let (timeline, edited) = (&self.records.timeline, growth_edited(self));
        let world = match players {
            Some(read) => World::new(today, read, timeline, own.as_ref(), &edited, fresh),
            None => World::new(today, self.players.iter(), timeline, own.as_ref(), &edited, fresh),
        };
        Some(look(&world.covered_by(&self.session.realistic())))
    }

    /// Looks for news of the players in the watch lists and of the players the game has just made (see
    /// `fmlibre_core::Watch::check`), from `players` as read just now, or from the lists the
    /// app has just read. Not while a boost holds, nor on
    /// a build whose players do not check out: nothing is recorded then either (see `take_record`). A file that cannot
    /// be written is written with the next change.
    pub(crate) fn check_watch(&mut self, players: Option<&[PlayerSummary]>) {
        self.look_for_news(players, true);
    }

    /// The same, from lists that are not `fresh` (see `World`) where they were read a while ago.
    pub(crate) fn look_for_news(&mut self, players: Option<&[PlayerSummary]>, fresh: bool) {
        if !self.records_players() || self.frozen.boosts.values().any(|boost| boost.active) {
            return;
        }
        let mut watch = self.watch.kept.clone();
        if self.with_world(players, fresh, |world| watch.check(world)).is_some() {
            self.watch.keep_found(watch);
        }
    }

    fn watch_view(&self) -> WatchView {
        let watch = &self.watch.kept;
        let rules = self.session.realistic();
        let counts = self.with_world(None, false, |world| watch.counts(world));
        let lists = watch.lists.iter().enumerate().map(|(i, list)| ListView {
            id: list.id,
            name: list.name.clone(),
            keeps: list.keeps,
            club: match list.keeps {
                Some(Keeps::Youth { club }) => self.clubs.get(club).map(|club| club.name.clone()),
                _ => None,
            },
            count: counts.as_ref().map_or(list.players.len(), |counts| counts[i]),
            uids: list.players.iter().map(|watched| watched.uid).collect(),
        });
        WatchView {
            lists: lists.collect(),
            notices: watch.told(&rules),
            unread: watch.unread(&rules),
            revision: self.watch.revision,
            kept: self.watch.is_kept(),
        }
    }

    /// Changes the lists with `change` and looks at them again, so that what is to be told of a new list or player is
    /// told at once.
    fn change_watch(
        &mut self,
        change: impl FnOnce(&Connection, &mut Watch) -> Result<(), Failure>,
    ) -> Result<WatchView, Failure> {
        if !self.watch.is_kept() {
            return Err(Failure::new("career.none", "This save has no human manager."));
        }
        let mut watch = self.watch.kept.clone();
        change(self, &mut watch)?;
        self.watch.keep(watch).map_err(|err| Failure::new("watch.files", err.to_string()))?;
        self.look_for_news(None, false);
        Ok(self.watch_view())
    }
}

/// No list with that number: it was deleted meanwhile, or never was.
fn no_list(list: u32) -> Failure {
    Failure::new("watch.noList", format!("There is no watch list {list}."))
}

/// The app keeps no more lists, or no more players in one.
fn full() -> Failure {
    Failure::new("watch.full", "That is as many lists, or players in a list, as the app keeps.")
}

/// Puts all of `players` in the list, or fails where it has no room for them. Each with the ability the game holds,
/// which his row may keep from the user (see `fmlibre_core::RealisticRules`): it is what he has gained since that is
/// told.
fn add_all(connection: &Connection, watch: &mut Watch, list: u32, players: Vec<&PlayerSummary>) -> Result<(), Failure> {
    let uids: Vec<u32> = players.iter().map(|player| player.uid).collect();
    let as_he_is = |player: &PlayerSummary| {
        let current_ability = connection.session.true_ability(player);
        PlayerSummary { current_ability, ..player.clone() }
    };
    let players: Vec<PlayerSummary> = players.into_iter().map(as_he_is).collect();
    watch.add(list, &players, connection.session.game_date()).ok_or_else(|| no_list(list))?;
    if uids.iter().all(|&uid| watch.holding(uid).contains(&list)) { Ok(()) } else { Err(full()) }
}

/// A list's name as it is kept (see `careers::clean_name`).
fn list_name(name: &str) -> Result<String, Failure> {
    clean_name(name).ok_or_else(|| Failure::new("watch.noName", "A list needs a name."))
}

/// The watch lists of the career and its notices, the newest first.
#[tauri::command(async)]
pub(crate) fn watch_lists(state: State<'_, AppState>) -> Result<WatchView, Failure> {
    let guard = state.lock()?;
    Ok(guard.as_ref().ok_or_else(not_connected)?.watch_view())
}

/// How many notices are not read and how often the lists have changed: asked every little while, so that the window
/// shows a notice soon after the game's days have brought it.
#[tauri::command(async)]
pub(crate) fn watch_news(state: State<'_, AppState>) -> Result<WatchNews, Failure> {
    let guard = state.lock()?;
    let connection = guard.as_ref().ok_or_else(not_connected)?;
    let watch = &connection.watch;
    Ok(WatchNews { unread: watch.kept.unread(&connection.session.realistic()), revision: watch.revision })
}

/// The players of the watch list `list` as they are now, with what has changed since they were put in it.
#[tauri::command(async)]
pub(crate) fn watch_list(state: State<'_, AppState>, list: u32) -> Result<Vec<WatchedRow>, Failure> {
    let guard = state.lock()?;
    let connection = guard.as_ref().ok_or_else(not_connected)?;
    let rows = connection.with_world(None, false, |world| connection.watch.kept.rows(list, world));
    rows.unwrap_or_else(|| connection.watch.kept.list(list).map(|_| Vec::new())).ok_or_else(|| no_list(list))
}

/// Makes a watch list, with the players `uids` in it, or one that keeps itself.
#[tauri::command(async)]
pub(crate) fn create_watch_list(
    state: State<'_, AppState>,
    name: String,
    keeps: Option<Keeps>,
    uids: Vec<u32>,
) -> Result<WatchView, Failure> {
    let mut guard = state.lock()?;
    let connection = guard.as_mut().ok_or_else(not_connected)?;
    let name = list_name(&name)?;
    connection.change_watch(|connection, watch| {
        let id = watch.create(name, keeps).ok_or_else(full)?;
        let players: Vec<_> = uids.iter().filter_map(|&uid| connection.players.get(uid)).collect();
        if players.is_empty() { Ok(()) } else { add_all(connection, watch, id, players) }
    })
}

#[tauri::command(async)]
pub(crate) fn rename_watch_list(state: State<'_, AppState>, list: u32, name: String) -> Result<WatchView, Failure> {
    let mut guard = state.lock()?;
    let connection = guard.as_mut().ok_or_else(not_connected)?;
    let name = list_name(&name)?;
    connection.change_watch(|_, watch| {
        watch.list_mut(list).ok_or_else(|| no_list(list))?.name = name;
        Ok(())
    })
}

/// Deletes a watch list, and its notices with it.
#[tauri::command(async)]
pub(crate) fn delete_watch_list(state: State<'_, AppState>, list: u32) -> Result<WatchView, Failure> {
    let mut guard = state.lock()?;
    let connection = guard.as_mut().ok_or_else(not_connected)?;
    connection.change_watch(|_, watch| if watch.delete(list) { Ok(()) } else { Err(no_list(list)) })
}

/// Which way `watch_players` moves players.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) enum WatchStep {
    Add,
    Remove,
}

/// Puts the players `uids` in the watch list `list`, or takes them out.
#[tauri::command(async)]
pub(crate) fn watch_players(
    state: State<'_, AppState>,
    list: u32,
    uids: Vec<u32>,
    step: WatchStep,
) -> Result<WatchView, Failure> {
    let mut guard = state.lock()?;
    let connection = guard.as_mut().ok_or_else(not_connected)?;
    connection.change_watch(|connection, watch| {
        if step == WatchStep::Remove {
            watch.remove(list, &uids);
            return Ok(());
        }
        let find = |&uid: &u32| connection.players.get(uid).ok_or_else(|| not_found(Entity::Player, uid));
        let players = uids.iter().map(find).collect::<Result<Vec<_>, _>>()?;
        add_all(connection, watch, list, players)
    })
}

/// Marks the notices `ids` as read, or all of them when none are given; with `clear`, forgets all of them.
#[tauri::command(async)]
pub(crate) fn read_notices(
    state: State<'_, AppState>,
    ids: Option<Vec<u32>>,
    clear: bool,
) -> Result<WatchView, Failure> {
    let mut guard = state.lock()?;
    let connection = guard.as_mut().ok_or_else(not_connected)?;
    connection.change_watch(|_, watch| {
        if clear {
            watch.notices.clear();
        } else {
            watch.mark_read(ids.as_deref());
        }
        Ok(())
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_earlier_career_s_lists_come_before_those_made_already() {
        let folder = std::env::temp_dir().join(format!("fmlibre-watch-{}", std::process::id()));
        let named = |name: &str| {
            let mut watch = Watch::default();
            watch.create(name.to_owned(), None).expect("a list");
            watch
        };
        let names = |file: &WatchFile| file.kept.lists.iter().map(|list| list.name.clone()).collect::<Vec<_>>();
        WatchFile::open(Some(&folder), Some("Steam:3")).keep(named("Earlier")).expect("written");
        let mut file = WatchFile::open(Some(&folder), Some("Steam:4"));
        file.keep(named("New")).expect("written");
        file.continue_from(&folder.join("Steam-3.json"), Watch::take_lists).expect("continued");
        assert_eq!(names(&file), ["Earlier", "New"]);
        assert_ne!(file.kept.lists[0].id, file.kept.lists[1].id);
        assert_eq!(names(&WatchFile::open(Some(&folder), Some("Steam:4"))), ["Earlier", "New"]);
        assert!(!folder.join("Steam-3.json").exists());
        let _ = std::fs::remove_dir_all(folder);
    }

    #[test]
    fn a_list_is_named() {
        assert_eq!(list_name("  January targets ").expect("a name"), "January targets");
        assert_eq!(list_name("  ").unwrap_err().code, "watch.noName");
    }
}
