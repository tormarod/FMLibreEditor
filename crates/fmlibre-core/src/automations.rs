//! Automations: what the app does in a career by itself. Each does one thing (a [`Job`]), on certain of the game's days
//! (a [`When`]), for someone (a [`Whom`]), and keeps the history of its runs.
//!
//! This is what they are and when each is due; what a run does to the game is the app's. The app looks at them when the
//! game stands still, which it may not do on every one of its days: a day that went by is made up for once, at the next
//! chance, but for a match day, which is over then. The game may also go back, to a save made earlier: what ran after
//! that day is not in it, and is due again (see [`Automations::go_back`]).

use std::collections::BTreeMap;
use std::fmt;

use serde::{Deserialize, Serialize};

use crate::coded::Coded;
use crate::date::FmDate;
use crate::edit::{Entity, Field};
use crate::packages::{GroupPart, Package, PackageError, Part};
use crate::players::PlayerSummary;
use crate::templates::{Change, Condition, Step, Subject, Template};
use crate::watch::Told;
use crate::whom::{Places, Whom};

/// The most automations a career has, the runs kept of each, and how many months ahead one looks at contracts.
pub const MOST_AUTOMATIONS: usize = 30;
const MOST_RUNS: usize = 50;
pub const MOST_MONTHS: u8 = 24;

/// How many players a run names; it counts them all.
const NAMED: usize = 20;

/// The most money one adds at a time, in pounds: what a club's balance holds.
const MOST_MONEY: i64 = 2_000_000_000;

/// The days of the game an automation runs on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", tag = "on")]
pub enum When {
    Day,
    /// This day of every week, 0 for Monday to 6 for Sunday.
    Weekday {
        day: u8,
    },
    /// The first day of every season (see [`Calendar::season`]).
    Season,
    /// Every day the first team of the user's club plays a match on.
    Match,
    /// This one day.
    Date {
        date: FmDate,
    },
}

/// A thing done to every player of the first team of the user's club.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum TeamStep {
    Refresh,
    Heal,
    LiftBans,
    Inspire,
    MaxCohesion,
    MaxTactics,
    /// Attributes at their best until the day is over: on match days alone.
    Boost,
}

/// Which way a value is kept.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Limit {
    AtLeast,
    AtMost,
}

/// What an automation does.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", rename_all_fields = "camelCase", tag = "do")]
pub enum Job {
    /// These, for the first team of the user's club.
    Team { steps: Vec<TeamStep> },
    /// Raises a value of players that is below `value`, or lowers one that is above it, as the game shows it: of all
    /// those it is for, or of those no older than `to_age`.
    Keep {
        field: String,
        limit: Limit,
        value: i64,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        to_age: Option<u16>,
    },
    /// Adds pounds to an amount of money of clubs.
    Money { field: String, amount: i64 },
    /// What a recipe or a template of the user's did when the automation was made. A recipe has no name but the
    /// `recipe`'s key, which the window says in the user's language.
    Template {
        template: Box<Template>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        recipe: Option<String>,
    },
    /// Tells whose contract ends within this many months, once for each contract.
    Contracts { months: u8 },
    /// Unfreezes everything frozen in the career.
    Unfreeze,
}

/// Why something was left undone, in the words the window says a failure with.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Refusal {
    pub code: String,
    #[serde(default)]
    pub params: BTreeMap<String, String>,
    pub message: String,
}

/// One time an automation ran.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Run {
    /// The game's day, and when that was, in milliseconds since 1970, by which its changes in the change log are told.
    pub date: FmDate,
    pub at: u64,
    /// How much it changed, and could not change.
    #[serde(default)]
    pub changed: usize,
    #[serde(default)]
    pub failed: usize,
    /// The first reason something was left undone.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub refusal: Option<Refusal>,
    /// Whose contracts it told of, the first [`NAMED`] of the `count`: the amount is the day each ends on, as a number
    /// like 20340630.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub players: Vec<Told>,
    #[serde(default)]
    pub count: usize,
    /// Whether the game has gone back to before that day since: what it did is not in the save.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub gone: bool,
}

impl Run {
    pub fn on(date: FmDate, at: u64) -> Self {
        let (changed, failed, count) = (0, 0, 0);
        Self { date, at, changed, failed, refusal: None, players: Vec::new(), count, gone: false }
    }

    /// Whether it did or told anything.
    pub fn did_something(&self) -> bool {
        self.changed > 0 || self.count > 0
    }
}

/// An automation of a career.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Automation {
    pub id: u32,
    pub name: String,
    pub on: bool,
    pub when: When,
    pub job: Job,
    /// Whom it is for; a [`Job::Team`] and a [`Job::Unfreeze`] leave it out.
    #[serde(default, skip_serializing_if = "Whom::is_everyone")]
    pub whom: Whom,
    /// The last day of the game it was seen to: it ran then, or had nothing to do.
    #[serde(default)]
    pub looked: Option<FmDate>,
    /// Its runs, the last one first.
    #[serde(default)]
    pub runs: Vec<Run>,
    /// The contracts it has told of: the day each ended on then, by the player's UID.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    told: BTreeMap<u32, FmDate>,
}

/// What the user says of an automation: a new one, or an edit of the one with this `id`.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AutomationDraft {
    #[serde(default)]
    pub id: Option<u32>,
    pub name: String,
    pub when: When,
    pub job: Job,
    #[serde(default)]
    pub whom: Whom,
}

/// The career's own days that automations wait for.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Calendar {
    /// The first day of a season, as month and day; none where the game's rules do not tell it.
    pub season: Option<(u8, u8)>,
    /// The days the first team of the user's club plays a match on, in order, as far as the game has arranged them.
    pub matches: Vec<FmDate>,
}

/// Why an automation cannot be kept.
#[derive(Debug)]
pub enum AutomationError {
    NoName,
    /// It has nothing to do: no step for the team is picked.
    NoSteps,
    /// Its day is over in the game.
    Past,
    /// It asks for a number out of its range.
    Number {
        least: i64,
        most: i64,
    },
    /// The career has as many as it can.
    Full,
    /// There is none with this number.
    None,
    /// What it changes is nothing the editor can.
    Change(PackageError),
}

impl fmt::Display for AutomationError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            AutomationError::NoName => f.write_str("give the automation a name"),
            AutomationError::NoSteps => f.write_str("pick what the automation does"),
            AutomationError::Past => f.write_str("that day is over in the game"),
            AutomationError::Number { least, most } => write!(f, "pick a number from {least} to {most}"),
            AutomationError::Full => write!(f, "a career has up to {MOST_AUTOMATIONS} automations: delete one first"),
            AutomationError::None => f.write_str("there is no such automation"),
            AutomationError::Change(err) => err.fmt(f),
        }
    }
}

impl std::error::Error for AutomationError {}

impl Coded for AutomationError {
    fn code(&self) -> &'static str {
        match self {
            AutomationError::NoName => "automation.noName",
            AutomationError::NoSteps => "automation.noSteps",
            AutomationError::Past => "automation.past",
            AutomationError::Number { .. } => "automation.number",
            AutomationError::Full => "automation.full",
            AutomationError::None => "automation.none",
            AutomationError::Change(err) => err.code(),
        }
    }

    fn params(&self) -> Vec<(&'static str, String)> {
        match self {
            AutomationError::Number { least, most } => vec![("min", least.to_string()), ("max", most.to_string())],
            AutomationError::Full => vec![("limit", MOST_AUTOMATIONS.to_string())],
            AutomationError::Change(err) => err.params(),
            _ => Vec::new(),
        }
    }
}

impl When {
    /// The first of its days after `after`, as far as `calendar` tells.
    fn first_after(self, after: FmDate, calendar: &Calendar) -> Option<FmDate> {
        match self {
            When::Day => Some(after.plus_days(1)),
            When::Weekday { day } => {
                let next = after.plus_days(1);
                Some(next.plus_days((i64::from(day) - i64::from(next.weekday())).rem_euclid(7)))
            }
            When::Season => {
                let (month, day) = calendar.season?;
                let this_year = FmDate { year: after.year, month, day };
                if this_year > after { Some(this_year) } else { this_year.plus_years(1) }
            }
            When::Match => calendar.matches.iter().copied().find(|&day| day > after),
            When::Date { date } => Some(date).filter(|&date| date > after),
        }
    }
}

impl AutomationDraft {
    /// Whether it can be kept: it has something to do that the editor does, and a day that is still to come. `fields`
    /// are those of a kind of thing.
    pub fn check(&self, today: Option<FmDate>, fields: impl Fn(Entity) -> Vec<Field>) -> Result<(), AutomationError> {
        let number = |value: i64, least: i64, most: i64| {
            if (least..=most).contains(&value) { Ok(()) } else { Err(AutomationError::Number { least, most }) }
        };
        if self.name.trim().is_empty() {
            return Err(AutomationError::NoName);
        }
        match self.when {
            When::Weekday { day } => number(i64::from(day), 0, 6)?,
            When::Date { date } if today.is_some_and(|today| date < today) => return Err(AutomationError::Past),
            _ => {}
        }
        match &self.job {
            Job::Team { steps } => {
                // A boost is for a match: on any other day there would be nothing to boost for.
                let runs = |step: &TeamStep| *step != TeamStep::Boost || self.when == When::Match;
                if !steps.iter().any(runs) {
                    return Err(AutomationError::NoSteps);
                }
            }
            Job::Money { amount, .. } => number(*amount, 1, MOST_MONEY)?,
            Job::Contracts { months } => number(i64::from(*months), 1, i64::from(MOST_MONTHS))?,
            Job::Keep { .. } | Job::Template { .. } | Job::Unfreeze => {}
        }
        match self.job.package(&self.name, &self.whom) {
            Some(package) => package.check(fields).map_err(AutomationError::Change),
            None => Ok(()),
        }
    }
}

impl Job {
    /// The changes it makes of the values of those in `whom`; none for a job that is not about values.
    fn package(&self, name: &str, whom: &Whom) -> Option<Package> {
        let one = |entity: Entity, only: Vec<Condition>, step: Step| Template {
            name: String::new(),
            entity,
            only,
            keep_better: false,
            steps: vec![step],
        };
        let template = match self {
            Job::Keep { field, limit, value, to_age } => {
                let young =
                    |age: &u16| Condition { field: "age".to_owned(), at_least: None, at_most: Some(i64::from(*age)) };
                let change = match limit {
                    Limit::AtLeast => Change::AtLeast(*value),
                    Limit::AtMost => Change::AtMost(*value),
                };
                one(Entity::Player, to_age.iter().map(young).collect(), Step::field(field, change))
            }
            Job::Money { field, amount } => one(Entity::Club, Vec::new(), Step::field(field, Change::Add(*amount))),
            Job::Template { template, .. } => Template::clone(template),
            Job::Team { .. } | Job::Contracts { .. } | Job::Unfreeze => return None,
        };
        let part = Part::Group(Box::new(GroupPart { among: whom.clone(), template }));
        Some(Package { name: name.to_owned(), about: String::new(), parts: vec![part] })
    }
}

impl Automation {
    /// The changes it makes of values, as a package; none for a job that is not about values.
    pub fn package(&self) -> Option<Package> {
        self.job.package(&self.name, &self.whom)
    }

    /// Whether it ran on `today`, or, for one of a single day, at all.
    fn has_run(&self, today: FmDate) -> bool {
        let first = if let When::Date { date } = self.when { date.min(today) } else { today };
        self.runs.iter().any(|run| !run.gone && run.date >= first)
    }

    /// Whether it is of a single day and has run on it.
    pub fn is_over(&self) -> bool {
        matches!(self.when, When::Date { date } if self.has_run(date))
    }

    /// The last day it was seen to; the one before `today`, for one that was not seen to yet.
    fn seen_to(&self, today: FmDate) -> FmDate {
        self.looked.map_or_else(|| today.plus_days(-1), |looked| looked.min(today))
    }

    /// Whether it has something to do on `today`: a day of its own has come since it was last seen to.
    pub fn is_due(&self, today: FmDate, calendar: &Calendar) -> bool {
        self.on
            && !self.has_run(today)
            && self.when.first_after(self.seen_to(today), calendar).is_some_and(|day| day <= today)
    }

    /// The next day it runs on, `today` or later; none for one that is over or off, or whose day the game does not
    /// tell yet.
    pub fn next(&self, today: FmDate, calendar: &Calendar) -> Option<FmDate> {
        if !self.on || self.is_over() {
            return None;
        }
        if self.is_due(today, calendar) {
            return Some(today);
        }
        self.when.first_after(today, calendar)
    }

    /// Whether only the game's matches tell if it is due on `today`.
    fn asks_for_matches(&self, today: FmDate) -> bool {
        self.on && self.when == When::Match && self.seen_to(today) < today && !self.has_run(today)
    }

    /// Those of `players` it is to tell of now: whose contracts end within its months, the first to end first and the
    /// better player before the other, and whom it has not told of.
    pub fn contracts<'a>(
        &self,
        players: impl Iterator<Item = &'a PlayerSummary>,
        places: &Places<'_>,
        today: FmDate,
    ) -> Vec<(&'a PlayerSummary, FmDate)> {
        let Job::Contracts { months } = self.job else { return Vec::new() };
        let last = today.plus_months(u16::from(months));
        let ending = players.filter_map(|player| {
            let ends = player.contract_expires.filter(|ends| (today..=last).contains(ends))?;
            let new = self.told.get(&player.uid) != Some(&ends);
            (new && places.includes(&self.whom, &Subject::Player(player))).then_some((player, ends))
        });
        let mut ending: Vec<_> = ending.collect();
        ending.sort_by_key(|(player, ends)| (*ends, std::cmp::Reverse(player.current_ability), player.uid));
        ending
    }

    /// Notes that the players `ending` (see [`Self::contracts`]) are told of in `run`.
    pub fn tell(&mut self, ending: &[(&PlayerSummary, FmDate)], run: &mut Run) {
        // A contract that is over is none he can be told of again.
        self.told.retain(|_, ends| *ends >= run.date);
        self.told.extend(ending.iter().map(|(player, ends)| (player.uid, *ends)));
        run.count = ending.len();
        run.players = ending
            .iter()
            .take(NAMED)
            .map(|(player, ends)| Told {
                uid: player.uid,
                name: player.name.clone(),
                amount: ends.to_number(),
                club: player.club.clone(),
            })
            .collect();
    }

    /// Notes that it was seen to on the day of `run`, and keeps the run: one that did nothing is none, but for an
    /// automation of a single day, and for one that was refused, which is kept once while the reason stays the same.
    pub fn note(&mut self, run: Run) {
        self.looked = Some(run.date);
        if !run.did_something() && !matches!(self.when, When::Date { .. }) {
            let Some(refusal) = &run.refusal else { return };
            let last = self.runs.first_mut().filter(|last| !last.did_something() && !last.gone);
            if let Some(last) = last.filter(|last| last.refusal.as_ref().is_some_and(|r| r.code == refusal.code)) {
                *last = run;
                return;
            }
        }
        self.runs.insert(0, run);
        self.runs.truncate(MOST_RUNS);
    }
}

/// The automations of a career, in the order they were made.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Automations {
    pub list: Vec<Automation>,
}

impl Automations {
    pub fn get(&self, id: u32) -> Option<&Automation> {
        self.list.iter().find(|automation| automation.id == id)
    }

    pub fn get_mut(&mut self, id: u32) -> Result<&mut Automation, AutomationError> {
        self.list.iter_mut().find(|automation| automation.id == id).ok_or(AutomationError::None)
    }

    fn next_id(&self) -> u32 {
        self.list.iter().map(|automation| automation.id).max().unwrap_or(0) + 1
    }

    /// Keeps `draft`, checked before (see [`AutomationDraft::check`]): a new one is on, and an edit leaves the switch
    /// and the history of the one it is of. It is seen to anew from `today` on, the game's day. Answers with its number.
    pub fn keep(&mut self, draft: AutomationDraft, today: Option<FmDate>) -> Result<u32, AutomationError> {
        let AutomationDraft { id, name, when, job, whom } = draft;
        let looked = today.map(|today| today.plus_days(-1));
        let Some(id) = id else {
            if self.list.len() >= MOST_AUTOMATIONS {
                return Err(AutomationError::Full);
            }
            let id = self.next_id();
            let (runs, told) = (Vec::new(), BTreeMap::new());
            self.list.push(Automation { id, name, on: true, when, job, whom, looked, runs, told });
            return Ok(id);
        };
        let held = self.get_mut(id)?;
        if (&held.job, &held.whom) != (&job, &whom) {
            held.told.clear();
        }
        *held = Automation {
            name,
            when,
            job,
            whom,
            looked,
            id,
            on: held.on,
            runs: std::mem::take(&mut held.runs),
            told: std::mem::take(&mut held.told),
        };
        Ok(id)
    }

    /// Switches one on or off. One switched on is seen to from `today` on, the game's day: the days it was off are not
    /// made up for.
    pub fn switch(&mut self, id: u32, on: bool, today: Option<FmDate>) -> Result<(), AutomationError> {
        let held = self.get_mut(id)?;
        if on && !held.on {
            held.looked = today.map(|today| today.plus_days(-1));
        }
        held.on = on;
        Ok(())
    }

    /// Switches every one off.
    pub fn stop(&mut self) {
        self.list.iter_mut().for_each(|automation| automation.on = false);
    }

    pub fn delete(&mut self, id: u32) -> Result<(), AutomationError> {
        self.get_mut(id)?;
        self.list.retain(|automation| automation.id != id);
        Ok(())
    }

    /// Whether any is on and still has a day to come.
    pub fn any_on(&self) -> bool {
        self.list.iter().any(|automation| automation.on && !automation.is_over())
    }

    /// Whether one was seen to on a day after `today`: the game has gone back to a save made before it.
    pub fn is_ahead_of(&self, today: FmDate) -> bool {
        self.list.iter().any(|automation| automation.looked.is_some_and(|looked| looked > today))
    }

    /// The game went back to `today`: the runs of later days are not in the save, and their automations are seen to
    /// anew from `today` on.
    pub fn go_back(&mut self, today: FmDate) {
        for automation in &mut self.list {
            for run in automation.runs.iter_mut().filter(|run| run.date > today) {
                run.gone = true;
            }
            if automation.looked.is_some_and(|looked| looked > today) {
                automation.looked = None;
            }
        }
    }

    /// Whether only the game's matches tell if one of them is due on `today`.
    pub fn ask_for_matches(&self, today: FmDate) -> bool {
        self.list.iter().any(|automation| automation.asks_for_matches(today))
    }

    /// The numbers of those due on `today`, in their order. The others that are on have been seen to with that.
    pub fn due(&mut self, today: FmDate, calendar: &Calendar) -> Vec<u32> {
        let mut due = Vec::new();
        for automation in self.list.iter_mut().filter(|automation| automation.on) {
            if automation.is_due(today, calendar) {
                due.push(automation.id);
            } else {
                automation.looked = Some(today);
            }
        }
        due
    }

    /// Takes over those of `other`, after its own.
    pub fn take_from(&mut self, other: Automations) {
        for automation in other.list {
            let id = self.next_id();
            self.list.push(Automation { id, ..automation });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::clubs::ClubIndex;
    use crate::edit::fields;
    use crate::whom::Named;

    fn table(entity: Entity) -> Vec<Field> {
        fields(&crate::layout_for(27).expect("FM27 layout"), entity)
    }

    fn day(year: u16, month: u8, day: u8) -> FmDate {
        FmDate { year, month, day }
    }

    fn refresh() -> Job {
        Job::Team { steps: vec![TeamStep::Refresh] }
    }

    fn draft(when: When, job: Job) -> AutomationDraft {
        AutomationDraft { id: None, name: "Mine".to_owned(), when, job, whom: Whom::default() }
    }

    /// The one automation that runs on `when`, and the list it is in.
    fn one(when: When) -> Automations {
        let mut list = Automations::default();
        list.keep(draft(when, refresh()), None).expect("kept");
        list
    }

    /// The runs `list` makes as the game stands still on each of `days`, each of which changes something.
    fn runs(list: &mut Automations, days: &[FmDate], calendar: &Calendar) -> Vec<FmDate> {
        let mut ran = Vec::new();
        for &today in days {
            for id in list.due(today, calendar) {
                list.get_mut(id).expect("there").note(Run { changed: 1, ..Run::on(today, 0) });
                ran.push(today);
            }
        }
        ran
    }

    #[test]
    fn each_kind_of_day_is_told() {
        // 15 October 2033 is a Saturday.
        let saturday = day(2033, 10, 15);
        let calendar = Calendar { season: Some((6, 26)), matches: vec![saturday, day(2033, 10, 22)] };
        let next = |when: When, from: FmDate| one(when).list[0].next(from, &calendar);
        assert_eq!(next(When::Day, saturday), Some(saturday));
        assert_eq!(next(When::Weekday { day: 5 }, saturday), Some(saturday));
        assert_eq!(next(When::Weekday { day: 0 }, saturday), Some(day(2033, 10, 17)));
        assert_eq!(next(When::Weekday { day: 4 }, saturday), Some(day(2033, 10, 21)));
        assert_eq!(next(When::Season, saturday), Some(day(2034, 6, 26)));
        assert_eq!(next(When::Season, day(2034, 6, 25)), Some(day(2034, 6, 26)));
        assert_eq!(next(When::Match, saturday), Some(saturday));
        assert_eq!(next(When::Match, day(2033, 10, 16)), Some(day(2033, 10, 22)));
        assert_eq!(next(When::Match, day(2033, 10, 23)), None);
        assert_eq!(next(When::Date { date: day(2033, 12, 1) }, saturday), Some(day(2033, 12, 1)));
        // Without the game's rules or matches, nothing is made up.
        let empty = Calendar::default();
        assert_eq!(one(When::Season).list[0].next(saturday, &empty), None);
        assert_eq!(one(When::Match).list[0].next(saturday, &empty), None);
    }

    #[test]
    fn a_day_that_went_by_is_made_up_for_once() {
        let calendar = Calendar::default();
        let mut mondays = one(When::Weekday { day: 0 });
        // Seen to on a Saturday, then not before the Wednesday of the week after the next: two Mondays went by.
        let days = [day(2033, 10, 15), day(2033, 10, 26), day(2033, 10, 26), day(2033, 10, 30), day(2033, 10, 31)];
        assert_eq!(runs(&mut mondays, &days, &calendar), [day(2033, 10, 26), day(2033, 10, 31)]);
        let mut season = one(When::Season);
        let calendar = Calendar { season: Some((6, 26)), matches: Vec::new() };
        let days = [day(2034, 6, 20), day(2034, 7, 9), day(2034, 7, 10), day(2035, 6, 26)];
        assert_eq!(runs(&mut season, &days, &calendar), [day(2034, 7, 9), day(2035, 6, 26)]);
    }

    #[test]
    fn a_match_day_that_went_by_is_not() {
        let mut matches = one(When::Match);
        let calendar = |days: &[FmDate]| Calendar { season: None, matches: days.to_vec() };
        let (first, second) = (day(2033, 10, 15), day(2033, 10, 22));
        assert!(runs(&mut matches, &[day(2033, 10, 14)], &calendar(&[first, second])).is_empty());
        assert!(matches.ask_for_matches(day(2033, 10, 16)));
        // On the 16th the game's matches from that day on are asked for: the 15th is no longer among them.
        assert!(runs(&mut matches, &[day(2033, 10, 16)], &calendar(&[second])).is_empty());
        assert!(!matches.ask_for_matches(day(2033, 10, 16)));
        assert_eq!(runs(&mut matches, &[second], &calendar(&[second])), [second]);
        assert!(!matches.ask_for_matches(second));
    }

    #[test]
    fn one_of_a_single_day_runs_once() {
        let calendar = Calendar::default();
        let date = day(2033, 12, 1);
        let mut once = one(When::Date { date });
        assert!(once.any_on());
        // It runs though it changes nothing, on the first day the game stands still after its own.
        assert!(once.due(day(2033, 11, 30), &calendar).is_empty());
        assert_eq!(once.due(day(2033, 12, 3), &calendar), [1]);
        once.get_mut(1).expect("there").note(Run::on(day(2033, 12, 3), 0));
        assert!(once.list[0].is_over() && !once.any_on());
        assert_eq!(once.list[0].next(day(2033, 12, 3), &calendar), None);
        assert!(once.due(day(2034, 12, 3), &calendar).is_empty());
        // Given a later day, it has one to come again.
        let later = AutomationDraft { id: Some(1), ..draft(When::Date { date: day(2034, 1, 1) }, Job::Unfreeze) };
        once.keep(later, Some(day(2033, 12, 3))).expect("kept");
        assert_eq!(once.list[0].next(day(2033, 12, 3), &calendar), Some(day(2034, 1, 1)));
        assert_eq!(once.list[0].runs.len(), 1);
        // Kept on a day the game does not stand still on, it is made up for as any other.
        let mut quick = Automations::default();
        quick.keep(draft(When::Date { date }, refresh()), Some(date.plus_days(-1))).expect("kept");
        assert_eq!(quick.due(day(2033, 12, 3), &calendar), [1]);
    }

    #[test]
    fn the_game_goes_back_to_an_earlier_save() {
        let calendar = Calendar::default();
        let mut daily = one(When::Day);
        let days = [day(2033, 10, 15), day(2033, 10, 16), day(2033, 10, 17)];
        assert_eq!(runs(&mut daily, &days, &calendar), days);
        assert!(daily.is_ahead_of(days[1]) && !daily.is_ahead_of(days[2]));
        daily.go_back(days[1]);
        let gone: Vec<bool> = daily.list[0].runs.iter().map(|run| run.gone).collect();
        assert_eq!(gone, [true, false, false]);
        // The day the save is of is not run again, as it may hold what ran on it; the days after it are.
        assert_eq!(runs(&mut daily, &days[1..], &calendar), days[2..]);
        assert_eq!(daily.list[0].runs.len(), 4);

        // One of a single day has it to come again.
        let mut once = one(When::Date { date: days[2] });
        assert_eq!(runs(&mut once, &days, &calendar), days[2..]);
        once.go_back(days[0]);
        assert!(!once.list[0].is_over());
        assert_eq!(runs(&mut once, &days, &calendar), days[2..]);
    }

    #[test]
    fn a_switch_stops_it_and_does_not_make_up_for_what_it_missed() {
        let calendar = Calendar::default();
        let mut daily = one(When::Day);
        daily.switch(1, false, None).expect("off");
        assert!(daily.due(day(2033, 10, 15), &calendar).is_empty());
        assert_eq!((daily.any_on(), daily.list[0].next(day(2033, 10, 15), &calendar)), (false, None));
        let mut mondays = one(When::Weekday { day: 0 });
        assert!(runs(&mut mondays, &[day(2033, 10, 15)], &calendar).is_empty());
        mondays.stop();
        // Off on Monday the 17th, on again on Wednesday.
        mondays.switch(1, true, Some(day(2033, 10, 19))).expect("on");
        assert!(mondays.due(day(2033, 10, 19), &calendar).is_empty());
        assert_eq!(mondays.due(day(2033, 10, 24), &calendar), [1]);
        assert!(matches!(mondays.switch(9, true, None), Err(AutomationError::None)));
    }

    #[test]
    fn runs_that_did_nothing_are_no_history() {
        let mut daily = one(When::Day);
        let refused = |date: FmDate, code: &str| Run {
            refusal: Some(Refusal { code: code.to_owned(), params: BTreeMap::new(), message: String::new() }),
            ..Run::on(date, 0)
        };
        let held = daily.get_mut(1).expect("there");
        held.note(Run::on(day(2033, 10, 15), 0));
        assert_eq!((held.runs.len(), held.looked), (0, Some(day(2033, 10, 15))));
        // The same refusal every day is one line, of the last day.
        held.note(refused(day(2033, 10, 16), "edit.locked"));
        held.note(refused(day(2033, 10, 17), "edit.locked"));
        assert_eq!(held.runs.iter().map(|run| run.date).collect::<Vec<_>>(), [day(2033, 10, 17)]);
        held.note(refused(day(2033, 10, 18), "team.noTactics"));
        held.note(Run { changed: 3, ..Run::on(day(2033, 10, 19), 0) });
        assert_eq!(held.runs.len(), 3);
        for _ in 0..60 {
            held.note(Run { changed: 3, ..Run::on(day(2033, 10, 20), 0) });
        }
        assert_eq!(held.runs.len(), MOST_RUNS);
    }

    #[test]
    fn what_it_changes_is_a_package_the_editor_can_use() {
        let keep = |field: &str, value: i64| Job::Keep {
            field: field.to_owned(),
            limit: Limit::AtLeast,
            value,
            to_age: Some(17),
        };
        let money = |amount: i64| Job::Money { field: "finance.transfer_budget".to_owned(), amount };
        let recipe = Job::Template { template: Box::new(crate::recipes()[0].template.clone()), recipe: None };
        for job in [keep("personality.professionalism", 12), money(5_000_000), recipe] {
            let draft = AutomationDraft {
                whom: Whom { nations: vec![Named { uid: 799, name: "Türkiye".to_owned() }], ..Whom::default() },
                ..draft(When::Season, job)
            };
            draft.check(None, table).unwrap_or_else(|err| panic!("{draft:?}: {err}"));
            let mut list = Automations::default();
            list.keep(draft, None).expect("kept");
            assert!(list.list[0].package().is_some());
            let text = serde_json::to_string(&list).expect("written");
            assert_eq!(serde_json::from_str::<Automations>(&text).expect("read back"), list);
        }
        assert!(one(When::Day).list[0].package().is_none());
    }

    #[test]
    fn a_draft_that_cannot_work_is_refused() {
        let today = Some(day(2033, 10, 15));
        let code = |draft: AutomationDraft| draft.check(today, table).err().map(|err| err.code());
        assert_eq!(code(draft(When::Day, refresh())), None);
        assert_eq!(
            code(AutomationDraft { name: " ".to_owned(), ..draft(When::Day, refresh()) }),
            Some("automation.noName")
        );
        assert_eq!(code(draft(When::Day, Job::Team { steps: Vec::new() })), Some("automation.noSteps"));
        // Only a match has something to boost for.
        let boost = || Job::Team { steps: vec![TeamStep::Boost] };
        assert_eq!(code(draft(When::Day, boost())), Some("automation.noSteps"));
        assert_eq!(code(draft(When::Match, boost())), None);
        assert_eq!(code(draft(When::Date { date: day(2033, 10, 14) }, Job::Unfreeze)), Some("automation.past"));
        assert_eq!(code(draft(When::Date { date: day(2033, 10, 15) }, Job::Unfreeze)), None);
        assert_eq!(code(draft(When::Day, Job::Contracts { months: 0 })), Some("automation.number"));
        let money = Job::Money { field: "finance.balance".to_owned(), amount: 0 };
        assert_eq!(code(draft(When::Season, money)), Some("automation.number"));
        let above = Job::Keep { field: "attribute.stamina".to_owned(), limit: Limit::AtLeast, value: 25, to_age: None };
        assert_eq!(code(draft(When::Day, above)), Some("edit.outOfRange"));
    }

    #[test]
    fn a_contract_is_told_of_once() {
        let player = |uid: u32, ability: u16, ends: Option<FmDate>| {
            let mut player = PlayerSummary::test(uid, &format!("Player {uid}"));
            (player.current_ability, player.contract_expires, player.club_uid) = (ability, ends, Some(1));
            player
        };
        let june = day(2034, 6, 30);
        let mut players = vec![
            player(1, 120, Some(june)),
            player(2, 150, Some(june)),
            player(3, 90, Some(day(2034, 1, 31))),
            player(4, 180, Some(day(2035, 6, 30))),
            player(5, 180, None),
        ];
        let (clubs, own) = (ClubIndex::new(Vec::new()), [1]);
        let places = Places::new(&clubs, &own);
        let mut list = Automations::default();
        list.keep(draft(When::Day, Job::Contracts { months: 6 }), None).expect("kept");
        let held = list.get_mut(1).expect("there");
        let mut told = |players: &[PlayerSummary], today: FmDate| {
            let ending = held.contracts(players.iter(), &places, today);
            let mut run = Run::on(today, 0);
            held.tell(&ending, &mut run);
            run.players.iter().map(|told| told.uid).collect::<Vec<_>>()
        };
        assert_eq!(told(&players, day(2033, 12, 1)), [3]);
        // The first to end first, then the better player.
        assert_eq!(told(&players, day(2033, 12, 30)), [2, 1]);
        assert!(told(&players, day(2033, 12, 31)).is_empty());
        // A new contract that ends soon again is another one.
        players[0].contract_expires = Some(day(2034, 5, 1));
        assert_eq!(told(&players, day(2034, 1, 1)), [1]);
    }

    #[test]
    fn an_earlier_career_s_come_first() {
        let mut earlier = one(When::Day);
        earlier.take_from(one(When::Season));
        let ids: Vec<(u32, When)> = earlier.list.iter().map(|held| (held.id, held.when)).collect();
        assert_eq!(ids, [(1, When::Day), (2, When::Season)]);
        while earlier.list.len() < MOST_AUTOMATIONS {
            earlier.keep(draft(When::Day, refresh()), None).expect("kept");
        }
        assert!(matches!(earlier.keep(draft(When::Day, refresh()), None), Err(AutomationError::Full)));
        earlier.delete(2).expect("deleted");
        assert!(matches!(earlier.delete(2), Err(AutomationError::None)));
        assert_eq!(earlier.keep(draft(When::Day, refresh()), None).expect("kept"), MOST_AUTOMATIONS as u32 + 1);
    }
}
