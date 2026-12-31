//! What the players did this season, and how each compares with those at his position in his league.
//!
//! The game keeps a record of every player's season (see [`SeasonStatsLayout`] and docs/recon/fm27-season-stats.md): the
//! goals, passes, tackles and the rest of the matches he played for his team since he joined it, added up for each kind of
//! match. This reads them, turns them into the figures players are compared by (per 90 minutes, or as a share), and places
//! each player among those of his part of the pitch ([`StatGroup`]) in his team's league who played enough. From that comes
//! how well he plays for what he costs: his place by performance beside his place by value and by wage.
//!
//! The game plays the matches of the leagues it takes most care of in full, and counts everything there. Of the other
//! leagues it counts only some of the matches in full, or none: goals, assists, shots, passes, tackles and the expected
//! goals are there for all of them, and the rest (`Stat::is_fine`) would say too little, so it is left out.
//!
//! The figures are the game's; the performance and what it is worth are the editor's own estimates. Nothing here writes.

use std::cmp::Ordering;
use std::collections::HashMap;
use std::sync::Arc;

use fmlibre_mem::is_user_pointer;
use serde::{Deserialize, Serialize};

use crate::index::SearchIndex;
use crate::players::{PlayerIndex, PlayerSummary};
use crate::prize_money::Competition;
use crate::profile::{SeasonDetailLayout, SeasonStatsLayout};
use crate::scout_lists::best_position;
use crate::scouting::{Buyer, known_value};
use crate::session::Session;

/// How many players are looked at to tell whether the layout is this build's, and how many of their records have to name
/// them, in hundredths.
const CHECKED: usize = 400;
const NAMED: usize = 95;

/// A player is placed among the others once he played this share of the most minutes anyone in his league did, in
/// hundredths, and at least one match's worth.
const MINUTES_SHARE: u32 = 25;
const LEAST_MINUTES: u32 = 90;

/// Fewer players than this at a part of the pitch give no places: the best of a handful says little.
const LEAST_PEERS: usize = 10;

/// How much of the performance is the match rating the game gave him, in hundredths; the rest is the figures his part of
/// the pitch is judged by, each as much as the others. One that is not counted leaves its share to the rating.
const RATING_SHARE: f32 = 40.0;

/// A league is counted in full where this share of those who played enough lost the ball at all, in hundredths, and they
/// lost it at least this often for every pass that went wrong, in hundredths. On the save read (14 October 2033), the
/// leagues the game counts in full stand at 1.1 to 1.4 with everyone having lost it; those it counts in part, from there
/// down to nothing.
const LOST_BY_ALL: usize = 95;
const LOST_PER_PASS: u32 = 105;

/// How many players a list gives unless asked for another number.
const LISTED: usize = 50;

/// How many of the figures a player is best at a list names.
const STRENGTHS: usize = 3;

/// A figure as large as this is no longer one the game counts: a block read from the wrong place.
const MOST_RATING: f32 = 10.0;

/// A figure of a player's season.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Stat {
    Rating,
    Appearances,
    Minutes,
    Goals,
    Assists,
    Xg,
    Xa,
    PlayerOfTheMatch,
    YellowCards,
    RedCards,
    Goals90,
    Xg90,
    /// Goals less the expected goals, over the season.
    Finishing,
    Shots90,
    ShotAccuracy,
    Assists90,
    Xa90,
    KeyPasses90,
    Chances90,
    Dribbles90,
    Crosses90,
    CrossSuccess,
    PassSuccess,
    Passes90,
    ProgressivePasses90,
    PossessionLost90,
    TacklesWon90,
    TackleSuccess,
    Interceptions90,
    PossessionWon90,
    HeadersWon90,
    HeaderSuccess,
    Clearances90,
    Blocks90,
    Fouls90,
    /// The share of his matches a goalkeeper let nothing in.
    CleanSheets,
    Conceded90,
    SaveSuccess,
    Saves90,
    /// The expected goals of the shots on target a goalkeeper faced, less the goals he let in.
    GoalsPrevented90,
}

/// Every figure with the key the window knows it by, in the order the lists offer them.
pub const STATS: [(Stat, &str); 40] = [
    (Stat::Rating, "rating"),
    (Stat::Appearances, "appearances"),
    (Stat::Minutes, "minutes"),
    (Stat::Goals, "goals"),
    (Stat::Assists, "assists"),
    (Stat::Xg, "xg"),
    (Stat::Xa, "xa"),
    (Stat::PlayerOfTheMatch, "playerOfTheMatch"),
    (Stat::YellowCards, "yellowCards"),
    (Stat::RedCards, "redCards"),
    (Stat::Goals90, "goals90"),
    (Stat::Xg90, "xg90"),
    (Stat::Finishing, "finishing"),
    (Stat::Shots90, "shots90"),
    (Stat::ShotAccuracy, "shotAccuracy"),
    (Stat::Assists90, "assists90"),
    (Stat::Xa90, "xa90"),
    (Stat::KeyPasses90, "keyPasses90"),
    (Stat::Chances90, "chances90"),
    (Stat::Dribbles90, "dribbles90"),
    (Stat::Crosses90, "crosses90"),
    (Stat::CrossSuccess, "crossSuccess"),
    (Stat::PassSuccess, "passSuccess"),
    (Stat::Passes90, "passes90"),
    (Stat::ProgressivePasses90, "progressivePasses90"),
    (Stat::PossessionLost90, "possessionLost90"),
    (Stat::TacklesWon90, "tacklesWon90"),
    (Stat::TackleSuccess, "tackleSuccess"),
    (Stat::Interceptions90, "interceptions90"),
    (Stat::PossessionWon90, "possessionWon90"),
    (Stat::HeadersWon90, "headersWon90"),
    (Stat::HeaderSuccess, "headerSuccess"),
    (Stat::Clearances90, "clearances90"),
    (Stat::Blocks90, "blocks90"),
    (Stat::Fouls90, "fouls90"),
    (Stat::CleanSheets, "cleanSheets"),
    (Stat::Conceded90, "conceded90"),
    (Stat::SaveSuccess, "saveSuccess"),
    (Stat::Saves90, "saves90"),
    (Stat::GoalsPrevented90, "goalsPrevented90"),
];

impl Stat {
    /// The figure with this key.
    pub fn parse(key: &str) -> Option<Self> {
        STATS.iter().find(|(_, known)| *known == key).map(|&(stat, _)| stat)
    }

    pub fn key(self) -> &'static str {
        STATS.iter().find(|&&(known, _)| known == self).map_or("", |&(_, key)| key)
    }

    /// Whether less of it is better.
    pub fn lower_is_better(self) -> bool {
        matches!(self, Self::PossessionLost90 | Self::Fouls90 | Self::Conceded90 | Self::YellowCards | Self::RedCards)
    }

    /// Whether the game counts it only in the matches it plays in full (see [`LeagueSeason::detailed`]).
    pub fn is_fine(self) -> bool {
        matches!(
            self,
            Self::KeyPasses90
                | Self::Chances90
                | Self::Dribbles90
                | Self::Crosses90
                | Self::CrossSuccess
                | Self::ProgressivePasses90
                | Self::PossessionLost90
                | Self::Interceptions90
                | Self::PossessionWon90
                | Self::HeadersWon90
                | Self::HeaderSuccess
                | Self::Clearances90
                | Self::Blocks90
                | Self::SaveSuccess
                | Self::Saves90
                | Self::GoalsPrevented90
        )
    }

    /// Whether it counts what he did, which holds however little he played; the others say how he plays, which a few
    /// minutes do not tell.
    pub fn is_count(self) -> bool {
        matches!(
            self,
            Self::Appearances
                | Self::Minutes
                | Self::Goals
                | Self::Assists
                | Self::Xg
                | Self::Xa
                | Self::Finishing
                | Self::PlayerOfTheMatch
                | Self::YellowCards
                | Self::RedCards
        )
    }

    /// Whether only a goalkeeper has it, or only the others.
    fn is_for(self, goalkeeper: bool) -> bool {
        match self {
            Self::CleanSheets | Self::Conceded90 | Self::SaveSuccess | Self::Saves90 | Self::GoalsPrevented90 => {
                goalkeeper
            }
            Self::HeadersWon90 | Self::HeaderSuccess | Self::Crosses90 | Self::CrossSuccess => !goalkeeper,
            _ => true,
        }
    }
}

/// The parts of the pitch players are compared within: by the position each plays best.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum StatGroup {
    Goalkeeper,
    CentreBack,
    FullBack,
    Midfielder,
    AttackingMidfielder,
    Striker,
}

impl StatGroup {
    pub const ALL: [StatGroup; 6] = [
        StatGroup::Goalkeeper,
        StatGroup::CentreBack,
        StatGroup::FullBack,
        StatGroup::Midfielder,
        StatGroup::AttackingMidfielder,
        StatGroup::Striker,
    ];

    /// Where `player` belongs, by the position he plays best.
    pub fn of(player: &PlayerSummary) -> Self {
        match best_position(player) {
            "gk" => Self::Goalkeeper,
            "dc" => Self::CentreBack,
            "dl" | "dr" | "wbl" | "wbr" => Self::FullBack,
            "dm" | "mc" => Self::Midfielder,
            "st" => Self::Striker,
            _ => Self::AttackingMidfielder,
        }
    }

    /// The figures this part of the pitch is judged by, in the order they go round a chart: what he does with the ball
    /// first, then without it.
    pub fn key_stats(self) -> &'static [Stat] {
        match self {
            Self::Goalkeeper => {
                &[Stat::SaveSuccess, Stat::GoalsPrevented90, Stat::Conceded90, Stat::CleanSheets, Stat::PassSuccess]
            }
            Self::CentreBack => &[
                Stat::PassSuccess,
                Stat::ProgressivePasses90,
                Stat::PossessionWon90,
                Stat::Interceptions90,
                Stat::TacklesWon90,
                Stat::HeaderSuccess,
                Stat::Clearances90,
                Stat::Blocks90,
            ],
            Self::FullBack => &[
                Stat::PassSuccess,
                Stat::ProgressivePasses90,
                Stat::KeyPasses90,
                Stat::Crosses90,
                Stat::Dribbles90,
                Stat::TacklesWon90,
                Stat::Interceptions90,
                Stat::PossessionWon90,
            ],
            Self::Midfielder => &[
                Stat::PassSuccess,
                Stat::ProgressivePasses90,
                Stat::KeyPasses90,
                Stat::Xa90,
                Stat::Xg90,
                Stat::TacklesWon90,
                Stat::Interceptions90,
                Stat::PossessionWon90,
            ],
            Self::AttackingMidfielder => &[
                Stat::Goals90,
                Stat::Xg90,
                Stat::Shots90,
                Stat::Assists90,
                Stat::Xa90,
                Stat::KeyPasses90,
                Stat::Dribbles90,
                Stat::PossessionWon90,
            ],
            Self::Striker => &[
                Stat::Goals90,
                Stat::Xg90,
                Stat::Shots90,
                Stat::ShotAccuracy,
                Stat::Assists90,
                Stat::Xa90,
                Stat::Dribbles90,
                Stat::HeaderSuccess,
            ],
        }
    }
}

/// The finer counts of a kind of match.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
struct Detail {
    passes: u16,
    passes_completed: u16,
    tackles: u16,
    tackles_won: u16,
    headers: u16,
    headers_won: u16,
    dribbles: u16,
    fouls: u16,
    shots: u16,
    shots_on_target: u16,
    saves_tipped: u16,
    xg_faced: u16,
    key_passes: u16,
    interceptions: u16,
    chances_created: u16,
    possession_lost: u16,
    possession_won: u16,
    xg: u16,
    xa: u16,
    clearances: u16,
    progressive_passes: u16,
    crosses: u16,
    crosses_completed: u16,
    shots_blocked: u16,
}

/// What a player did in one kind of match, as the game adds it up.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Tally {
    /// Tenths, over the `rated` matches.
    ratings: u16,
    minutes: u16,
    starts: u8,
    substitute: u8,
    rated: u8,
    goals: u8,
    assists: u8,
    conceded: u8,
    penalties_taken: u8,
    penalties_scored: u8,
    player_of_the_match: u8,
    red_cards: u8,
    yellow_cards: u8,
    clean_sheets: u8,
    detail: Option<Detail>,
}

fn u16_at(bytes: &[u8], at: u64) -> u16 {
    bytes.get(at as usize..at as usize + 2).map_or(0, |b| u16::from_le_bytes([b[0], b[1]]))
}

fn u8_at(bytes: &[u8], at: u64) -> u8 {
    bytes.get(at as usize).copied().unwrap_or(0)
}

fn pointer_at(bytes: &[u8], at: u64) -> Option<u64> {
    let bytes = bytes.get(at as usize..at as usize + 8)?;
    Some(u64::from_le_bytes(bytes.try_into().ok()?)).filter(|&pointer| is_user_pointer(pointer))
}

impl Detail {
    fn read(bytes: &[u8], l: &SeasonDetailLayout) -> Self {
        let at = |offset: u64| u16_at(bytes, offset);
        Self {
            passes: at(l.passes),
            passes_completed: at(l.passes_completed),
            tackles: at(l.tackles),
            tackles_won: at(l.tackles_won),
            headers: at(l.headers),
            headers_won: at(l.headers_won),
            dribbles: at(l.dribbles),
            fouls: at(l.fouls),
            shots: at(l.shots),
            shots_on_target: at(l.shots_on_target),
            saves_tipped: at(l.saves_tipped),
            xg_faced: at(l.xg_faced),
            key_passes: at(l.key_passes),
            interceptions: at(l.interceptions),
            chances_created: at(l.chances_created),
            possession_lost: at(l.possession_lost),
            possession_won: at(l.possession_won),
            xg: at(l.xg),
            xa: at(l.xa),
            clearances: at(l.clearances),
            progressive_passes: at(l.progressive_passes),
            crosses: at(l.crosses),
            crosses_completed: at(l.crosses_completed),
            shots_blocked: at(l.shots_blocked),
        }
    }
}

impl Tally {
    /// The block `bytes`, whose finer counts are `detail`; none where he played no match, or where what it holds is no
    /// season: more ratings than matches, or an average no match gives.
    fn read(bytes: &[u8], l: &SeasonStatsLayout, detail: Option<Detail>) -> Option<Self> {
        let tally = Self {
            ratings: u16_at(bytes, l.ratings),
            minutes: u16_at(bytes, l.minutes),
            starts: u8_at(bytes, l.starts),
            substitute: u8_at(bytes, l.substitute),
            rated: u8_at(bytes, l.rated),
            goals: u8_at(bytes, l.goals),
            assists: u8_at(bytes, l.assists),
            conceded: u8_at(bytes, l.conceded),
            penalties_taken: u8_at(bytes, l.penalties_taken),
            penalties_scored: u8_at(bytes, l.penalties_scored),
            player_of_the_match: u8_at(bytes, l.player_of_the_match),
            red_cards: u8_at(bytes, l.red_cards),
            yellow_cards: u8_at(bytes, l.yellow_cards),
            clean_sheets: u8_at(bytes, l.clean_sheets),
            detail,
        };
        let sound = u16::from(tally.rated) <= tally.appearances() && tally.rating().is_none_or(|r| r <= MOST_RATING);
        (tally.appearances() > 0 && sound).then_some(tally)
    }

    /// The matches he played in.
    pub fn appearances(&self) -> u16 {
        u16::from(self.starts) + u16::from(self.substitute)
    }

    pub fn minutes(&self) -> u16 {
        self.minutes
    }

    /// His average match rating.
    pub fn rating(&self) -> Option<f32> {
        (self.rated > 0).then(|| f32::from(self.ratings) / f32::from(self.rated) / 10.0)
    }

    /// The figure `stat`; `goalkeeper` says which way the finer counts read. None where there is nothing to work it out
    /// from: a share of no passes, a figure per 90 minutes of none, or one the other kind of player has.
    pub fn figure(&self, stat: Stat, goalkeeper: bool) -> Option<f32> {
        if !stat.is_for(goalkeeper) {
            return None;
        }
        let per90 = |count: f32| (self.minutes > 0).then(|| count * 90.0 / f32::from(self.minutes));
        let share = |part: u32, all: u32| (all > 0).then_some(part as f32 * 100.0 / all as f32);
        let whole = |count: u8| Some(f32::from(count));
        let detail = self.detail.as_ref();
        let counted = |count: fn(&Detail) -> u16| detail.and_then(|d| per90(f32::from(count(d))));
        let shared = |part: fn(&Detail) -> u16, all: fn(&Detail) -> u16| {
            detail.and_then(|d| share(u32::from(part(d)), u32::from(all(d))))
        };
        let hundredths = |count: u16| f32::from(count) / 100.0;
        let saves = |d: &Detail| u32::from(d.headers) + u32::from(d.headers_won) + u32::from(d.saves_tipped);
        match stat {
            Stat::Rating => self.rating(),
            Stat::Appearances => Some(f32::from(self.appearances())),
            Stat::Minutes => Some(f32::from(self.minutes)),
            Stat::Goals => whole(self.goals),
            Stat::Assists => whole(self.assists),
            Stat::Xg => detail.map(|d| hundredths(d.xg)),
            Stat::Xa => detail.map(|d| hundredths(d.xa)),
            Stat::PlayerOfTheMatch => whole(self.player_of_the_match),
            Stat::YellowCards => whole(self.yellow_cards),
            Stat::RedCards => whole(self.red_cards),
            Stat::Goals90 => per90(f32::from(self.goals)),
            Stat::Xg90 => detail.and_then(|d| per90(hundredths(d.xg))),
            Stat::Finishing => detail.map(|d| f32::from(self.goals) - hundredths(d.xg)),
            Stat::Shots90 => counted(|d| d.shots),
            Stat::ShotAccuracy => shared(|d| d.shots_on_target, |d| d.shots),
            Stat::Assists90 => per90(f32::from(self.assists)),
            Stat::Xa90 => detail.and_then(|d| per90(hundredths(d.xa))),
            Stat::KeyPasses90 => counted(|d| d.key_passes),
            Stat::Chances90 => counted(|d| d.chances_created),
            Stat::Dribbles90 => counted(|d| d.dribbles),
            Stat::Crosses90 => counted(|d| d.crosses_completed),
            Stat::CrossSuccess => shared(|d| d.crosses_completed, |d| d.crosses),
            Stat::PassSuccess => shared(|d| d.passes_completed, |d| d.passes),
            Stat::Passes90 => counted(|d| d.passes_completed),
            Stat::ProgressivePasses90 => counted(|d| d.progressive_passes),
            Stat::PossessionLost90 => counted(|d| d.possession_lost),
            Stat::TacklesWon90 => counted(|d| d.tackles_won),
            Stat::TackleSuccess => shared(|d| d.tackles_won, |d| d.tackles),
            Stat::Interceptions90 => counted(|d| d.interceptions),
            Stat::PossessionWon90 => counted(|d| d.possession_won),
            Stat::HeadersWon90 => counted(|d| d.headers_won),
            Stat::HeaderSuccess => shared(|d| d.headers_won, |d| d.headers),
            Stat::Clearances90 => counted(|d| d.clearances),
            Stat::Blocks90 => counted(|d| d.shots_blocked),
            Stat::Fouls90 => counted(|d| d.fouls),
            Stat::CleanSheets => share(u32::from(self.clean_sheets), u32::from(self.appearances())),
            Stat::Conceded90 => per90(f32::from(self.conceded)),
            Stat::SaveSuccess => detail.and_then(|d| share(saves(d), saves(d) + u32::from(self.conceded))),
            Stat::Saves90 => detail.and_then(|d| per90(saves(d) as f32)),
            Stat::GoalsPrevented90 => detail.and_then(|d| per90(hundredths(d.xg_faced) - f32::from(self.conceded))),
        }
    }
}

/// What is needed of a player to read his season and to place him: who and where he is, his part of the pitch, and what
/// he costs.
#[derive(Debug, Clone)]
pub struct SeasonPlayer {
    pub uid: u32,
    pub group: StatGroup,
    address: u64,
    shift: u64,
    value: Option<i64>,
    wage: Option<i64>,
    ability: u16,
}

impl From<&PlayerSummary> for SeasonPlayer {
    fn from(player: &PlayerSummary) -> Self {
        Self {
            uid: player.uid,
            group: StatGroup::of(player),
            address: player.address,
            shift: player.shift,
            value: known_value(player.transfer_value).map(i64::from),
            wage: player.wage.filter(|&wage| wage > 0).map(i64::from),
            ability: player.current_ability,
        }
    }
}

/// A player's league matches this season, and his place among those at his part of the pitch in that league.
#[derive(Debug, Clone, PartialEq)]
pub struct SeasonLine {
    /// The UID of his team's league.
    pub league: u32,
    pub group: StatGroup,
    pub tally: Tally,
    /// Whether he played enough for his figures per match to say how he plays (see [`LeagueSeason::needed`]).
    pub enough: bool,
    /// Whether his league is counted in full (see [`LeagueSeason::detailed`]).
    pub detailed: bool,
    /// Of a hundred of those he is compared with, how many he plays better than; none when he played too little, or they
    /// are too few.
    pub performance: Option<u8>,
    /// Of a hundred of them, how many he is worth more than, and how many he earns more than.
    pub price: Option<u8>,
    pub wage: Option<u8>,
}

impl SeasonLine {
    /// The figure `stat`; none where his league is not counted in full and the game counts it only there.
    pub fn figure(&self, stat: Stat) -> Option<f32> {
        if stat.is_fine() && !self.detailed {
            return None;
        }
        self.tally.figure(stat, self.group == StatGroup::Goalkeeper)
    }

    /// The figure `stat` as a list of players shows and compares it: none of how he plays when he played too little for
    /// it to say so, or one goal in five minutes would lead every list.
    pub fn listed(&self, stat: Stat) -> Option<f32> {
        if self.enough || stat.is_count() { self.figure(stat) } else { None }
    }
}

/// A league as its players' figures tell of it.
#[derive(Debug, Clone, PartialEq)]
pub struct LeagueSeason {
    pub competition: Competition,
    /// The minutes a player needs to be placed.
    pub needed: u16,
    /// The average current ability of those who have them: how strong the league is.
    pub level: u16,
    pub players: usize,
    /// Whether the game counts everything of its matches, and not only what it does of every match.
    pub detailed: bool,
}

/// The figures of those at one part of the pitch in one league who played enough, in order, and the average of each.
#[derive(Debug, Clone, Default)]
struct Pool {
    players: usize,
    figures: HashMap<Stat, Vec<f32>>,
}

impl Pool {
    fn of<'a>(lines: impl Iterator<Item = &'a SeasonLine> + Clone) -> Self {
        let mut figures: HashMap<Stat, Vec<f32>> = HashMap::new();
        for (stat, _) in STATS {
            let mut values: Vec<f32> = lines.clone().filter_map(|line| line.figure(stat)).collect();
            values.sort_by(f32::total_cmp);
            figures.insert(stat, values);
        }
        Self { players: lines.count(), figures }
    }

    fn average(&self, stat: Stat) -> Option<f32> {
        let values = self.figures.get(&stat).filter(|values| values.len() >= LEAST_PEERS)?;
        Some(values.iter().sum::<f32>() / values.len() as f32)
    }

    /// Of a hundred of the others, how many `value`, one of the figures, is better than; as many tie it as not count
    /// half.
    fn place(&self, stat: Stat, value: f32) -> Option<f32> {
        let place = place_in(self.figures.get(&stat)?, value)?;
        Some(if stat.lower_is_better() { 100.0 - place } else { place })
    }
}

/// Of a hundred of the others in `sorted`, how many `value`, one of them, is more than; those equal count half. None
/// where there are too few to say.
fn place_in(sorted: &[f32], value: f32) -> Option<f32> {
    if sorted.len() < LEAST_PEERS {
        return None;
    }
    let below = sorted.partition_point(|&other| other < value);
    let equal = sorted.partition_point(|&other| other <= value) - below;
    let others = sorted.len() - 1;
    Some((below as f32 + equal.saturating_sub(1) as f32 / 2.0) * 100.0 / others as f32)
}

/// What those of a league who played enough add up to: how many there are, how good, and how much of their matches the
/// game counted.
#[derive(Debug, Clone, Copy, Default)]
struct Counted {
    players: usize,
    ability: u32,
    /// Those who lost the ball at all, how often all of them did, and how many of their passes went wrong.
    lost_by: usize,
    lost: u32,
    astray: u32,
}

impl Counted {
    fn add(&mut self, player: &SeasonPlayer, tally: &Tally) {
        self.players += 1;
        self.ability += u32::from(player.ability);
        if let Some(detail) = &tally.detail {
            self.lost_by += usize::from(detail.possession_lost > 0);
            self.lost += u32::from(detail.possession_lost);
            self.astray += u32::from(detail.passes.saturating_sub(detail.passes_completed));
        }
    }

    fn in_full(&self) -> bool {
        self.lost > 0
            && self.lost_by * 100 >= self.players * LOST_BY_ALL
            && u64::from(self.lost) * 100 >= u64::from(self.astray) * u64::from(LOST_PER_PASS)
    }
}

/// Everyone's league matches this season, by player, and the leagues they are of.
#[derive(Debug, Clone, Default)]
pub struct SeasonStats {
    lines: HashMap<u32, Arc<SeasonLine>>,
    leagues: HashMap<u32, LeagueSeason>,
    pools: HashMap<(u32, StatGroup), Pool>,
}

/// A figure of a player beside those he is compared with.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Compared {
    pub key: &'static str,
    pub value: Option<f32>,
    pub average: Option<f32>,
    /// Of a hundred of the others, how many he is better than; none where he is not placed.
    pub percentile: Option<u8>,
    /// Whether it is one his part of the pitch is judged by.
    pub main: bool,
}

fn whole(place: f32) -> u8 {
    place.round().clamp(0.0, 100.0) as u8
}

impl SeasonStats {
    /// The places of `lines`, each player's league matches with what he costs, in the leagues `named` tells of.
    fn of(lines: Vec<(SeasonPlayer, u32, Tally)>, named: impl Fn(u32) -> Option<Competition>) -> Self {
        let mut most: HashMap<u32, u32> = HashMap::new();
        for (_, league, tally) in &lines {
            let known = most.entry(*league).or_default();
            *known = u32::from(tally.minutes).max(*known);
        }
        let needed = |league: u32| (most.get(&league).unwrap_or(&0) * MINUTES_SHARE / 100).max(LEAST_MINUTES);

        let mut told: HashMap<u32, Counted> = HashMap::new();
        for (player, league, tally) in
            lines.iter().filter(|(_, league, tally)| u32::from(tally.minutes) >= needed(*league))
        {
            told.entry(*league).or_default().add(player, tally);
        }
        let detailed = |league: u32| told.get(&league).is_some_and(Counted::in_full);
        let mut found: Vec<(SeasonPlayer, SeasonLine)> = lines
            .into_iter()
            .map(|(player, league, tally)| {
                let line = SeasonLine {
                    league,
                    group: player.group,
                    tally,
                    enough: u32::from(tally.minutes) >= needed(league),
                    detailed: detailed(league),
                    performance: None,
                    price: None,
                    wage: None,
                };
                (player, line)
            })
            .collect();
        let leagues = most
            .keys()
            .filter_map(|&league| {
                let told = told.get(&league).copied().unwrap_or_default();
                let season = LeagueSeason {
                    competition: named(league)?,
                    needed: needed(league) as u16,
                    level: told.ability.checked_div(told.players as u32).unwrap_or(0) as u16,
                    players: told.players,
                    detailed: told.in_full(),
                };
                Some((league, season))
            })
            .collect();

        let mut among: HashMap<(u32, StatGroup), Vec<usize>> = HashMap::new();
        for (at, (_, line)) in found.iter().enumerate() {
            if line.enough {
                among.entry((line.league, line.group)).or_default().push(at);
            }
        }
        let mut pools = HashMap::new();
        for (key, members) in among {
            let pool = Pool::of(members.iter().map(|&at| &found[at].1));
            if members.len() >= LEAST_PEERS {
                rank(&mut found, &members, &pool);
            }
            pools.insert(key, pool);
        }
        let lines = found.into_iter().map(|(player, line)| (player.uid, Arc::new(line))).collect();
        Self { lines, leagues, pools }
    }

    /// The player's league matches; none where he played none.
    pub fn line(&self, uid: u32) -> Option<&Arc<SeasonLine>> {
        self.lines.get(&uid)
    }

    pub fn league(&self, uid: u32) -> Option<&LeagueSeason> {
        self.leagues.get(&uid)
    }

    pub fn is_empty(&self) -> bool {
        self.lines.is_empty()
    }

    /// How many players there are with league matches.
    pub fn len(&self) -> usize {
        self.lines.len()
    }

    /// How many players `line` is compared with, himself among them.
    pub fn peers(&self, line: &SeasonLine) -> usize {
        self.pools.get(&(line.league, line.group)).map_or(0, |pool| pool.players)
    }

    /// Every figure of `line` a player of its part of the pitch has, beside the others': those it is judged by first, in
    /// their order. What the game does not count in his league is left out.
    pub fn compared(&self, line: &SeasonLine) -> Vec<Compared> {
        let goalkeeper = line.group == StatGroup::Goalkeeper;
        let pool = self.pools.get(&(line.league, line.group));
        let main = line.group.key_stats();
        let rest = STATS.iter().map(|&(stat, _)| stat).filter(|stat| !main.contains(stat) && stat.is_for(goalkeeper));
        main.iter()
            .copied()
            .chain(rest)
            .filter(|stat| line.detailed || !stat.is_fine())
            .map(|stat| {
                let value = line.figure(stat);
                Compared {
                    key: stat.key(),
                    value,
                    average: pool.and_then(|pool| pool.average(stat)),
                    percentile: value
                        .filter(|_| line.performance.is_some())
                        .and_then(|value| pool?.place(stat, value))
                        .map(whole),
                    main: main.contains(&stat),
                }
            })
            .collect()
    }

    /// The figures `line` is best at of those it is judged by, the best first: only those better than most.
    fn strengths(&self, line: &SeasonLine) -> Vec<Strength> {
        let mut placed: Vec<Strength> = self
            .compared(line)
            .into_iter()
            .filter(|one| one.main)
            .filter_map(|one| Some(Strength { key: one.key, percentile: one.percentile?, value: one.value? }))
            .filter(|one| one.percentile >= 60)
            .collect();
        placed.sort_by_key(|one| std::cmp::Reverse(one.percentile));
        placed.truncate(STRENGTHS);
        placed
    }
}

/// Places the players `members` of one pool by performance, by value and by wage.
fn rank(found: &mut [(SeasonPlayer, SeasonLine)], members: &[usize], pool: &Pool) {
    let score = |line: &SeasonLine| -> Option<f32> {
        let rating = line.figure(Stat::Rating).and_then(|value| pool.place(Stat::Rating, value))?;
        let judged_by = line.group.key_stats();
        let places =
            judged_by.iter().map(|&stat| line.figure(stat).and_then(|value| pool.place(stat, value)).unwrap_or(rating));
        let figures = places.sum::<f32>() / judged_by.len() as f32;
        Some((rating * RATING_SHARE + figures * (100.0 - RATING_SHARE)) / 100.0)
    };
    let scores: Vec<Option<f32>> = members.iter().map(|&at| score(&found[at].1)).collect();
    let sorted = |values: &mut dyn Iterator<Item = f32>| -> Vec<f32> {
        let mut values: Vec<f32> = values.collect();
        values.sort_by(f32::total_cmp);
        values
    };
    let in_order = sorted(&mut scores.iter().filter_map(|&score| score));
    let values = sorted(&mut members.iter().filter_map(|&at| found[at].0.value).map(|value| value as f32));
    let wages = sorted(&mut members.iter().filter_map(|&at| found[at].0.wage).map(|wage| wage as f32));
    let cost = |amounts: &[f32], amount: Option<i64>| place_in(amounts, amount? as f32).map(whole);
    for (&at, score) in members.iter().zip(&scores) {
        let (player, line) = &mut found[at];
        let Some(place) = score.and_then(|score| place_in(&in_order, score)) else {
            continue;
        };
        line.performance = Some(whole(place));
        line.price = cost(&values, player.value);
        line.wage = cost(&wages, player.wage);
    }
}

/// A kind of match a player's season is told by.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum MatchKind {
    League,
    Cup,
    Continental,
    /// The three together.
    Club,
    Friendly,
}

/// What a player did in one kind of match, as his profile shows it.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SeasonRow {
    pub kind: MatchKind,
    pub starts: u8,
    pub substitute: u8,
    pub minutes: u16,
    pub rating: Option<f32>,
    pub goals: u8,
    pub assists: u8,
    pub xg: Option<f32>,
    pub xa: Option<f32>,
    /// A goalkeeper's.
    pub conceded: u8,
    pub clean_sheets: u8,
    pub player_of_the_match: u8,
    pub yellow_cards: u8,
    pub red_cards: u8,
    pub penalties_taken: u8,
    pub penalties_scored: u8,
}

impl SeasonRow {
    fn of(kind: MatchKind, tally: &Tally) -> Self {
        Self {
            kind,
            starts: tally.starts,
            substitute: tally.substitute,
            minutes: tally.minutes,
            rating: tally.rating(),
            goals: tally.goals,
            assists: tally.assists,
            xg: tally.figure(Stat::Xg, false),
            xa: tally.figure(Stat::Xa, false),
            conceded: tally.conceded,
            clean_sheets: tally.clean_sheets,
            player_of_the_match: tally.player_of_the_match,
            yellow_cards: tally.yellow_cards,
            red_cards: tally.red_cards,
            penalties_taken: tally.penalties_taken,
            penalties_scored: tally.penalties_scored,
        }
    }
}

/// How the list of performers is ordered.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum PerformerOrder {
    /// The most performance for the transfer value: the default.
    #[default]
    Price,
    /// The most performance for the wage.
    Wage,
    /// The best performance.
    Performance,
}

/// Which players are looked for by what they did.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct PerformerRequest {
    pub group: Option<StatGroup>,
    /// Only the league with this UID.
    pub league: Option<u32>,
    /// Only leagues at least about as strong as the club's own; without a league to compare them with, all.
    pub own_level: bool,
    pub max_age: Option<u16>,
    /// Pounds.
    pub max_value: Option<i64>,
    /// Only players whose value and wage the club can pay.
    pub within_budget: bool,
    pub order: PerformerOrder,
    pub limit: Option<usize>,
}

/// A figure a player is among the best at.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Strength {
    pub key: &'static str,
    pub percentile: u8,
    pub value: f32,
}

/// A player found by what he did in his league.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Performer {
    pub player: PlayerSummary,
    pub group: StatGroup,
    pub league_uid: u32,
    pub league: String,
    pub appearances: u16,
    pub minutes: u16,
    pub rating: Option<f32>,
    pub goals: u8,
    pub assists: u8,
    /// Of a hundred of those at his part of the pitch in his league, how many he plays better than, and how many there
    /// are.
    pub performance: u8,
    pub peers: usize,
    /// Pounds: his value and his weekly wage, and of a hundred of the others, how many he is worth more than and how many
    /// he earns more than.
    pub value: Option<i64>,
    pub price: Option<u8>,
    pub wage: Option<i64>,
    pub pay: Option<u8>,
    pub strengths: Vec<Strength>,
}

/// A league the list can keep to.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LeagueChoice {
    pub uid: u32,
    pub name: String,
    pub nation: Option<String>,
    pub nation_uid: Option<u32>,
    /// How many of its players are placed.
    pub players: usize,
}

/// The players found.
#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Performers {
    pub players: Vec<Performer>,
    /// How many there are in all.
    pub found: usize,
    /// The leagues with players to find, by the name of their nation, a nation's strongest first.
    pub leagues: Vec<LeagueChoice>,
    /// The club's own league, where it is one of them.
    pub own_league: Option<u32>,
}

/// How much weaker than the club's own a league may be and still count as at its level, in points of ability.
const LEVEL_ROOM: u16 = 5;

/// How far a performance is ahead of what it costs, in places of a hundred.
fn ahead(performance: u8, cost: Option<u8>) -> Option<i32> {
    cost.map(|cost| i32::from(performance) - i32::from(cost))
}

impl SeasonStats {
    /// The players `request` looks for, for the club `buyer`: those of its own kind, men or women, who are not its own.
    pub fn performers(
        &self,
        request: &PerformerRequest,
        buyer: &Buyer<'_>,
        players: &PlayerIndex,
        women: impl Fn(u32) -> bool,
    ) -> Performers {
        let club = buyer.club;
        let own_level =
            club.league_uid.and_then(|league| self.leagues.get(&league)).map(|league| league.level).filter(|&l| l > 0);
        let strong =
            |league: &LeagueSeason| !request.own_level || own_level.is_none_or(|own| league.level + LEVEL_ROOM >= own);
        let pays = |amount: Option<i64>, most: Option<i64>| {
            most.is_none_or(|most| amount.is_some_and(|amount| amount <= most.max(0)))
        };
        let wage_room = buyer.wage_room();
        let mut found: Vec<(&PlayerSummary, &SeasonLine, &LeagueSeason)> = self
            .lines
            .iter()
            .filter(|(_, line)| line.performance.is_some())
            .filter(|(_, line)| request.group.is_none_or(|group| line.group == group))
            .filter(|(_, line)| request.league.is_none_or(|league| line.league == league))
            .filter_map(|(&uid, line)| Some((players.get(uid)?, line.as_ref(), self.leagues.get(&line.league)?)))
            .filter(|(player, _, _)| player.woman.unwrap_or(false) == club.women && player.club_uid != Some(club.uid))
            .filter(|(_, _, league)| request.league.is_some() || strong(league))
            .filter(|(player, _, _)| request.max_age.is_none_or(|most| player.age.is_some_and(|age| age <= most)))
            .filter(|(player, _, _)| {
                let value = known_value(player.transfer_value).map(i64::from);
                let affordable = !request.within_budget
                    || (pays(value, buyer.transfer_budget) && pays(player.wage.map(i64::from), wage_room));
                affordable && pays(value, request.max_value)
            })
            .filter(|(_, line, _)| match request.order {
                PerformerOrder::Price => line.price.is_some(),
                PerformerOrder::Wage => line.wage.is_some(),
                PerformerOrder::Performance => true,
            })
            .collect();
        let key = |line: &SeasonLine| -> (i32, u8, f32) {
            let performance = line.performance.unwrap_or(0);
            let first = match request.order {
                PerformerOrder::Price => ahead(performance, line.price).unwrap_or(i32::MIN),
                PerformerOrder::Wage => ahead(performance, line.wage).unwrap_or(i32::MIN),
                PerformerOrder::Performance => i32::from(performance),
            };
            (first, performance, line.tally.rating().unwrap_or(0.0))
        };
        found.sort_by(|(one, a, _), (other, b, _)| {
            let ((a1, a2, a3), (b1, b2, b3)) = (key(a), key(b));
            b1.cmp(&a1)
                .then(b2.cmp(&a2))
                .then(b3.partial_cmp(&a3).unwrap_or(Ordering::Equal))
                .then(one.uid.cmp(&other.uid))
        });
        let count = found.len();
        found.truncate(request.limit.unwrap_or(LISTED).clamp(1, 500));
        let players = found
            .into_iter()
            .map(|(player, line, league)| Performer {
                group: line.group,
                league_uid: line.league,
                league: league.competition.name.clone(),
                appearances: line.tally.appearances(),
                minutes: line.tally.minutes,
                rating: line.tally.rating(),
                goals: line.tally.goals,
                assists: line.tally.assists,
                performance: line.performance.unwrap_or(0),
                peers: self.peers(line),
                value: known_value(player.transfer_value).map(i64::from),
                price: line.price,
                wage: player.wage.map(i64::from),
                pay: line.wage,
                strengths: self.strengths(line),
                player: player.clone(),
            })
            .collect();
        Performers {
            players,
            found: count,
            leagues: self.choices(club.women, women),
            own_league: club.league_uid.filter(|league| self.leagues.contains_key(league)),
        }
    }

    /// The leagues with placed players, men's or women's as `women` tells each: by the name of their nation, then the
    /// strongest first.
    fn choices(&self, wanted: bool, women: impl Fn(u32) -> bool) -> Vec<LeagueChoice> {
        let mut leagues: Vec<&LeagueSeason> = self
            .leagues
            .values()
            .filter(|league| league.players >= LEAST_PEERS && women(league.competition.uid) == wanted)
            .collect();
        leagues.sort_by_cached_key(|league| {
            let nation = league.competition.nation.as_deref().map(crate::text::fold);
            (nation.is_none(), nation, std::cmp::Reverse(league.level), league.competition.uid)
        });
        leagues
            .into_iter()
            .map(|league| LeagueChoice {
                uid: league.competition.uid,
                name: league.competition.name.clone(),
                nation: league.competition.nation.clone(),
                nation_uid: league.competition.nation_uid,
                players: league.players,
            })
            .collect()
    }

    /// Whether each league is a women's, by the players in it.
    pub fn women_leagues(&self, players: &PlayerIndex) -> HashMap<u32, bool> {
        let mut women: HashMap<u32, (usize, usize)> = HashMap::new();
        for (&uid, line) in &self.lines {
            let (yes, all) = women.entry(line.league).or_default();
            *yes += usize::from(players.get(uid).is_some_and(|player| player.woman == Some(true)));
            *all += 1;
        }
        women.into_iter().map(|(league, (yes, all))| (league, yes * 2 > all)).collect()
    }
}

/// Fills each player's season into the lists' rows, for the columns and the filters that ask for it; a player without
/// league matches gets none.
pub fn fill_season(players: &mut SearchIndex<PlayerSummary>, stats: &SeasonStats) {
    let changed: Vec<(u32, Option<Arc<SeasonLine>>)> = players
        .iter()
        .map(|player| (player.uid, stats.line(player.uid).cloned(), player.season.as_ref()))
        .filter(|(_, now, before)| now.as_ref() != *before)
        .map(|(uid, now, _)| (uid, now))
        .collect();
    for (uid, line) in changed {
        players.update(uid, |player| player.season = line);
    }
}

impl Session {
    /// Whether the players' seasons can be read: the layout places them, and the records of the players looked at name
    /// them. `players` are looked at once; the answer is kept.
    pub fn season_stats_known(&self, players: &PlayerIndex) -> bool {
        *self.season_known.get_or_init(|| {
            let Some(layout) = self.layout.season_stats.as_ref() else {
                return false;
            };
            let step = (players.len() / CHECKED).max(1);
            let looked: Vec<bool> = players
                .iter()
                .step_by(step)
                .take(CHECKED)
                .map(|player| self.season_record(player.address, player.shift, layout).is_some())
                .collect();
            let named = looked.iter().filter(|&&named| named).count();
            !looked.is_empty() && named * 100 >= looked.len() * NAMED
        })
    }

    /// The record of the player at `address`, as far as the editor reads it; none where it does not name him.
    fn season_record(&self, address: u64, shift: u64, layout: &SeasonStatsLayout) -> Option<Vec<u8>> {
        let at = |offset: u64| address + self.layout.player.at(offset, shift);
        let record = self.process.read_u64(at(layout.record)).ok().filter(|&record| is_user_pointer(record))?;
        let person = self.process.read_u32(at(layout.player_person)).ok()?;
        let bytes = self.process.read_bytes(record, layout.end_of_record() as usize).ok()?;
        let named = bytes.get(layout.person as usize..layout.person as usize + 4)?;
        (u32::from_le_bytes(named.try_into().ok()?) == person).then_some(bytes)
    }

    /// The block of a kind of match a player's `record` points at, at `at`.
    fn season_tally(&self, record: &[u8], at: u64, layout: &SeasonStatsLayout) -> Option<Tally> {
        let block = self.process.read_bytes(pointer_at(record, at)?, layout.end_of_block() as usize).ok()?;
        let detail = pointer_at(&block, layout.detail_record)
            .and_then(|detail| self.process.read_bytes(detail, layout.detail.end() as usize).ok())
            .map(|bytes| Detail::read(&bytes, &layout.detail));
        Tally::read(&block, layout, detail)
    }

    /// The UID of the league the team of the player at `address` plays in, and where it is; `seen` keeps it by team.
    fn season_league(
        &self,
        address: u64,
        shift: u64,
        seen: &mut HashMap<u64, Option<(u32, u64)>>,
    ) -> Option<(u32, u64)> {
        let at = self.layout.team.competition?;
        let uid_at = self.layout.competition.as_ref()?.uid;
        let team = address + self.layout.player.at(self.layout.player.team, shift);
        let team = self.process.read_u64(team).ok().filter(|&team| is_user_pointer(team))?;
        *seen.entry(team).or_insert_with(|| {
            let league = self.process.read_u64(team + at).ok().filter(|&league| is_user_pointer(league))?;
            Some((self.process.read_u32(league + uid_at).ok()?, league))
        })
    }

    /// Everyone's league matches this season with each player's place; none where they cannot be read (see
    /// [`Session::season_stats_known`]). Reads a few blocks for each player, about a second in all.
    pub fn season_stats(&self, players: Vec<SeasonPlayer>) -> Option<SeasonStats> {
        let layout = self.layout.season_stats.as_ref()?;
        let competition = self.layout.competition.as_ref()?;
        let (mut teams, mut places) = (HashMap::new(), HashMap::new());
        let lines: Vec<(SeasonPlayer, u32, Tally)> = players
            .into_iter()
            .filter_map(|player| {
                let record = self.season_record(player.address, player.shift, layout)?;
                let tally = self.season_tally(&record, layout.league, layout)?;
                let (league, at) = self.season_league(player.address, player.shift, &mut teams)?;
                places.insert(league, at);
                // What a league's level is told from, which is no secret where a player's ability is.
                let ability = self.ability_at(player.address + self.layout.player.current_ability, player.ability);
                Some((SeasonPlayer { ability, ..player }, league, tally))
            })
            .collect();
        Some(SeasonStats::of(lines, |league| self.read_competition(*places.get(&league)?, competition)))
    }

    /// What `player` did this season in each kind of match, those he played in, read now.
    pub fn season_rows(&self, player: &PlayerSummary) -> Vec<SeasonRow> {
        let Some(layout) = self.layout.season_stats.as_ref() else {
            return Vec::new();
        };
        let Some(record) = self.season_record(player.address, player.shift, layout) else {
            return Vec::new();
        };
        [
            (MatchKind::League, layout.league),
            (MatchKind::Cup, layout.cup),
            (MatchKind::Continental, layout.continental),
            (MatchKind::Club, layout.club),
            (MatchKind::Friendly, layout.friendly),
        ]
        .into_iter()
        .filter_map(|(kind, at)| Some(SeasonRow::of(kind, &self.season_tally(&record, at, layout)?)))
        .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::clubs::ClubSummary;

    /// The league block of a full-back (William Mikelbrencis) and its finer counts, as the game had them on 14 October
    /// 2033 (Game Pass 0.9.2701.0): 9 starts, 0 goals, 2 assists, 3 yellow cards and an average rating of 7.39 on his
    /// Season Stats page.
    const FULL_BACK: [u8; 16] = [153, 2, 42, 3, 9, 0, 9, 0, 2, 0, 0, 0, 1, 0, 3, 0];
    const FULL_BACK_DETAIL: [u16; 68] = [
        30, 1, 7, 0, 562, 484, 29, 23, 29, 14, 7, 11, 7, 7, 2, 10, 0, 200, 693, 0, 0, 810, 0, 1107, 1, 38, 13, 22, 2,
        3, 23, 4, 13, 0, 99, 101, 39, 162, 14, 0, 0, 0, 1, 0, 0, 38, 4, 0, 82, 0, 109, 44, 15, 20, 39, 65497, 49, 13,
        4, 15, 245, 220, 165, 137, 29, 22, 2, 2,
    ];

    fn layout() -> SeasonStatsLayout {
        crate::profile::layout_for(27).and_then(|layout| layout.season_stats).expect("the layout places the seasons")
    }

    fn tally(block: &[u8; 16], detail: &[u16]) -> Tally {
        let l = layout();
        let mut bytes = vec![0u8; 8];
        bytes.extend_from_slice(block);
        let detail: Vec<u8> = detail.iter().flat_map(|value| value.to_le_bytes()).collect();
        Tally::read(&bytes, &l, Some(Detail::read(&detail, &l.detail))).expect("he played")
    }

    fn close(value: Option<f32>, expected: f32) {
        assert!(value.is_some_and(|value| (value - expected).abs() < 0.006), "{value:?} is not {expected}");
    }

    #[test]
    fn the_figures_are_those_of_the_games_page() {
        let played = tally(&FULL_BACK, &FULL_BACK_DETAIL);
        let figure = |stat| played.figure(stat, false);
        assert_eq!((played.appearances(), played.minutes(), played.goals, played.assists), (9, 810, 0, 2));
        assert_eq!((played.yellow_cards, played.red_cards, played.player_of_the_match), (3, 0, 1));
        close(figure(Stat::Rating), 7.39);
        close(figure(Stat::Xg), 0.39);
        close(figure(Stat::Xa), 1.62);
        close(figure(Stat::Xa90), 0.18);
        close(figure(Stat::PassSuccess), 86.12);
        close(figure(Stat::Passes90), 53.78);
        close(figure(Stat::ProgressivePasses90), 12.11);
        close(figure(Stat::TackleSuccess), 79.31);
        close(figure(Stat::TacklesWon90), 2.56);
        close(figure(Stat::HeaderSuccess), 48.28);
        close(figure(Stat::CrossSuccess), 26.53);
        close(figure(Stat::PossessionWon90), 11.22);
        close(figure(Stat::PossessionLost90), 11.0);
        close(figure(Stat::Fouls90), 1.22);
        close(figure(Stat::Dribbles90), 0.78);
        close(figure(Stat::KeyPasses90), 22.0 / 9.0);
        close(figure(Stat::Interceptions90), 23.0 / 9.0);
        close(figure(Stat::Clearances90), 14.0 / 9.0);
        close(figure(Stat::Blocks90), 4.0 / 9.0);
        close(figure(Stat::Chances90), 4.0 / 9.0);
        close(figure(Stat::ShotAccuracy), 28.57);
        // What only a goalkeeper has.
        assert_eq!((figure(Stat::SaveSuccess), figure(Stat::CleanSheets)), (None, None));
    }

    #[test]
    fn a_goalkeepers_saves_stand_where_the_others_have_their_headers() {
        // Nine matches, five goals conceded, four clean sheets; 12 shots held, 6 parried and 2 tipped of 6.5 expected.
        let block = [130, 2, 42, 3, 9, 0, 9, 0, 0, 5, 0, 0, 0, 0, 0, 4];
        let mut detail = [0u16; 68];
        (detail[8], detail[9], detail[25], detail[26]) = (12, 6, 2, 650);
        (detail[4], detail[5]) = (300, 270);
        let keeper = tally(&block, &detail);
        let figure = |stat| keeper.figure(stat, true);
        close(figure(Stat::SaveSuccess), 80.0);
        close(figure(Stat::Saves90), 20.0 / 9.0);
        close(figure(Stat::GoalsPrevented90), 1.5 / 9.0);
        close(figure(Stat::Conceded90), 5.0 / 9.0);
        close(figure(Stat::CleanSheets), 44.44);
        close(figure(Stat::PassSuccess), 90.0);
        assert_eq!((figure(Stat::HeaderSuccess), figure(Stat::Crosses90)), (None, None));
    }

    #[test]
    fn what_is_no_season_is_none() {
        let l = layout();
        let read = |block: &[u8; 16]| {
            let mut bytes = vec![0u8; 8];
            bytes.extend_from_slice(block);
            Tally::read(&bytes, &l, None)
        };
        assert!(read(&FULL_BACK).is_some());
        // No match at all, more ratings than matches, and an average of 66.5.
        assert_eq!(read(&[0; 16]), None);
        assert_eq!(read(&[153, 2, 42, 3, 4, 0, 9, 0, 2, 0, 0, 0, 1, 0, 3, 0]), None);
        assert_eq!(read(&[153, 2, 42, 3, 9, 0, 1, 0, 2, 0, 0, 0, 1, 0, 3, 0]), None);
        // Without the finer counts what the block holds is still told.
        let plain = read(&FULL_BACK).unwrap();
        close(plain.figure(Stat::Rating, false), 7.39);
        close(plain.figure(Stat::Assists90, false), 0.22);
        assert_eq!((plain.figure(Stat::Xg, false), plain.figure(Stat::PassSuccess, false)), (None, None));
    }

    #[test]
    fn a_figure_has_one_key_and_the_key_one_figure() {
        for (stat, key) in STATS {
            assert_eq!((stat.key(), Stat::parse(key)), (key, Some(stat)));
        }
        assert_eq!(Stat::parse("pace"), None);
        for group in StatGroup::ALL {
            let goalkeeper = group == StatGroup::Goalkeeper;
            assert!(group.key_stats().iter().all(|stat| stat.is_for(goalkeeper)), "{group:?}");
        }
    }

    #[test]
    fn a_place_counts_the_others_and_half_of_those_equal() {
        let sorted = [1.0, 2.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0, 8.0, 9.0, 10.0];
        assert_eq!(place_in(&sorted, 1.0), Some(0.0));
        assert_eq!(place_in(&sorted, 2.0), Some(15.0));
        assert_eq!(place_in(&sorted, 10.0), Some(100.0));
        // Too few to say.
        assert_eq!(place_in(&sorted[..9], 8.0), None);
    }

    /// A striker of the league `league`: `goals` in `minutes`, at an average rating of `rating` tenths, who is worth
    /// `value`.
    fn striker(uid: u32, league: u32, minutes: u16, goals: u8, rating: u16, value: i64) -> (SeasonPlayer, u32, Tally) {
        let matches = (minutes / 90).max(1) as u8;
        let detail = Detail {
            xg: u16::from(goals) * 90,
            shots: 30,
            shots_on_target: 15,
            passes: 100,
            passes_completed: 80,
            possession_lost: 26,
            dribbles: u16::from(goals),
            ..Detail::default()
        };
        let tally = Tally {
            ratings: rating * u16::from(matches),
            minutes,
            starts: matches,
            rated: matches,
            goals,
            detail: Some(detail),
            ..Tally::default()
        };
        let player = SeasonPlayer {
            uid,
            group: StatGroup::Striker,
            address: 0,
            shift: 0,
            value: Some(value),
            wage: Some(value / 100),
            ability: 100,
        };
        (player, league, tally)
    }

    fn league(uid: u32) -> Option<Competition> {
        Some(Competition {
            uid,
            name: format!("League {uid}"),
            short_name: None,
            nation_uid: Some(uid),
            nation: Some(if uid == 1 { "Slovakia" } else { "Austria" }.to_owned()),
        })
    }

    /// Ten strikers of league 1: six from the best to the worst, the best the cheapest of them, and four who never
    /// scored and cost the most; one who hardly played; and one alone in league 2.
    fn season() -> SeasonStats {
        let mut lines = vec![
            striker(1, 1, 900, 12, 78, 100_000),
            striker(2, 1, 900, 9, 74, 5_000_000),
            striker(3, 1, 900, 7, 72, 4_000_000),
            striker(4, 1, 900, 5, 70, 3_000_000),
            striker(5, 1, 900, 3, 68, 2_000_000),
            striker(6, 1, 900, 1, 64, 1_000_000),
            striker(7, 1, 90, 2, 90, 50_000),
            striker(8, 2, 900, 20, 85, 9_000_000),
        ];
        lines.extend((9..=12).map(|uid| striker(uid, 1, 900, 0, 60, 6_000_000)));
        SeasonStats::of(lines, league)
    }

    #[test]
    fn players_are_placed_among_those_who_played_enough() {
        let season = season();
        let performance = |uid| season.line(uid).and_then(|line| line.performance);
        assert_eq!((performance(1), performance(2), performance(6)), (Some(100), Some(89), Some(44)));
        // One match of ten is too little, and one player alone has nobody to be compared with.
        assert_eq!((performance(7), performance(8)), (None, None));
        let league = season.league(1).unwrap();
        assert_eq!((league.needed, league.players, league.level), (225, 10, 100));
        assert_eq!(season.peers(season.line(1).unwrap()), 10);

        // The best is the cheapest, and only he costs less than the sixth.
        let costs = |uid| season.line(uid).map(|line| (line.price, line.wage)).unwrap();
        assert_eq!((costs(1), costs(6)), ((Some(0), Some(0)), (Some(11), Some(11))));
    }

    #[test]
    fn what_the_game_counts_in_part_is_left_out() {
        let figure = |season: &SeasonStats, stat| season.line(1).unwrap().figure(stat);
        let full = season();
        assert!(full.league(1).unwrap().detailed);
        assert!(figure(&full, Stat::Dribbles90).is_some());
        // Ten, of whom one never lost the ball: some of his matches were not played in full.
        let league_of = |lost: [u16; 10]| {
            let lines = lost.into_iter().zip(1u32..).map(|(lost, uid)| {
                let (player, league, mut tally) = striker(uid, 1, 900, 10 - uid as u8, 70, 1_000_000);
                tally.detail = tally.detail.map(|detail| Detail { possession_lost: lost, ..detail });
                (player, league, tally)
            });
            SeasonStats::of(lines.collect(), league)
        };
        for lost in [[26, 26, 26, 26, 26, 26, 26, 26, 26, 0], [15; 10], [0; 10]] {
            let part = league_of(lost);
            assert!(!part.league(1).unwrap().detailed, "{lost:?}");
            assert_eq!(figure(&part, Stat::Dribbles90), None);
            let told = |season: &SeasonStats| {
                season.compared(season.line(1).unwrap()).iter().any(|one| one.key == "dribbles90")
            };
            assert!(told(&full) && !told(&part));
            assert!(figure(&part, Stat::PassSuccess).is_some() && figure(&part, Stat::Xg90).is_some());
            // They are placed by what is there.
            assert_eq!(part.line(1).unwrap().performance, Some(100));
        }
        assert!(league_of([21; 10]).league(1).unwrap().detailed);
    }

    #[test]
    fn what_is_not_counted_leaves_its_share_to_the_rating() {
        // The first has the best rating and the fourth most goals, the second the next best rating and the most goals.
        let season = |lost: u16| {
            let lines = (1..=10u32).map(|uid| {
                let (goals, rating) = match uid {
                    1 => (5, 78),
                    2 => (12, 76),
                    3 => (9, 70),
                    4 => (7, 68),
                    _ => (0, 60),
                };
                let (player, league, mut tally) = striker(uid, 1, 900, goals, rating, 1_000_000);
                tally.detail = tally.detail.map(|detail| Detail { possession_lost: lost, ..detail });
                (player, league, tally)
            });
            SeasonStats::of(lines.collect(), league)
        };
        let best_two = |season: &SeasonStats| [1, 2].map(|uid| season.line(uid).unwrap().performance);
        assert_eq!(best_two(&season(26)), [Some(89), Some(100)]);
        // Without the dribbles, which follow the goals, the rating decides.
        assert_eq!(best_two(&season(0)), [Some(100), Some(89)]);
    }

    #[test]
    fn a_player_is_told_beside_the_average_of_the_others() {
        let season = season();
        let of = |uid: u32, key: &str| {
            season.compared(season.line(uid).unwrap()).into_iter().find(|one| one.key == key).unwrap()
        };
        let goals = of(1, "goals90");
        assert!(goals.main);
        assert_eq!((goals.value, goals.percentile), (Some(1.2), Some(100)));
        close(goals.average, 37.0 / 100.0);
        // Those his part of the pitch is judged by come first, and none that only a goalkeeper has.
        let keys: Vec<&str> = season.compared(season.line(1).unwrap()).iter().map(|one| one.key).collect();
        assert_eq!(&keys[..3], ["goals90", "xg90", "shots90"]);
        assert!(!keys.contains(&"saveSuccess") && keys.contains(&"rating"));
        // One who played too little has his figures, the average, and no place.
        let short = of(7, "goals90");
        assert_eq!((short.value, short.percentile), (Some(2.0), None));
        assert!(short.average.is_some());
        assert_eq!(season.strengths(season.line(1).unwrap()).first().map(|one| one.key), Some("goals90"));
        assert!(season.strengths(season.line(6).unwrap()).is_empty());
    }

    fn players() -> PlayerIndex {
        let ages = [21, 22, 23, 24, 30, 31, 20, 25];
        let values = [100_000, 5_000_000, 4_000_000, 3_000_000, 2_000_000, 1_000_000, 50_000, 9_000_000];
        let made = (1..=8u32).map(|uid| PlayerSummary {
            positions: vec!["st"],
            age: Some(ages[uid as usize - 1]),
            transfer_value: Some(values[uid as usize - 1]),
            club_uid: Some(if uid == 2 { 77 } else { 5 }),
            woman: Some(false),
            ..PlayerSummary::test(uid, "Striker")
        });
        PlayerIndex::new(made.collect())
    }

    #[test]
    fn the_cheapest_for_what_they_do_come_first() {
        let (season, players) = (season(), players());
        let club = ClubSummary { league_uid: Some(1), ..ClubSummary::test(77, "Slovan") };
        let buyer = Buyer { club: &club, transfer_budget: Some(3_500_000), wage_budget: None, wage_spending: None };
        let find = |request: PerformerRequest| {
            let found = season.performers(&request, &buyer, &players, |_| false);
            (found.players.iter().map(|one| one.player.uid).collect::<Vec<_>>(), found)
        };
        // Its own player (2) is not one to buy.
        let (uids, found) = find(PerformerRequest::default());
        assert_eq!(uids, [1, 3, 4, 5, 6]);
        assert_eq!((found.found, found.own_league), (5, Some(1)));
        assert_eq!(found.leagues.iter().map(|league| league.uid).collect::<Vec<_>>(), [1]);
        assert_eq!(find(PerformerRequest { order: PerformerOrder::Performance, ..Default::default() }).0, uids);
        assert_eq!(find(PerformerRequest { max_age: Some(24), ..Default::default() }).0, [1, 3, 4]);
        assert_eq!(find(PerformerRequest { within_budget: true, ..Default::default() }).0, [1, 4, 5, 6]);
        assert_eq!(find(PerformerRequest { max_value: Some(1_500_000), ..Default::default() }).0, [1, 6]);
        assert!(find(PerformerRequest { group: Some(StatGroup::FullBack), ..Default::default() }).0.is_empty());
        assert!(find(PerformerRequest { league: Some(2), ..Default::default() }).0.is_empty());
        let (uids, found) = find(PerformerRequest { limit: Some(2), ..Default::default() });
        assert_eq!((uids.len(), found.found), (2, 5));
        let best = &found.players[0];
        assert_eq!((best.performance, best.peers, best.minutes, best.goals), (100, 10, 900, 12));
        assert_eq!(best.league, "League 1");
        assert!(!best.strengths.is_empty());
    }

    #[test]
    fn a_weaker_league_is_left_out_when_only_the_clubs_level_is_wanted() {
        let mut season = season();
        season.leagues.get_mut(&1).unwrap().level = 90;
        season.leagues.insert(
            3,
            LeagueSeason { competition: league(3).unwrap(), needed: 225, level: 100, players: 20, detailed: true },
        );
        let players = players();
        let club = ClubSummary { league_uid: Some(3), ..ClubSummary::test(77, "Rapid") };
        let buyer = Buyer { club: &club, transfer_budget: None, wage_budget: None, wage_spending: None };
        let found = |request: PerformerRequest| season.performers(&request, &buyer, &players, |_| false).found;
        assert_eq!(found(PerformerRequest { own_level: true, ..Default::default() }), 0);
        // The league itself can still be asked for.
        assert_eq!(found(PerformerRequest { own_level: true, league: Some(1), ..Default::default() }), 5);
        season.leagues.get_mut(&1).unwrap().level = 95;
        let found =
            season.performers(&PerformerRequest { own_level: true, ..Default::default() }, &buyer, &players, |_| false);
        assert_eq!(found.found, 5);
    }

    #[test]
    fn a_list_shows_and_keeps_to_what_a_player_did() {
        let (season, mut players) = (season(), players());
        fill_season(&mut players, &season);
        let ids: Vec<String> = [
            "season.goals",
            "season.goals90",
            "season.rating",
            "season.performance",
            "season.saveSuccess",
            "season.pace",
        ]
        .map(str::to_owned)
        .to_vec();
        let values = |uid: u32| crate::player_extra(&[players.get(uid).unwrap().clone()], &ids).remove(0);
        assert_eq!(values(1), [Some(1200), Some(120), Some(780), Some(100), None, None]);
        // Two goals in his one match: they count, and say nothing of how he plays.
        assert_eq!(values(7), [Some(200), None, None, None, None, None]);

        let found = |stats: &[(&str, Option<f32>, Option<f32>)]| -> Vec<u32> {
            let stats =
                stats.iter().map(|&(key, min, max)| crate::StatBound { key: key.to_owned(), min, max }).collect();
            let mut filter = crate::PlayerFilter { stats, ..Default::default() };
            assert!(filter.prepare(&[]).season);
            let mut uids: Vec<u32> = players.iter().filter(|player| filter.matches(player)).map(|p| p.uid).collect();
            uids.sort_unstable();
            uids
        };
        assert_eq!(found(&[("goals90", Some(0.7), None)]), [1, 2, 3, 8]);
        assert_eq!(found(&[("goals90", Some(0.7), None), ("rating", None, Some(7.4))]), [2, 3]);
        assert_eq!(found(&[("goals", Some(2.0), Some(3.0))]), [5, 7]);
        // A figure nobody has, and none at all, are nobody's: a mass edit must never widen to everyone over it.
        assert!(found(&[("saveSuccess", None, None)]).is_empty() && found(&[("pace", None, None)]).is_empty());
        assert!(!crate::PlayerFilter::default().prepare(&[]).season);
    }

    #[test]
    fn the_rows_of_the_lists_take_the_season_and_only_what_changed_is_new() {
        let (season, mut players) = (season(), players());
        fill_season(&mut players, &season);
        assert_eq!(players.get(1).unwrap().season.as_ref().map(|line| line.tally.goals), Some(12));
        let changes = players.changes();
        fill_season(&mut players, &season);
        assert_eq!(players.changes(), changes);
        fill_season(&mut players, &SeasonStats::default());
        assert!(players.iter().all(|player| player.season.is_none()));
    }
}
