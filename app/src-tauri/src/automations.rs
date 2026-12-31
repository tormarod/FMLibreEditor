//! The career's automations (see [`fmlibre_core::Automations`]), kept in the app's data folder, a file for each career.
//! The app runs those that are due by itself, every few seconds asking for one thing first: that the game stands still.
//! While it works on its next day it goes through the very lists a run would change.
//!
//! A run changes the game as the user's own hand would, one batch in the change log under the automation's name.

use std::path::Path;
use std::time::{Duration, Instant};

use fmlibre_core::{
    Automation, AutomationDraft, AutomationError, Automations, Calendar, ChangeGroup, ClubSummary, FmDate, Job, Places,
    PlayerSummary, Refusal, Run, Session, StaffSummary, TeamStep, Told, When,
};
use serde::Serialize;
use tauri::{AppHandle, Manager, State};

use crate::career_file::{CareerFile, career_file_name};
use crate::named_list::clean_name;
use crate::packages::{Origin, OriginKind, PackagePreview};
use crate::{
    AppState, Background, ClubIndex, Connection, DataFolders, Entity, Failure, FrozenFile, LoggedChange, MassReport,
    PlayerIndex, StaffIndex, TeamAction, TeamReport, not_connected, now_ms, read_fixtures_beside, run_steps,
};

/// The folder in the app's data folder that keeps the careers' automations.
pub(crate) const AUTOMATIONS_FOLDER: &str = "automations";

/// How often the app looks whether one is due.
pub(crate) const AUTOMATION_EVERY: Duration = Duration::from_secs(2);

/// How long the game must have been on the same day for it to stand still, and how long tells it without what the
/// processor says. After a day's date has changed the game works on for some three seconds, measured on FM 27.2.1.
const STILL_FOR: Duration = Duration::from_secs(5);
const STILL_WITHOUT_CPU: Duration = Duration::from_secs(90);

/// The processor time the game takes while it waits for the user, in cores: 0.4 at the most there, against 0.8 to 2.2
/// while it works on a day. How many measures in a row must find it so, and the time each is over at the least: the
/// system counts it in steps of some 16 ms.
const IDLE_CORES: f64 = 0.6;
const IDLE_LOOKS: u32 = 2;
const MEASURE_FOR: Duration = Duration::from_secs(1);

/// The first day of a season where the game's rules do not tell it: 1 July.
const USUAL_SEASON: (u8, u8) = (7, 1);

/// The first team of a club, in its list of teams.
const FIRST_TEAM: usize = 0;

/// The automations of the career the game has loaded, and the file they are kept in.
pub(crate) type AutomationFile = CareerFile<Automations>;

/// What tells whether the game stands still.
#[derive(Default)]
pub(crate) struct Pulse {
    /// The game's day, and since when it has been.
    day: Option<(FmDate, Instant)>,
    /// The processor time the game had used when it was last measured.
    used: Option<(Duration, Instant)>,
    /// How many measures in a row found it idle.
    idle: u32,
}

impl Pulse {
    /// The game is on `day` and has used `cpu` of the processor since it started, none where that cannot be read.
    /// Whether it stands still.
    fn beat(&mut self, day: FmDate, cpu: Option<Duration>, now: Instant) -> bool {
        let since = match self.day {
            Some((known, since)) if known == day => since,
            _ => {
                self.day = Some((day, now));
                self.idle = 0;
                now
            }
        };
        if self.used.is_none_or(|(_, at)| now - at >= MEASURE_FOR) {
            let before = std::mem::replace(&mut self.used, cpu.map(|cpu| (cpu, now)));
            if let Some(((cpu, _), (last, at))) = self.used.zip(before) {
                let cores = cpu.saturating_sub(last).as_secs_f64() / (now - at).as_secs_f64();
                self.idle = if cores <= IDLE_CORES { self.idle + 1 } else { 0 };
            }
        }
        let still = now - since;
        (still >= STILL_FOR && self.idle >= IDLE_LOOKS) || still >= STILL_WITHOUT_CPU
    }
}

/// Everyone and every club of the save on `day`, read again.
struct Lists {
    day: FmDate,
    players: Vec<PlayerSummary>,
    staff: Vec<StaffSummary>,
    clubs: Vec<ClubSummary>,
}

/// Reads them at the same time, as connecting does; none when one of them cannot be read.
fn read_lists(session: &Session, day: FmDate) -> Option<Lists> {
    let (players, staff, clubs) = std::thread::scope(|scope| {
        let staff = scope.spawn(|| session.staff());
        let clubs = scope.spawn(|| session.clubs());
        (session.players(), staff.join(), clubs.join())
    });
    Some(Lists { day, players: players.ok()?, staff: staff.ok()?.ok()?, clubs: clubs.ok()?.ok()? })
}

/// What a run came to.
#[derive(Default)]
struct Done {
    changed: usize,
    failed: usize,
    /// The first reason something was left undone.
    refused: Option<Failure>,
}

impl From<Failure> for Refusal {
    fn from(failure: Failure) -> Self {
        let params = failure.params.into_iter().map(|(name, value)| (name.to_owned(), value)).collect();
        Refusal { code: failure.code.to_owned(), params, message: failure.message }
    }
}

/// The step of a club's team actions that a step of an automation is; none for a boost, which is no change of its own.
fn action_of(step: TeamStep) -> Option<TeamAction> {
    Some(match step {
        TeamStep::Refresh => TeamAction::Refresh,
        TeamStep::Heal => TeamAction::Heal,
        TeamStep::LiftBans => TeamAction::LiftBans,
        TeamStep::Inspire => TeamAction::Inspire,
        TeamStep::MaxCohesion => TeamAction::MaxCohesion,
        TeamStep::MaxTactics => TeamAction::MaxTactics,
        TeamStep::Boost => return None,
    })
}

impl Connection {
    /// The game's day, where the app may run automations now and has any to see to: not while the lists are of another
    /// save than the one the game has loaded.
    fn automations_day(&self) -> Option<FmDate> {
        let (session, kept) = (&self.session, &self.automations.kept);
        let may =
            !kept.list.is_empty() && session.process.can_write() && session.writes_allowed() && !session.save_changed();
        may.then(|| session.game_date()).flatten().filter(|&today| kept.any_on() || kept.is_ahead_of(today))
    }

    /// The career's own days from `today` on. Those of its matches are among them once the game's matches have been
    /// read on that day (see [`read_fixtures_beside`]).
    fn calendar(&self, today: FmDate) -> Calendar {
        let clubs: Vec<&ClubSummary> = self.human_clubs.iter().filter_map(|&uid| self.clubs.get(uid)).collect();
        let turn = clubs.iter().find_map(|club| self.session.season_turn_of_club(club.address));
        // The game is still busy with the old season on the day the seasons turn.
        let season = turn.map_or(USUAL_SEASON, |(month, day)| {
            let first = FmDate { year: today.year, month, day }.plus_days(1);
            (first.month, first.day)
        });
        let mut matches = Vec::new();
        if let Some((_, Some(fixtures))) = self.fixtures.as_ref().filter(|(day, _)| *day == today) {
            for club in clubs {
                if let Ok(team) = self.session.team_object(club, FIRST_TEAM) {
                    matches.extend(fixtures.days_of(team).filter(|&day| day >= today));
                }
            }
            matches.sort_unstable();
            matches.dedup();
        }
        Calendar { season: Some(season), matches }
    }

    /// The day the lists are to be read again for: today's, where they were read on another.
    fn wants_lists(&self) -> Option<FmDate> {
        let today = self.session.game_date().filter(|_| !self.session.save_changed())?;
        (self.lists_day != Some(today)).then_some(today)
    }

    /// Puts `lists`, read just now, in place of the ones the connection has: the game has moved on since.
    fn take_lists(&mut self, lists: Lists) {
        let Lists { day, players, staff, clubs } = lists;
        self.lists_day = Some(day);
        self.human_clubs = staff.iter().filter(|member| member.is_human).filter_map(|member| member.club_uid).collect();
        self.players = PlayerIndex::new(players);
        self.staff = StaffIndex::new(staff);
        self.clubs = ClubIndex::new(clubs);
        // What was read into the rows, or found in them, is to be read anew when it is next asked for.
        (self.relations_read, self.medical_read, self.season) = (false, false, None);
        self.people = std::cell::OnceCell::new();
        self.orders.clear();
        self.writes += 1;
        self.cover_lists();
    }

    /// Runs the automation `id` on `today`, and notes in its history what came of it.
    fn run_automation(&mut self, path: Option<&Path>, id: u32, today: FmDate) -> Result<Run, Failure> {
        let mut kept = self.automations.kept.clone();
        // No two runs at the same moment, by which the change log tells whose a change is.
        let last = kept.list.iter().flat_map(|automation| &automation.runs).map(|run| run.at).max();
        let mut run = Run::on(today, now_ms().max(last.map_or(0, |last| last + 1)));
        let automation = kept.get_mut(id)?;
        let done = match &automation.job {
            Job::Contracts { .. } => {
                let places = Places::new(&self.clubs, &self.human_clubs);
                let ending = automation.contracts(self.players.iter(), &places, today);
                automation.tell(&ending, &mut run);
                if run.count > 0 {
                    let mut watch = self.watch.kept.clone();
                    watch.tell_contracts(&automation.name, &run);
                    self.watch.keep_found(watch);
                }
                Ok(Done::default())
            }
            Job::Unfreeze => Ok(Done { changed: self.unfreeze_all(path), ..Done::default() }),
            Job::Team { steps } => self.run_team(path, automation, steps, run.at),
            Job::Keep { .. } | Job::Money { .. } | Job::Template { .. } => self.run_changes(path, automation, run.at),
        };
        self.origin = None;
        let done = done.unwrap_or_else(|refused| Done { refused: Some(refused), ..Done::default() });
        (run.changed, run.failed, run.refusal) = (done.changed, done.failed, done.refused.map(Refusal::from));
        automation.note(run.clone());
        self.automations.keep_found(kept);
        Ok(run)
    }

    /// The changes of the values of those `automation` is for, as one batch.
    fn run_changes(&mut self, path: Option<&Path>, automation: &Automation, at: u64) -> Result<Done, Failure> {
        let Some(package) = automation.package() else { return Ok(Done::default()) };
        let plan = self.plan_for_save(&package).map_err(of_an_automation)?;
        // What the editor changes of nobody in this version of the game.
        let values = plan.parts.iter().flat_map(|part| &part.closed).map(|left| {
            let skipped = &left.skipped;
            Failure { code: skipped.code, params: skipped.params.clone(), message: skipped.reason.clone() }
        });
        let steps = plan.parts.iter().flat_map(|part| &part.left).map(|left| Failure {
            code: left.code,
            params: left.params.clone(),
            message: left.reason.clone(),
        });
        let closed = values.chain(steps).next();
        let name = automation.name.clone();
        let origin = Origin { kind: OriginKind::Automation, name, run: Some(at), passing: false };
        let report = self.write_package(path, plan, origin);
        let failed = report.failed.len();
        let refused = report.failed.into_iter().next().map(|failure| failure.error);
        Ok(Done { changed: report.applied, failed, refused: refused.or(closed) })
    }

    /// Does `steps` for the first team of each club the user's managers run, as one batch.
    ///
    /// The game takes most of what they give back day by day, so the next run writes the same again: the change log
    /// lists only the last run, for its undo, and the career's history none.
    fn run_team(
        &mut self,
        path: Option<&Path>,
        automation: &Automation,
        steps: &[TeamStep],
        at: u64,
    ) -> Result<Done, Failure> {
        let clubs = self.human_clubs.clone();
        if clubs.is_empty() {
            return Err(Failure::new("automation.noClub", "None of the save's human managers runs a club."));
        }
        let name = automation.name.clone();
        self.origin = Some(Origin { kind: OriginKind::Automation, name, run: Some(at), passing: true });
        let actions: Vec<TeamAction> = steps.iter().copied().filter_map(action_of).collect();
        let batch = self.fresh_id();
        let mut done = Done::default();
        let refuse = |done: &mut Done, reason: Failure| {
            done.refused.get_or_insert(reason);
        };
        for uid in clubs {
            let Some(club) = self.clubs.get(uid).cloned() else { continue };
            let team = match self.session.club_team_at(&club, FIRST_TEAM, &self.players) {
                Ok(team) => team,
                Err(err) => {
                    refuse(&mut done, err.into());
                    continue;
                }
            };
            // Refused once, not once for every player, while the user keeps it closed.
            let report = match self.refuse_closed(ChangeGroup::Fitness) {
                Err(closed) if !actions.is_empty() => {
                    refuse(&mut done, closed);
                    TeamReport::from(MassReport { batch, applied: 0, failed: Vec::new() })
                }
                _ => run_steps(self, Some((&club, FIRST_TEAM)), &team.players, batch, &actions),
            };
            done.changed += report.report.applied;
            done.failed += report.report.failed.len();
            // Nobody to heal is as it should be.
            let skipped = report.skipped.into_iter().map(|step| step.reason);
            let failed = report.report.failed.into_iter().map(|failure| failure.error);
            failed
                .chain(skipped.filter(|reason| reason.code != "team.nobodyInjured"))
                .for_each(|reason| refuse(&mut done, reason));
            if steps.contains(&TeamStep::Boost) {
                let members: Vec<u32> = team.players.iter().map(|member| member.uid).collect();
                let boosted = match self.match_day(uid, FIRST_TEAM) {
                    Ok(day) if day.today => self.boost_players(path, &members, true),
                    Ok(_) => Err(Failure::new("boost.noMatch", "this team plays no match today")),
                    Err(err) => Err(err),
                };
                match boosted {
                    Ok(report) => {
                        done.changed += report.changed;
                        done.failed += report.failed.len();
                        report.failed.into_iter().for_each(|failure| refuse(&mut done, failure.error));
                    }
                    Err(reason) => refuse(&mut done, reason),
                }
            }
        }
        make_way(&mut self.log, &automation.runs, at);
        Ok(done)
    }

    /// Changes the career's automations with `change` and keeps them.
    fn change_automations(
        &mut self,
        change: impl FnOnce(&mut Automations) -> Result<(), AutomationError>,
    ) -> Result<(), Failure> {
        if !self.automations.is_kept() {
            let message = "Automations are kept for a career, and this save has no human manager.";
            return Err(Failure::new("automation.noCareer", message));
        }
        let mut kept = self.automations.kept.clone();
        change(&mut kept)?;
        self.automations.keep(kept).map_err(|err| {
            let message = format!("The automations could not be saved: {err}");
            Failure::new("automation.files", message).with("reason", err)
        })
    }

    /// The career's automations as the window shows them.
    fn automation_view(&self) -> AutomationView {
        let today = self.session.game_date();
        let calendar = today.map(|today| self.calendar(today));
        let row = |automation: &Automation| AutomationRow {
            next: today.zip(calendar.as_ref()).and_then(|(today, calendar)| automation.next(today, calendar)),
            over: automation.is_over(),
            written: written_by(&self.log, &automation.runs),
            automation: automation.clone(),
        };
        AutomationView {
            automations: self.automations.kept.list.iter().map(row).collect(),
            today,
            revision: self.automations.revision,
            kept: self.automations.is_kept(),
            club: !self.human_clubs.is_empty(),
            file_known: self.file.is_some(),
        }
    }
}

/// The run that `logged` is a change of, where one of an automation wrote it.
fn run_of(logged: &LoggedChange) -> Option<(&Origin, u64)> {
    let origin = logged.origin.as_ref()?;
    Some((origin, origin.run?))
}

/// Takes the passing changes of `runs` (see `Origin::passing`), an automation's earlier ones, out of `log`, once it
/// ends with some of the run at `at`.
pub(crate) fn make_way(log: &mut Vec<LoggedChange>, runs: &[Run], at: u64) {
    if log.last().and_then(run_of).is_some_and(|(_, run)| run == at) {
        log.retain(|logged| {
            let earlier =
                |(origin, run): (&Origin, u64)| origin.passing && run != at && runs.iter().any(|known| known.at == run);
            !run_of(logged).is_some_and(earlier)
        });
    }
}

/// What `log` has of the changes of each of `runs`.
pub(crate) fn written_by(log: &[LoggedChange], runs: &[Run]) -> Vec<Written> {
    let mut written: Vec<Written> = Vec::new();
    for logged in log {
        let Some(((_, run), batch)) = run_of(logged).zip(logged.batch) else { continue };
        if !runs.iter().any(|known| known.at == run) {
            continue;
        }
        let at = written.iter().position(|known| known.run == run).unwrap_or_else(|| {
            written.push(Written { run, batch, standing: 0, undoable: 0 });
            written.len() - 1
        });
        if logged.undone_at.is_none() {
            written[at].standing += 1;
            written[at].undoable += usize::from(logged.undoable);
        }
    }
    written
}

/// `failure` of a package, said of an automation's one group.
fn of_an_automation(failure: Failure) -> Failure {
    if failure.code != "package.tooMany" {
        return failure;
    }
    let param = |name: &str| failure.params.get(name).cloned().unwrap_or_default();
    let (count, limit) = (param("count"), param("limit"));
    let message = format!("It would be for {count} at once; {limit} is the most.");
    Failure::new("automation.tooMany", message).with("count", count).with("limit", limit)
}

/// One look at the career's automations: those that are due are run once the game stands still.
pub(crate) fn take_turn(app: &AppHandle, pulse: &mut Pulse) {
    let state = app.state::<AppState>();
    let with = |take: &mut dyn FnMut(&mut Connection)| {
        if let Ok(mut guard) = state.lock()
            && let Some(connection) = guard.as_mut()
        {
            take(connection);
        }
    };
    // The game's day, if it stands still on it and the automations have not been seen to on it.
    let look = |pulse: &mut Pulse| {
        let mut seen = None;
        with(&mut |connection| {
            seen = connection.automations_day().map(|today| {
                let still = pulse.beat(today, connection.session.process.cpu_time().ok(), Instant::now());
                let seen_to = connection.seen_to == Some((today, connection.automations.revision));
                (still && !seen_to).then_some(today)
            });
        });
        seen.unwrap_or_else(|| {
            *pulse = Pulse::default();
            None
        })
    };
    let Some(today) = look(pulse) else { return };

    let mut asks = false;
    with(&mut |connection| {
        if connection.automations.kept.is_ahead_of(today) {
            let mut kept = connection.automations.kept.clone();
            kept.go_back(today);
            connection.automations.keep_found(kept);
        }
        asks = connection.automations.kept.ask_for_matches(today);
    });
    if asks {
        read_fixtures_beside(&state);
    }
    let mut due = Vec::new();
    with(&mut |connection| {
        let calendar = connection.calendar(today);
        let mut kept = connection.automations.kept.clone();
        due = kept.due(today, &calendar);
        connection.automations.keep_found(kept);
        if due.is_empty() {
            connection.seen_to = Some((today, connection.automations.revision));
        }
    });
    if due.is_empty() {
        return;
    }
    // What a run is for is found in the lists, which are of the day the app read them.
    state.read_beside(Connection::wants_lists, read_lists, Connection::take_lists);
    // Reading them took a moment, in which the user may have gone on with the game.
    if look(pulse) != Some(today) {
        return;
    }
    let started = Instant::now();
    let file = app.state::<FrozenFile>();
    with(&mut |connection| {
        // Lists that could not be read: they are due again once the game has stood still that long again.
        if connection.lists_day != Some(today) {
            *pulse = Pulse::default();
            return;
        }
        for &id in &due {
            // One switched off or deleted a moment ago is not there to run.
            let on = connection.automations.kept.get(id).is_some_and(|automation| automation.on);
            if on {
                let _ = connection.run_automation(file.0.as_deref(), id, today);
            }
        }
        connection.seen_to = Some((today, connection.automations.revision));
    });
    app.state::<Background>().automations.note(started.elapsed());
}

/// An automation as the window shows it.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct AutomationRow {
    #[serde(flatten)]
    automation: Automation,
    /// The next day it runs on; none for one that is off or over, or whose day the game does not tell yet.
    #[serde(skip_serializing_if = "Option::is_none")]
    next: Option<FmDate>,
    /// Whether it is of a single day, and has run on it.
    over: bool,
    /// What the change log has of its runs, for their undo.
    written: Vec<Written>,
}

/// What the change log has of the changes of one run.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Written {
    /// The run, by its moment (see `fmlibre_core::Run`).
    pub(crate) run: u64,
    /// The mass edit that `undo_batch` takes back.
    pub(crate) batch: u32,
    /// How many of its changes are not undone, and how many of those Undo can take back.
    pub(crate) standing: usize,
    pub(crate) undoable: usize,
}

/// The career's automations.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct AutomationView {
    automations: Vec<AutomationRow>,
    /// The game's day.
    today: Option<FmDate>,
    revision: u32,
    /// Whether any can be kept: not in a save with no human manager.
    kept: bool,
    /// Whether the user runs a club, whose first team and matches some of them are about.
    club: bool,
    /// Whether the save's file is known: where it is not, they start switched off (see [`open_automations`]).
    file_known: bool,
}

/// What an automation would do if it ran now, and when it first does.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct AutomationPlan {
    #[serde(skip_serializing_if = "Option::is_none")]
    next: Option<FmDate>,
    /// For one that changes values: what of whom.
    #[serde(skip_serializing_if = "Option::is_none")]
    changes: Option<PackagePreview>,
    /// For another, how much there is to do: the contracts to tell of, the players of the team, or the freezes to end.
    #[serde(skip_serializing_if = "Option::is_none")]
    count: Option<usize>,
    /// The first of the players whose contracts it would tell of (see `fmlibre_core::Run::players`).
    players: Vec<Told>,
}

/// Runs `answer` with the connection on a thread of its own, off the window's, once the game's matches are read for the
/// day if `matches` says that the answer needs them.
async fn answer<T: Send + 'static>(
    app: AppHandle,
    matches: impl FnOnce(&Connection) -> bool + Send + 'static,
    answer: impl FnOnce(&mut Connection) -> Result<T, Failure> + Send + 'static,
) -> Result<T, Failure> {
    tauri::async_runtime::spawn_blocking(move || -> Result<T, Failure> {
        let state = app.state::<AppState>();
        let needs = state.lock()?.as_ref().is_some_and(matches);
        if needs {
            read_fixtures_beside(&state);
        }
        let mut guard = state.lock()?;
        answer(guard.as_mut().ok_or_else(not_connected)?)
    })
    .await?
}

/// Whether the career has an automation whose next day only the game's matches tell.
fn waits_for_matches(connection: &Connection) -> bool {
    connection.automations.kept.list.iter().any(|automation| automation.on && automation.when == When::Match)
}

/// The career's automations, in the order they were made.
#[tauri::command]
pub(crate) async fn automations(app: AppHandle) -> Result<AutomationView, Failure> {
    answer(app, waits_for_matches, |connection| Ok(connection.automation_view())).await
}

/// What the window asks every few seconds: a number that moves on whenever the automations change (see `automations`).
#[tauri::command(async)]
pub(crate) fn automation_news(state: State<'_, AppState>) -> Result<u32, Failure> {
    let guard = state.lock()?;
    Ok(guard.as_ref().ok_or_else(not_connected)?.automations.revision)
}

/// `draft` checked for this save (see [`AutomationDraft::check`]), under a name that a line of text holds.
fn checked(connection: &Connection, mut draft: AutomationDraft) -> Result<AutomationDraft, Failure> {
    draft.name = clean_name(&draft.name).unwrap_or_default();
    draft.check(connection.session.game_date(), |entity: Entity| connection.session.fields(entity))?;
    Ok(draft)
}

/// Keeps `draft`, as a new automation, which is on, or as an edit of the one whose number it has.
#[tauri::command]
pub(crate) async fn keep_automation(app: AppHandle, draft: AutomationDraft) -> Result<AutomationView, Failure> {
    let waits = draft.when == When::Match;
    answer(
        app,
        move |connection| waits || waits_for_matches(connection),
        move |connection| {
            let draft = checked(connection, draft)?;
            let today = connection.session.game_date();
            connection.change_automations(|kept| kept.keep(draft, today).map(|_| ()))?;
            Ok(connection.automation_view())
        },
    )
    .await
}

/// Switches the automation `id` on or off.
#[tauri::command]
pub(crate) async fn switch_automation(app: AppHandle, id: u32, on: bool) -> Result<AutomationView, Failure> {
    answer(app, waits_for_matches, move |connection| {
        let today = connection.session.game_date();
        connection.change_automations(|kept| kept.switch(id, on, today))?;
        Ok(connection.automation_view())
    })
    .await
}

/// Switches every automation of the career off.
#[tauri::command]
pub(crate) async fn stop_automations(app: AppHandle) -> Result<AutomationView, Failure> {
    let none = |_: &Connection| false;
    answer(app, none, |connection| {
        connection.change_automations(|kept| {
            kept.stop();
            Ok(())
        })?;
        Ok(connection.automation_view())
    })
    .await
}

/// Deletes the automation `id` with its history.
#[tauri::command]
pub(crate) async fn delete_automation(app: AppHandle, id: u32) -> Result<AutomationView, Failure> {
    answer(app, waits_for_matches, move |connection| {
        connection.change_automations(|kept| kept.delete(id))?;
        Ok(connection.automation_view())
    })
    .await
}

/// What a run the user asked for came to, and the automations with it.
#[derive(Serialize)]
pub(crate) struct AutomationRan {
    run: Run,
    view: AutomationView,
}

/// Runs the automation `id` now, whatever its day and whether it is on or off.
#[tauri::command]
pub(crate) async fn run_automation(
    app: AppHandle,
    file: State<'_, FrozenFile>,
    id: u32,
) -> Result<AutomationRan, Failure> {
    let path = file.0.clone();
    let handle = app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        handle.state::<AppState>().read_beside(Connection::wants_lists, read_lists, Connection::take_lists)
    })
    .await?;
    answer(app, waits_for_matches, move |connection| {
        connection.refuse_after_load()?;
        let today = connection.session.game_date();
        let today = today.ok_or_else(|| Failure::new("automation.noDate", "The game's date cannot be read."))?;
        let run = connection.run_automation(path.as_deref(), id, today)?;
        Ok(AutomationRan { run, view: connection.automation_view() })
    })
    .await
}

/// What `draft` would do if it ran now, and when it first does. Refused as [`keep_automation`] refuses it.
#[tauri::command]
pub(crate) async fn plan_automation(app: AppHandle, draft: AutomationDraft) -> Result<AutomationPlan, Failure> {
    let waits = draft.when == When::Match;
    answer(
        app,
        move |_| waits,
        move |connection| {
            let mut planned = connection.automations.kept.clone();
            let today = connection.session.game_date();
            let id = planned.keep(checked(connection, draft)?, today)?;
            planned.switch(id, true, today)?;
            let automation = planned.get_mut(id)?;
            let mut plan = AutomationPlan {
                next: today.and_then(|today| automation.next(today, &connection.calendar(today))),
                changes: None,
                count: None,
                players: Vec::new(),
            };
            if let Some(package) = automation.package() {
                let planned = connection.plan_for_save(&package).map_err(of_an_automation)?;
                plan.changes = Some(PackagePreview::of(0, &planned));
            }
            match automation.job {
                Job::Contracts { .. } => {
                    if let Some(today) = today {
                        let places = Places::new(&connection.clubs, &connection.human_clubs);
                        let ending = automation.contracts(connection.players.iter(), &places, today);
                        let mut run = Run::on(today, 0);
                        automation.tell(&ending, &mut run);
                        (plan.count, plan.players) = (Some(run.count), run.players);
                    }
                }
                Job::Team { .. } => {
                    let mut size = 0;
                    for club in connection.human_clubs.iter().filter_map(|&uid| connection.clubs.get(uid)) {
                        size += connection.session.club_team_at(club, FIRST_TEAM, &connection.players)?.players.len();
                    }
                    plan.count = Some(size);
                }
                Job::Unfreeze => plan.count = Some(connection.freezes()),
                Job::Keep { .. } | Job::Money { .. } | Job::Template { .. } => {}
            }
            Ok(plan)
        },
    )
    .await
}

/// The automations of the career `save`, as it is opened: where the save's file is not known, which tells the career
/// from a copy of it, they start switched off, for the user to say whose they are.
pub(crate) fn open_automations(folders: &DataFolders, save: Option<&str>, file_known: bool) -> AutomationFile {
    let mut file = AutomationFile::open(folders.automations.as_deref(), save);
    if !file_known {
        file.kept.stop();
    }
    file
}

/// How many automations the career `save` has, as its file in `folder` lists them.
pub(crate) fn automations_of(folder: &Path, save: &str) -> usize {
    let kept = std::fs::read(folder.join(career_file_name(save))).ok();
    kept.and_then(|bytes| serde_json::from_slice::<Automations>(&bytes).ok()).map_or(0, |kept| kept.list.len())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::test_folder;

    #[test]
    fn automations_start_switched_off_where_the_save_s_file_is_not_known() {
        let folder = test_folder("automations");
        let folders = DataFolders { automations: Some(folder.clone()), ..DataFolders::default() };
        let mut file = open_automations(&folders, Some("Steam:1"), true);
        let mut kept = file.kept.clone();
        let job = Job::Team { steps: vec![TeamStep::Refresh] };
        let draft =
            AutomationDraft { id: None, name: "Mine".to_owned(), when: When::Day, job, whom: Default::default() };
        kept.keep(draft, None).expect("kept");
        file.keep(kept).expect("written");
        assert!(open_automations(&folders, Some("Steam:1"), true).kept.any_on());
        let held = open_automations(&folders, Some("Steam:1"), false);
        assert_eq!((held.kept.list.len(), held.kept.any_on()), (1, false));
        // Another career is offered to go on with them.
        assert_eq!((automations_of(&folder, "Steam:1"), automations_of(&folder, "Steam:2")), (1, 0));
        let _ = std::fs::remove_dir_all(folder);
    }

    #[test]
    fn the_game_stands_still_once_its_day_and_its_processor_time_do() {
        let start = Instant::now();
        let at = |seconds: u64| start + Duration::from_secs(seconds);
        let day = |day: u8| FmDate { year: 2033, month: 10, day };
        let used = |millis: u64| Some(Duration::from_millis(millis));
        let mut pulse = Pulse::default();
        // A day the game is still at work on, 1.5 cores for four seconds, then waits: 0.2 cores.
        assert!(!pulse.beat(day(15), used(0), at(0)));
        assert!(!pulse.beat(day(15), used(3_000), at(2)));
        assert!(!pulse.beat(day(15), used(6_000), at(4)));
        assert!(!pulse.beat(day(15), used(6_400), at(6)));
        assert!(pulse.beat(day(15), used(6_800), at(8)));
        // The next day begins: however idle it is, the first few seconds do not count.
        assert!(!pulse.beat(day(16), used(7_200), at(10)));
        assert!(!pulse.beat(day(16), used(7_600), at(12)));
        assert!(!pulse.beat(day(16), used(8_000), at(14)));
        assert!(pulse.beat(day(16), used(8_400), at(16)));
        // Busy for the user, as in a match, it is still on the same day long after.
        assert!(!pulse.beat(day(16), used(14_000), at(18)));
        assert!(pulse.beat(day(16), used(300_000), at(101)));
        // Where its processor time cannot be read, only that long a wait tells.
        let mut blind = Pulse::default();
        assert!(!blind.beat(day(15), None, at(0)));
        assert!(!blind.beat(day(15), None, at(60)));
        assert!(blind.beat(day(15), None, at(90)));
    }
}
