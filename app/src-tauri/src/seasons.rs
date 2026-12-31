//! What the players did this season: one player's matches beside those of his part of the pitch in his league, and the
//! players who play best for what they cost. It only reads the game; how well a player plays is the editor's own estimate
//! (see `fmlibre_core::SeasonStats`).

use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, Instant};

use fmlibre_core::{
    Compared, FmDate, PerformerRequest, Performers, PlayerColumn, PlayerListFilter, PlayerOrder, PlayerSort,
    SeasonPlayer, SeasonRow, SeasonStats, Session, StatGroup, fill_season,
};
use serde::Serialize;
use tauri::Manager;

use crate::{AppState, Connection, Entity, Failure, not_connected, not_found, scouting_buyer, scouting_club};

/// How long what was read of the season holds while the game stays on the same day, on which matches may be played.
const HOLDS: Duration = Duration::from_secs(60);

/// Everyone's season as last read.
pub(crate) struct SeasonRead {
    stats: Arc<SeasonStats>,
    /// Which leagues are women's.
    women: HashMap<u32, bool>,
    /// The day of the game it was read on, and when.
    day: Option<FmDate>,
    at: Instant,
}

/// What everyone did this season, read from the game: about a third of a second for 70,000 players.
fn read(session: &Session, players: Vec<SeasonPlayer>) -> Option<SeasonStats> {
    session.season_stats(players)
}

impl Connection {
    /// Whether the players' seasons can be read on this build of the game.
    pub(crate) fn reads_seasons(&self) -> bool {
        self.session.season_stats_known(&self.players)
    }

    /// The players to read the season of, where the one read is not of today or is getting old; none where it still
    /// holds, or the seasons cannot be read here.
    fn wants_season(&self) -> Option<Vec<SeasonPlayer>> {
        let holds = |read: &SeasonRead| read.day == self.session.game_date() && read.at.elapsed() < HOLDS;
        if self.season.as_ref().is_some_and(holds) || !self.reads_seasons() {
            return None;
        }
        Some(self.players.iter().map(SeasonPlayer::from).collect())
    }

    /// Keeps the season just read, in the lists' rows too, for the columns and the filters over it.
    fn keep_season(&mut self, stats: SeasonStats) {
        fill_season(&mut self.players, &stats);
        let women = stats.women_leagues(&self.players);
        let day = self.session.game_date();
        self.season = Some(SeasonRead { stats: Arc::new(stats), women, day, at: Instant::now() });
    }

    /// Reads the season under the connection's lock, for a caller that did not read it beside the connection first (see
    /// [`read_seasons`]).
    pub(crate) fn read_season(&mut self) {
        if let Some(stats) = self.wants_season().and_then(|players| read(&self.session, players)) {
            self.keep_season(stats);
        }
    }

    fn season(&self) -> Result<&SeasonRead, Failure> {
        self.season.as_ref().ok_or_else(|| {
            Failure::new("season.unavailable", "The players' statistics cannot be read on this version of the game.")
        })
    }
}

/// Reads everyone's season beside the connection unless the one read still holds, so that what needs it finds it there.
pub(crate) fn read_seasons(state: &AppState) {
    state.read_beside(Connection::wants_season, read, Connection::keep_season);
}

/// Whether a list asks for what the players did this season: by its filter, by a key it is sorted by or by a column.
pub(crate) fn asks_season(filter: &PlayerListFilter, orders: &[PlayerOrder], columns: &[String]) -> bool {
    let shows = |id: &String| PlayerColumn::parse(id).is_some_and(PlayerColumn::asks_season);
    filter.player.asks_season()
        || orders.iter().any(|order| matches!(order.by, PlayerSort::Column(column) if column.asks_season()))
        || columns.iter().any(shows)
}

/// A player's league and his place in it.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct LeagueStanding {
    uid: u32,
    name: String,
    nation_uid: Option<u32>,
    /// Whether the game counts everything of its matches, or only what it does of every match.
    detailed: bool,
    /// The minutes a player needs to be compared, and whether he has them.
    needed: u16,
    enough: bool,
    /// Whom he is compared with, and how many they are with him.
    group: StatGroup,
    peers: usize,
    /// Of a hundred of them, how many he plays better than, how many he is worth more than and how many he earns more
    /// than.
    performance: Option<u8>,
    price: Option<u8>,
    wage: Option<u8>,
    figures: Vec<Compared>,
}

/// What `player_season` answers: the matches the player played in, by their kind, and his place in his league; none
/// where he played no league match.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct PlayerSeason {
    rows: Vec<SeasonRow>,
    league: Option<LeagueStanding>,
}

/// What the player `uid` did this season. Fails with `season.unavailable` where the game's records of it are not known.
#[tauri::command]
pub(crate) async fn player_season(app: tauri::AppHandle, uid: u32) -> Result<PlayerSeason, Failure> {
    tauri::async_runtime::spawn_blocking(move || -> Result<PlayerSeason, Failure> {
        let state = app.state::<AppState>();
        read_seasons(&state);
        let guard = state.lock()?;
        let connection = guard.as_ref().ok_or_else(not_connected)?;
        let stats = &connection.season()?.stats;
        let player = connection.players.get(uid).ok_or_else(|| not_found(Entity::Player, uid))?;
        let league = stats.line(uid).and_then(|line| {
            let league = stats.league(line.league)?;
            Some(LeagueStanding {
                uid: line.league,
                name: league.competition.name.clone(),
                nation_uid: league.competition.nation_uid,
                detailed: league.detailed,
                needed: league.needed,
                enough: line.enough,
                group: line.group,
                peers: stats.peers(line),
                performance: line.performance,
                price: line.price,
                wage: line.wage,
                figures: stats.compared(line),
            })
        });
        Ok(PlayerSeason { rows: connection.session.season_rows(player), league })
    })
    .await?
}

/// What `performers` answers.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct PerformersAnswer {
    club_uid: u32,
    #[serde(flatten)]
    found: Performers,
}

/// The players who play best in their leagues, for what they cost or as such, for the human manager's club.
#[tauri::command]
pub(crate) async fn performers(app: tauri::AppHandle, request: PerformerRequest) -> Result<PerformersAnswer, Failure> {
    tauri::async_runtime::spawn_blocking(move || -> Result<PerformersAnswer, Failure> {
        let state = app.state::<AppState>();
        read_seasons(&state);
        let guard = state.lock()?;
        let connection = guard.as_ref().ok_or_else(not_connected)?;
        let club = scouting_club(connection)?;
        let buyer = scouting_buyer(connection, club)?;
        let season = connection.season()?;
        let women = |league: u32| season.women.get(&league).copied().unwrap_or(false);
        let found = season.stats.performers(&request, &buyer, &connection.players, women);
        Ok(PerformersAnswer { club_uid: club.uid, found })
    })
    .await?
}
