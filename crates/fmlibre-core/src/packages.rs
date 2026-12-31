//! Packages: sets of changes made to be shared, which hold in any career started from the same database. Worked out for
//! the save the game has loaded as one plan, shown, and written as one batch.
//!
//! ```json
//! {
//!   "fmlibrePackage": 1,
//!   "name": "An open Süper Lig",
//!   "about": "No limit on foreign players, and healthier clubs.",
//!   "parts": [
//!     { "competition": { "uid": 130286, "name": "Trendyol Süper Lig" }, "rule": "foreigners", "atMost": 99 },
//!     { "entity": "club", "among": { "nations": [{ "uid": 799, "name": "Türkiye" }] },
//!       "steps": [{ "field": "finance.balance", "atLeast": 25000000 }] },
//!     { "entity": "player", "each": [
//!       { "uid": 29179241, "name": "Erling Haaland", "born": 20000721, "values": { "attribute.finishing": 100 } }] }
//!   ]
//! }
//! ```
//!
//! A part is one of three things:
//!
//! - a template's steps and conditions (see [`crate::templates`]) for everyone they are for among those `among` names
//!   (see [`crate::whom`]);
//! - values given to people, clubs and national teams one by one, as the game stores them. They are found by their
//!   UIDs, and a person must have been born on the day the part says too: the game gives the people it makes in one
//!   career UIDs that someone else has in another;
//! - a squad rule of a competition, by the game's name for its kind, or every limit on foreign players it has
//!   ([`FOREIGNERS`]), in this season's list, in next season's or in both.
//!
//! The parts work one after another, each on what the ones before it make of the values: where two change the same one,
//! the later one counts. What the save does not have is said, and the rest is planned without it.

use std::collections::{BTreeMap, HashMap};
use std::fmt;

use serde::{Deserialize, Serialize};

use crate::clubs::ClubIndex;
use crate::coded::Coded;
use crate::date::FmDate;
use crate::edit::{Entity, Field};
use crate::mass::{Operation, Planned, Skipped};
use crate::national::NationalIndex;
use crate::players::PlayerIndex;
use crate::realistic::ChangeGroup;
use crate::rules::{CompetitionRules, MOST_RULE_VALUE, RuleError, RuleUnavailable, Season, SquadRule};
use crate::session::Session;
use crate::staff::StaffIndex;
use crate::templates::{Change, DATE_OF_BIRTH, LeftOut, Ready, Step, Subject, Template, TemplateError, read_json};
use crate::transfer::MoveError;
use crate::whom::{Named, Places, Whom};

/// The most parts a package has, the most people or clubs one of them names one by one, and the most its steps are for.
pub const MOST_PARTS: usize = 40;
pub const MOST_NAMED: usize = 10_000;
pub const MOST_IN_GROUP: usize = 10_000;

/// The field no package changes: a team-mate may wear the number in another save.
const SQUAD_NUMBER: &str = "contract.squad_number";

/// Why a value is left alone where the game keeps none (see `EditError::NoRecord`).
const NO_RECORD: &str = "edit.noRecord";

/// What a part on squad rules says for every limit on foreign players, in place of one kind of rule.
pub const FOREIGNERS: &str = "foreigners";

/// The key a shared package starts with, and the version of the format it says.
const MARK: &str = "fmlibrePackage";
const FORMAT: u32 = 1;

/// A named set of changes made to be shared.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Package {
    #[serde(default)]
    pub name: String,
    /// What it is about, in its maker's words.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub about: String,
    pub parts: Vec<Part>,
}

/// One thing a package does.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged, try_from = "serde_json::Value")]
pub enum Part {
    Rule(RulePart),
    Each(EachPart),
    Group(Box<GroupPart>),
}

/// A template's steps for everyone they are for among those named.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GroupPart {
    #[serde(skip_serializing_if = "Whom::is_everyone")]
    pub among: Whom,
    #[serde(flatten)]
    pub template: Template,
}

/// Values given to people, clubs or national teams one by one.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct EachPart {
    pub entity: Entity,
    pub each: Vec<One>,
}

/// One of them, and the values he gets.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct One {
    pub uid: u32,
    /// For the reader, and to say who is not in a save.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub name: String,
    /// The day a person was born on before the package, as a number like 20000721.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub born: Option<i64>,
    /// As the game stores them, by the fields' keys.
    pub values: BTreeMap<String, i64>,
}

/// A squad rule of a competition, set to a count of players.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct RulePart {
    pub competition: Named,
    /// The kind of rule (see [`SquadRule::key`]), or [`FOREIGNERS`].
    pub rule: String,
    /// The most or the least the rule asks for, one of the two: a kind of rule limits one way.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub at_most: Option<i32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub at_least: Option<i32>,
    /// The key of the rule's condition, for one that has one, and the division whose teams it is about.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub condition: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub teams_from: Option<Named>,
    /// Whose list the rule is in; both seasons', without it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub season: Option<Season>,
}

impl RulePart {
    /// The count it sets.
    fn value(&self) -> Option<i32> {
        self.at_most.xor(self.at_least)
    }

    /// Whether it is about `rule`: of the kind it names and limiting the way it says, under the condition it names or
    /// under none; for the limits on foreign players, whatever their conditions unless it names one.
    fn names(&self, rule: &SquadRule) -> bool {
        if rule.at_most() != self.at_most.is_some() {
            return false;
        }
        let teams_from = self.teams_from.as_ref().map(|division| division.uid);
        let condition = (self.condition.as_ref(), teams_from) == (rule.condition.as_ref(), rule.condition_competition);
        if self.rule == FOREIGNERS {
            let any = self.condition.is_none() && teams_from.is_none();
            return rule.limits_foreigners() && (any || condition);
        }
        self.rule == rule.key() && condition
    }

    fn seasons(&self) -> impl Iterator<Item = Season> + '_ {
        let asked = |season: &Season| self.season.is_none_or(|only| only == *season);
        [Season::Current, Season::Next].into_iter().filter(asked)
    }
}

/// Why what was given is no package, or one the editor cannot use.
#[derive(Debug)]
pub enum PackageError {
    NotOne,
    /// It has a part this version does not know, or says it is of a later version of the format.
    Unknown {
        part: String,
    },
    /// Its part with this number, from 1, does not read, or does something the editor does not do.
    Part {
        number: usize,
        err: TemplateError,
    },
    NoParts,
    /// A scenario was ordered without where it is for, or for a place of a kind it is not for.
    NoPlace,
    /// A scenario was ordered with a number out of its range.
    Amount {
        least: i64,
        most: i64,
    },
    /// It has more parts, or names more people and clubs, than a package holds.
    TooLong,
    /// The steps of the part with this number are for more people or clubs of the save than one is for at once.
    TooMany {
        number: usize,
        count: usize,
    },
}

impl fmt::Display for PackageError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            PackageError::NotOne => f.write_str("this is not a package of FMLibreEditor"),
            PackageError::Unknown { part } => {
                write!(f, "this version does not know {part} in the package, which may come from a later one")
            }
            PackageError::Part { number, err: TemplateError::NotOne } => {
                write!(f, "part {number} of the package cannot be read")
            }
            PackageError::Part { number, err } => write!(f, "part {number} of the package: {err}"),
            PackageError::NoParts => f.write_str("the package has nothing in it"),
            PackageError::NoPlace => f.write_str("pick where the scenario is for"),
            PackageError::Amount { least, most } => write!(f, "the scenario takes a number from {least} to {most}"),
            PackageError::TooLong => {
                write!(f, "a package holds up to {MOST_PARTS} parts and {MOST_NAMED} people and clubs by name")
            }
            PackageError::TooMany { number, count } => {
                write!(f, "part {number} of the package is for {count} at once; {MOST_IN_GROUP} is the most")
            }
        }
    }
}

impl std::error::Error for PackageError {}

impl Coded for PackageError {
    fn code(&self) -> &'static str {
        match self {
            PackageError::NotOne => "package.notOne",
            PackageError::Unknown { .. } => "package.unknownPart",
            PackageError::Part { err: TemplateError::NotOne, .. } => "package.part",
            PackageError::Part { err, .. } => err.code(),
            PackageError::NoParts => "package.empty",
            PackageError::NoPlace => "package.noPlace",
            PackageError::Amount { .. } => "package.amount",
            PackageError::TooLong => "package.tooLong",
            PackageError::TooMany { .. } => "package.tooMany",
        }
    }

    fn params(&self) -> Vec<(&'static str, String)> {
        match self {
            PackageError::Unknown { part } => vec![("part", part.clone())],
            PackageError::Part { number, err: TemplateError::NotOne } => vec![("number", number.to_string())],
            PackageError::Part { err, .. } => err.params(),
            PackageError::TooLong => vec![("parts", MOST_PARTS.to_string()), ("named", MOST_NAMED.to_string())],
            PackageError::TooMany { number, count } => {
                vec![("number", number.to_string()), ("count", count.to_string()), ("limit", MOST_IN_GROUP.to_string())]
            }
            PackageError::Amount { least, most } => vec![("min", least.to_string()), ("max", most.to_string())],
            PackageError::NotOne | PackageError::NoParts | PackageError::NoPlace => Vec::new(),
        }
    }
}

impl TryFrom<serde_json::Value> for Part {
    type Error = TemplateError;

    /// The part `value` is: which of the three by the key only that one has. Refuses what it does not know, as reading
    /// it would pass over the rest without a word.
    fn try_from(mut value: serde_json::Value) -> Result<Self, TemplateError> {
        let whole = value.as_object_mut().ok_or(TemplateError::NotOne)?;
        if whole.contains_key("competition") {
            return serde_json::from_value(value).map(Part::Rule).map_err(|_| TemplateError::NotOne);
        }
        if whole.contains_key("each") {
            return serde_json::from_value(value).map(Part::Each).map_err(|_| TemplateError::NotOne);
        }
        let among = whole.remove("among").map(serde_json::from_value::<Whom>).transpose();
        let among = among.map_err(|_| TemplateError::NotOne)?.unwrap_or_default();
        Ok(Part::Group(Box::new(GroupPart { among, template: Template::from_value(value)? })))
    }
}

impl Package {
    /// The text to share it as.
    pub fn to_text(&self) -> String {
        let mut text = serde_json::json!({ MARK: FORMAT });
        if let (Some(whole), Ok(serde_json::Value::Object(mut own))) =
            (text.as_object_mut(), serde_json::to_value(self))
        {
            // The steps of a part need no name of their own.
            for part in own.get_mut("parts").and_then(|parts| parts.as_array_mut()).into_iter().flatten() {
                if let Some(part) = part.as_object_mut()
                    && part.get("name").is_some_and(|name| name == "")
                {
                    part.remove("name");
                }
            }
            whole.extend(own);
        }
        serde_json::to_string_pretty(&text).unwrap_or_default()
    }

    /// The package in `text`, as [`Package::to_text`] writes one. Says which part does not read.
    pub fn from_text(text: &str) -> Result<Self, PackageError> {
        let mut value = read_json(text).ok_or(PackageError::NotOne)?;
        let whole = value.as_object_mut().ok_or(PackageError::NotOne)?;
        let version = whole.remove(MARK).ok_or(PackageError::NotOne)?;
        if version.as_u64() != Some(u64::from(FORMAT)) {
            return Err(PackageError::Unknown { part: format!("{MARK}: {version}") });
        }
        const PARTS: [&str; 3] = ["name", "about", "parts"];
        if let Some(part) = whole.keys().find(|key| !PARTS.contains(&key.as_str())) {
            return Err(PackageError::Unknown { part: part.clone() });
        }
        let parts = whole.get("parts").and_then(|parts| parts.as_array()).ok_or(PackageError::NoParts)?;
        if parts.len() > MOST_PARTS {
            return Err(PackageError::TooLong);
        }
        for (part, number) in parts.iter().zip(1..) {
            Part::try_from(part.clone()).map_err(|err| PackageError::Part { number, err })?;
        }
        serde_json::from_value(value).map_err(|_| PackageError::NotOne)
    }

    /// Whether it can be used: it has parts, no more than a package holds, and each does something the editor does.
    /// `fields` are those of a kind of thing. A value given to someone by name whose field this build lacks is not
    /// refused: it is left alone and said, as the plan does.
    pub fn check(&self, fields: impl Fn(Entity) -> Vec<Field>) -> Result<(), PackageError> {
        let named: usize =
            self.parts.iter().map(|part| if let Part::Each(part) = part { part.each.len() } else { 0 }).sum();
        if self.parts.len() > MOST_PARTS || named > MOST_NAMED {
            return Err(PackageError::TooLong);
        }
        if self.parts.is_empty() {
            return Err(PackageError::NoParts);
        }
        for (part, number) in self.parts.iter().zip(1..) {
            let wrong = |err| PackageError::Part { number, err };
            match part {
                Part::Group(group) => {
                    let entity = group.template.entity;
                    if entity == Entity::Competition {
                        return Err(wrong(TemplateError::WrongEntity { entity }));
                    }
                    group.template.check_steps(&fields(entity)).map_err(wrong)?;
                }
                Part::Each(each) => {
                    if each.entity == Entity::Competition {
                        return Err(wrong(TemplateError::WrongEntity { entity: each.entity }));
                    }
                    if each.each.is_empty() || each.each.iter().any(|one| one.values.is_empty()) {
                        return Err(wrong(TemplateError::NoSteps));
                    }
                    let table: HashMap<String, Field> =
                        fields(each.entity).into_iter().map(|field| (field.key.clone(), field)).collect();
                    for (key, &value) in each.each.iter().flat_map(|one| &one.values) {
                        if let Some(field) = table.get(key) {
                            Operation::Set { value }.fits(field).map_err(|err| wrong(err.into()))?;
                        }
                    }
                }
                Part::Rule(rule) => {
                    let value = rule.value().ok_or_else(|| wrong(TemplateError::NotOne))?;
                    let foreigners = rule.rule == FOREIGNERS;
                    if !(0..=MOST_RULE_VALUE).contains(&value) || (foreigners && rule.at_most.is_none()) {
                        return Err(wrong(TemplateError::NotOne));
                    }
                }
            }
        }
        Ok(())
    }

    /// Whether a part of it is about squad rules, which are to be read before it is worked out.
    pub fn has_rules(&self) -> bool {
        self.parts.iter().any(|part| matches!(part, Part::Rule(_)))
    }
}

/// The save a package is worked out for, as the lists have it.
pub struct SaveLists<'a> {
    pub players: &'a PlayerIndex,
    pub staff: &'a StaffIndex,
    pub clubs: &'a ClubIndex,
    pub nationals: Option<&'a NationalIndex>,
    /// The clubs the user's managers run.
    pub own_clubs: &'a [u32],
    /// The competitions being played with their squad rules, as read last; none where the editor changes no squad rules
    /// in this game.
    pub rules: Option<&'a [CompetitionRules]>,
}

impl<'a> SaveLists<'a> {
    /// Everyone of one kind, the best known first.
    fn everyone(&self, entity: Entity) -> Vec<Subject<'a>> {
        match entity {
            Entity::Player => self.players.search("").into_iter().map(Subject::Player).collect(),
            Entity::Staff => self.staff.search("").into_iter().map(Subject::Staff).collect(),
            Entity::Club => self.clubs.search("").into_iter().map(Subject::Club).collect(),
            Entity::NationalTeam => {
                self.nationals.into_iter().flat_map(|teams| teams.search("")).map(Subject::NationalTeam).collect()
            }
            Entity::Competition => Vec::new(),
        }
    }

    /// The one a part names; none where the save has nobody of that UID, or another person.
    fn find(&self, entity: Entity, one: &One) -> Option<Subject<'a>> {
        let (subject, born) = match entity {
            Entity::Player => {
                self.players.get(one.uid).map(|player| (Subject::Player(player), player.date_of_birth))?
            }
            Entity::Staff => self.staff.get(one.uid).map(|member| (Subject::Staff(member), member.date_of_birth))?,
            Entity::Club => (Subject::Club(self.clubs.get(one.uid)?), None),
            Entity::NationalTeam => (Subject::NationalTeam(self.nationals?.get(one.uid)?), None),
            Entity::Competition => return None,
        };
        one.is_born_on(born).then_some(subject)
    }
}

impl One {
    /// Whether someone born on `born` is who is meant: as the part says, or as it makes him, where it was applied here
    /// already. A day that is not known, here or there, tells nothing.
    fn is_born_on(&self, born: Option<FmDate>) -> bool {
        let (Some(said), Some(born)) = (self.born, born.map(FmDate::to_number)) else { return true };
        born == said || self.values.get(DATE_OF_BIRTH) == Some(&born)
    }
}

/// A squad rule a package changes, as `Session::plan_rule_change` takes one.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PlannedRule {
    /// The competition, and what it is called.
    pub competition: u32,
    pub name: String,
    pub season: Season,
    /// The rule's place in the season's list, its kind and the game's name for that, and which way it limits.
    pub rule: usize,
    pub kind: u16,
    pub kind_name: Option<String>,
    pub compare: i8,
    /// The division whose teams it is about, by name, where the rules read name it.
    pub teams_from: Option<String>,
    pub old: i32,
    pub new: i32,
    /// The competition of the lowest UID among those played under the same lists: the rule is theirs all.
    #[serde(skip)]
    shared: u32,
}

/// Someone a package names whom the save does not have, or a competition it is not playing or has no such rule.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Missing {
    pub entity: Entity,
    pub uid: u32,
    pub name: String,
}

/// A value, or a rule, a package leaves alone, and why.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LeftAlone {
    pub entity: Entity,
    #[serde(flatten)]
    pub skipped: Skipped,
}

/// What one part of a package comes to. A value an earlier part changes already is that one's, with what this one makes
/// of it.
#[derive(Debug, Default)]
pub struct PartPlan {
    /// How many people, clubs, national teams or rules of the save it is for.
    pub found: usize,
    /// How many more its steps would be for if the game kept what they change: it keeps the finances of the clubs it
    /// plays the leagues of alone.
    pub without: usize,
    pub planned: Vec<Planned>,
    pub rules: Vec<PlannedRule>,
    /// Whom it heals, and of how many injuries.
    pub heals: Vec<(u32, String, usize)>,
    /// Whom it keeps from retiring, and the day the game planned, where it had planned one.
    pub keeps_playing: Vec<(u32, String, Option<FmDate>)>,
    /// Whom it names that the save does not have.
    pub missing: Vec<Missing>,
    pub skipped: Vec<LeftAlone>,
    /// The fields it asks for that the editor changes nobody's of in this game: the name is empty, and so is the UID.
    pub closed: Vec<LeftAlone>,
    /// The steps on the game's lists it could not even look at, each reason once.
    pub left: Vec<LeftOut>,
}

impl PartPlan {
    /// How many changes it makes.
    pub fn changes(&self) -> usize {
        self.planned.len() + self.rules.len() + self.heals.len() + self.keeps_playing.len()
    }

    /// Notes a field the editor changes nobody's of in this game, once.
    fn close(&mut self, entity: Entity, field: &str, err: &impl Coded) {
        if !self.closed.iter().any(|left| left.skipped.field == field) {
            self.closed.push(left_alone(entity, 0, "", field, err));
        }
    }
}

/// A package worked out for a save, part by part, ready to be written.
#[derive(Debug, Default)]
pub struct PackagePlan {
    pub parts: Vec<PartPlan>,
    /// Where each value planned is among those of the parts, by whose it is.
    made: HashMap<(Entity, u32), Vec<(usize, usize)>>,
}

impl PackagePlan {
    /// How many changes applying it logs.
    pub fn changes(&self) -> usize {
        self.parts.iter().map(PartPlan::changes).sum()
    }

    /// The part being worked out.
    fn part(&mut self) -> &mut PartPlan {
        if self.parts.is_empty() {
            self.parts.push(PartPlan::default());
        }
        let last = self.parts.len() - 1;
        &mut self.parts[last]
    }

    /// What the parts so far make of the value `field` of the one `whose` is.
    fn value(&self, whose: (Entity, u32), field: &str) -> Option<i64> {
        let places = self.made.get(&whose)?;
        let planned = places.iter().map(|&(part, place)| &self.parts[part].planned[place]);
        planned.into_iter().find(|change| change.field == field).map(|change| change.new)
    }

    /// Adds `change` to the part being worked out, or on top of an earlier change of the same value.
    fn take(&mut self, change: Planned) {
        let here = (self.parts.len() - 1, self.part().planned.len());
        let places = self.made.entry((change.target.entity, change.uid)).or_default();
        let held = places.iter().find(|&&(part, place)| self.parts[part].planned[place].field == change.field);
        match held {
            Some(&(part, place)) => self.parts[part].planned[place].new = change.new,
            None => {
                places.push(here);
                self.parts[here.0].planned.push(change);
            }
        }
    }
}

impl Session {
    /// Works out `package` for the save `lists` are of, from the values the game holds now. Nothing is written. Refused
    /// while the editor writes nothing to this game, and where a part is for more than one is for at once.
    pub fn plan_package(&self, package: &Package, lists: &SaveLists<'_>) -> Result<PackagePlan, PackageError> {
        let places = Places::new(lists.clubs, lists.own_clubs);
        let mut plan = PackagePlan::default();
        for (part, number) in package.parts.iter().zip(1..) {
            plan.parts.push(PartPlan::default());
            match part {
                Part::Group(group) => self.plan_group(group, number, lists, &places, &mut plan)?,
                Part::Each(each) => self.plan_each(each, number, lists, &mut plan)?,
                Part::Rule(rule) => {
                    let uid = rule.competition.uid;
                    let lock = self.structure_lock().or_else(|| self.group_lock(ChangeGroup::Competitions));
                    match (lists.rules, lock) {
                        (None, _) => plan.part().close(Entity::Competition, &rule.rule, &NoRules),
                        (_, Some(lock)) => {
                            plan.part().close(Entity::Competition, &rule.rule, &MoveError::Locked(lock));
                        }
                        (Some(rules), None) => plan_rule(rule, uid, rules, &mut plan),
                    }
                }
            }
        }
        // A value a later part puts back to what it is, and a rule likewise.
        plan.made.clear();
        for part in &mut plan.parts {
            part.planned.retain(|change| change.old != change.new);
            part.rules.retain(|rule| rule.old != rule.new);
        }
        Ok(plan)
    }

    fn plan_group(
        &self,
        part: &GroupPart,
        number: usize,
        lists: &SaveLists<'_>,
        places: &Places<'_>,
        plan: &mut PackagePlan,
    ) -> Result<(), PackageError> {
        let entity = part.template.entity;
        let mut ready = self.ready_template(&part.template).map_err(|err| PackageError::Part { number, err })?;
        // A national team's values are all changed one team at a time by hand, and there are two teams to a nation.
        ready.leave_out(|field| !field.mass && entity != Entity::NationalTeam);
        for (field, err) in ready.closed() {
            plan.part().close(entity, field, err);
        }
        let everyone = lists.everyone(entity).into_iter();
        let wanted: Vec<Subject<'_>> = everyone
            .filter(|subject| places.includes(&part.among, subject))
            .filter(|subject| {
                let whose = (entity, subject.target().uid);
                ready.may_be_for_over(subject, &|field| plan.value(whose, field))
            })
            .collect();
        for subject in wanted {
            self.plan_one(&ready, subject, number, true, plan)?;
        }
        // Counted once their conditions are looked at in the game: a great many may be read for a few.
        match plan.part().found {
            count if count > MOST_IN_GROUP => Err(PackageError::TooMany { number, count }),
            _ => Ok(()),
        }
    }

    fn plan_each(
        &self,
        part: &EachPart,
        number: usize,
        lists: &SaveLists<'_>,
        plan: &mut PackagePlan,
    ) -> Result<(), PackageError> {
        let entity = part.entity;
        let (table, today) = (self.fields(entity), self.game_date());
        for one in &part.each {
            let Some(subject) = lists.find(entity, one) else {
                plan.part().missing.push(Missing { entity, uid: one.uid, name: one.name.clone() });
                continue;
            };
            let steps = one.values.iter().map(|(field, value)| Step::field(field, Change::Stored(*value))).collect();
            let template = Template { name: String::new(), entity, only: Vec::new(), keep_better: false, steps };
            let ready = Ready::new(&template, &table, today, |field| self.field_lock(field));
            let mut ready = ready.map_err(|err| PackageError::Part { number, err })?;
            // A team-mate may wear the number here.
            ready.leave_out(|field| field.key == SQUAD_NUMBER);
            for (field, err) in ready.closed() {
                plan.part().close(entity, field, err);
            }
            self.plan_one(&ready, subject, number, false, plan)?;
        }
        Ok(())
    }

    /// Works out what `ready`, the steps of the part `number`, comes to for `subject` on top of what `plan` has. One of
    /// a `group` whom the game keeps none of the values of is only counted: nobody asked for him by name.
    fn plan_one(
        &self,
        ready: &Ready<'_>,
        subject: Subject<'_>,
        number: usize,
        group: bool,
        plan: &mut PackagePlan,
    ) -> Result<(), PackageError> {
        let target = subject.target();
        let whose = (target.entity, target.uid);
        let one = match self.plan_template_over(ready, subject, &|field| plan.value(whose, field)) {
            Ok(one) => one,
            // Someone who cannot be read is left alone.
            Err(TemplateError::Edit(err)) => {
                let part = plan.part();
                part.found += 1;
                part.skipped.push(left_alone(target.entity, target.uid, subject.name(), "", &err));
                return Ok(());
            }
            Err(err) => return Err(PackageError::Part { number, err }),
        };
        if !one.unmet.is_empty() {
            return Ok(());
        }
        let healed = plan.parts.iter().any(|part| part.heals.iter().any(|(uid, ..)| *uid == one.uid));
        let kept = plan.parts.iter().any(|part| part.keeps_playing.iter().any(|(uid, ..)| *uid == one.uid));
        let part = plan.part();
        let kept_nowhere = one.changes() == 0
            && one.kept.is_empty()
            && one.skipped.len() == ready.asked()
            && one.skipped.iter().all(|skipped| skipped.code == NO_RECORD);
        if group && kept_nowhere {
            part.without += 1;
            return Ok(());
        }
        part.found += 1;
        // What is left alone for everyone is said once (see `PartPlan::closed`).
        let closed = |field: &str| ready.closed().iter().any(|(key, _)| key == field);
        let skipped = one.skipped.into_iter().filter(|skipped| !closed(&skipped.field));
        part.skipped.extend(skipped.map(|skipped| LeftAlone { entity: target.entity, skipped }));
        if let Some(heal) = one.heal.as_ref().filter(|_| !healed) {
            part.heals.push((one.uid, one.name.clone(), heal.injuries));
        }
        if let Some(retirement) = one.retirement.as_ref().filter(|_| !kept) {
            part.keeps_playing.push((one.uid, one.name.clone(), retirement.date));
        }
        for left in one.left {
            let known = part.left.iter().any(|other| (other.step, other.code) == (left.step, left.code));
            if !left.nothing_to_do() && !known {
                part.left.push(left);
            }
        }
        for change in one.planned {
            plan.take(change);
        }
        Ok(())
    }
}

/// Why a part on squad rules is left alone where the editor changes none in this game.
#[derive(Debug)]
struct NoRules;

impl fmt::Display for NoRules {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        RuleUnavailable::Build.fmt(f)
    }
}

impl Coded for NoRules {
    fn code(&self) -> &'static str {
        "rule.unavailable"
    }

    fn params(&self) -> Vec<(&'static str, String)> {
        Vec::new()
    }
}

/// `err`, why the value `field` of someone is left alone; for one nobody's is changed of, without a UID and a name.
fn left_alone(entity: Entity, uid: u32, name: &str, field: &str, err: &impl Coded) -> LeftAlone {
    let skipped = Skipped {
        uid,
        name: name.to_owned(),
        field: field.to_owned(),
        reason: err.to_string(),
        code: err.code(),
        params: err.params().into_iter().collect(),
    };
    LeftAlone { entity, skipped }
}

/// Works out the rules of the competition `uid` that `part` changes, on top of what `plan` has.
fn plan_rule(part: &RulePart, uid: u32, competitions: &[CompetitionRules], plan: &mut PackagePlan) {
    let new = part.value().unwrap_or_default();
    let competition = competitions.iter().find(|rules| rules.competition.uid == uid);
    let name_of = |uid: u32| {
        let found = competitions.iter().find(|rules| rules.competition.uid == uid);
        found.map(|rules| rules.competition.name.clone())
    };
    let mut found = 0;
    for season in part.seasons() {
        let Some(competition) = competition else { continue };
        let shared = competition.shared_with.iter().copied().fold(uid, u32::min);
        for (place, rule) in competition.rules(season).unwrap_or_default().iter().enumerate() {
            if !part.names(rule) {
                continue;
            }
            found += 1;
            let name = &competition.competition.name;
            if !rule.editable() {
                let err = match (0..=MOST_RULE_VALUE).contains(&rule.value) {
                    true => RuleError::NoSource { kind: rule.kind },
                    false => RuleError::NotACount { value: rule.value },
                };
                plan.part().skipped.push(left_alone(Entity::Competition, uid, name, &rule.key(), &err));
                continue;
            }
            // Of a rule of several competitions, one of them has been changed by an earlier part already.
            let same = |held: &&mut PlannedRule| (held.shared, held.season, held.rule) == (shared, season, place);
            if let Some(held) = plan.parts.iter_mut().flat_map(|part| &mut part.rules).find(same) {
                held.new = new;
                continue;
            }
            plan.part().rules.push(PlannedRule {
                competition: uid,
                name: name.clone(),
                season,
                rule: place,
                kind: rule.kind,
                kind_name: rule.name.clone(),
                compare: rule.compare,
                teams_from: rule.condition_competition.and_then(name_of),
                old: rule.value,
                new,
                shared,
            });
        }
    }
    plan.part().found += found;
    if found == 0 {
        let name = competition.map_or_else(|| part.competition.name.clone(), |found| found.competition.name.clone());
        plan.part().missing.push(Missing { entity: Entity::Competition, uid, name });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::edit::fields;
    use crate::templates::Condition;
    use crate::whom::Division;

    /// The package of the module's own example.
    const EXAMPLE: &str = r#"{
        "fmlibrePackage": 1,
        "name": "An open Süper Lig",
        "about": "No limit on foreign players, and healthier clubs.",
        "parts": [
            { "competition": { "uid": 130286, "name": "Trendyol Süper Lig" }, "rule": "foreigners", "atMost": 99 },
            { "entity": "club", "among": { "nations": [{ "uid": 799, "name": "Türkiye" }], "division": "lower" },
              "steps": [{ "field": "finance.balance", "atLeast": 25000000 }] },
            { "entity": "player", "each": [
                { "uid": 29179241, "name": "Erling Haaland", "born": 20000721,
                  "values": { "attribute.finishing": 100 } }] }
        ]
    }"#;

    fn table(entity: Entity) -> Vec<Field> {
        fields(&crate::layout_for(27).expect("FM27 layout"), entity)
    }

    fn refused(text: &str) -> (&'static str, Vec<(&'static str, String)>) {
        let err = Package::from_text(text).and_then(|package| package.check(table)).expect_err("refused");
        (err.code(), err.params())
    }

    fn with_part(part: &str) -> String {
        format!(r#"{{ "fmlibrePackage": 1, "name": "X", "parts": [{part}] }}"#)
    }

    #[test]
    fn a_package_reads_back_from_the_text_it_is_shared_as() {
        let package = Package::from_text(EXAMPLE).expect("a package");
        package.check(table).expect("usable");
        let [Part::Rule(rule), Part::Group(clubs), Part::Each(players)] = &package.parts[..] else {
            panic!("{:?}", package.parts);
        };
        assert_eq!((rule.rule.as_str(), rule.at_most, rule.season), (FOREIGNERS, Some(99), None));
        assert_eq!(clubs.among.division, Some(Division::Lower));
        assert_eq!(clubs.template.steps, vec![Step::field("finance.balance", Change::AtLeast(25_000_000))]);
        assert_eq!(players.each[0].values["attribute.finishing"], 100);
        let text = package.to_text();
        assert_eq!(Package::from_text(&text).expect("read back"), package);
        // A part without a name of its own says none.
        assert_eq!(text.matches("\"name\": \"\"").count(), 0, "{text}");
        // The window has it as JSON without the mark, and gives it back likewise.
        let json = serde_json::to_value(&package).expect("JSON");
        assert_eq!(serde_json::from_value::<Package>(json).expect("from the window"), package);
    }

    #[test]
    fn what_this_version_does_not_know_is_refused_and_said() {
        assert_eq!(refused("hello").0, "package.notOne");
        assert_eq!(refused(r#"{ "fmlibreTemplate": 1 }"#).0, "package.notOne");
        assert_eq!(refused(r#"{ "fmlibrePackage": 2, "parts": [] }"#).0, "package.unknownPart");
        assert_eq!(refused(r#"{ "fmlibrePackage": 1, "parts": [], "moves": [] }"#).1[0].1, "moves");
        assert_eq!(refused(r#"{ "fmlibrePackage": 1, "parts": [] }"#).0, "package.empty");
        // Someone it is for whom it does not know: it would be for everyone.
        let planets = with_part(
            r#"{ "entity": "club", "among": { "planets": [] }, "steps": [{ "field": "reputation", "add": 1 }] }"#,
        );
        assert_eq!(refused(&planets), ("package.part", vec![("number", "1".to_owned())]));
        let moves = with_part(r#"{ "entity": "player", "each": [{ "uid": 1, "values": {}, "club": 3 }] }"#);
        assert_eq!(refused(&moves).0, "package.part");
        let nobody = with_part(r#"{ "entity": "player", "each": [{ "uid": 1, "values": {} }] }"#);
        assert_eq!(refused(&nobody).0, "mass.noOperations");
        // One of the game's objects is an address of the save it was made in, and no value for another.
        for values in [r#"{ "nation": 2130000000000 }"#, r#"{ "current_ability": 999 }"#] {
            let one = with_part(&format!(r#"{{ "entity": "player", "each": [{{ "uid": 1, "values": {values} }}] }}"#));
            assert!(refused(&one).0.starts_with("edit."), "{values}");
        }
        let step = with_part(r#"{ "entity": "player", "steps": [{ "field": "current_ability", "set": 999 }] }"#);
        assert_eq!(refused(&step).0, "edit.outOfRange");
        // A rule limits one way, and a limit on foreign players is a most.
        let both = r#"{ "competition": { "uid": 1 }, "rule": "max_squad_size", "atMost": 25, "atLeast": 20 }"#;
        assert_eq!(refused(&with_part(both)).0, "package.part");
        let least = r#"{ "competition": { "uid": 1 }, "rule": "foreigners", "atLeast": 20 }"#;
        assert_eq!(refused(&with_part(least)).0, "package.part");
        let many = vec![r#"{ "competition": { "uid": 1 }, "rule": "foreigners", "atMost": 9 }"#; MOST_PARTS + 1];
        assert_eq!(refused(&with_part(&many.join(","))).0, "package.tooLong");
    }

    #[test]
    fn someone_else_of_the_same_uid_is_not_who_is_meant() {
        let one = |born: Option<i64>, made: Option<i64>| One {
            uid: 7,
            name: "Him".to_owned(),
            born,
            values: made.map(|day| (DATE_OF_BIRTH.to_owned(), day)).into_iter().collect(),
        };
        let day = FmDate::from_number;
        assert!(one(Some(20000721), None).is_born_on(day(20000721)));
        assert!(!one(Some(20000721), None).is_born_on(day(20160721)));
        // Made younger by the package itself, he is still the one.
        assert!(one(Some(20000721), Some(20150721)).is_born_on(day(20150721)));
        // Nothing to tell them apart by.
        assert!(one(None, None).is_born_on(day(20160721)));
        assert!(one(Some(20000721), None).is_born_on(None));
    }

    fn rule(kind: u16, name: &str, value: i32) -> SquadRule {
        let mut rule = SquadRule::test(kind, name, value);
        rule.unsaved = true;
        rule
    }

    fn part(text: &str) -> RulePart {
        serde_json::from_str(text).expect("a rule's part")
    }

    /// The league of the example with four rules and its cup, whose rules go by the division a side is from.
    fn competitions() -> Vec<CompetitionRules> {
        let mut young = rule(3, "under_23_national_players_in_squad", 4);
        young.compare = 1;
        let mut league = CompetitionRules::test(130286, "Trendyol Süper Lig");
        league.current = vec![
            rule(1, "all_foreign_players_in_squad", 14),
            rule(2, "foreign_over_24_players_in_squad", 10),
            young,
            rule(4, "max_squad_size", 28),
        ];
        league.next = Some(league.current.clone());
        let from = |division: u32, value: i32| {
            let mut rule = rule(5, "all_foreign_players_in_match_squad", value);
            rule.condition = Some("tfrd".to_owned());
            rule.condition_competition = Some(division);
            rule
        };
        let mut cup = CompetitionRules::test(130284, "The Cup");
        cup.current = vec![from(130286, 14), from(463479, 8)];
        vec![league, cup]
    }

    #[test]
    fn every_limit_on_foreign_players_goes_and_the_other_rules_stay() {
        let mut plan = PackagePlan::default();
        plan.part();
        let open = part(r#"{ "competition": { "uid": 130286 }, "rule": "foreigners", "atMost": 99 }"#);
        plan_rule(&open, 130286, &competitions(), &mut plan);
        assert_eq!((plan.parts[0].found, plan.changes()), (4, 4));
        let changed: Vec<(Season, usize, i32, i32)> =
            plan.parts[0].rules.iter().map(|rule| (rule.season, rule.rule, rule.old, rule.new)).collect();
        assert_eq!(
            changed,
            [
                (Season::Current, 0, 14, 99),
                (Season::Current, 1, 10, 99),
                (Season::Next, 0, 14, 99),
                (Season::Next, 1, 10, 99)
            ]
        );
        // A later part on one of them counts, and does not plan it twice.
        let one = part(
            r#"{ "competition": { "uid": 130286 }, "rule": "all_foreign_players_in_squad", "atMost": 5, "season": "next" }"#,
        );
        plan.parts.push(PartPlan::default());
        plan_rule(&one, 130286, &competitions(), &mut plan);
        assert_eq!((plan.parts[1].found, plan.changes()), (1, 4));
        let changed = &plan.parts[0].rules[2];
        assert_eq!((changed.old, changed.new), (14, 5));
        assert!(plan.parts.iter().all(|part| part.missing.is_empty() && part.skipped.is_empty()));
    }

    #[test]
    fn a_rule_is_found_by_its_kind_the_way_it_limits_and_its_condition() {
        let found = |text: &str| {
            let (part, mut plan) = (part(text), PackagePlan::default());
            plan_rule(&part, part.competition.uid, &competitions(), &mut plan);
            let made = plan.part();
            let rules: Vec<(usize, Option<String>)> =
                made.rules.iter().map(|rule| (rule.rule, rule.teams_from.clone())).collect();
            (rules, made.missing.len())
        };
        let cup = |division: &str| {
            format!(
                r#"{{ "competition": {{ "uid": 130284 }}, "rule": "all_foreign_players_in_match_squad", "atMost": 99{division} }}"#
            )
        };
        // The one for the league's sides, by the division's UID; not without saying whose, as there are two.
        let ours = cup(r#", "condition": "tfrd", "teamsFrom": { "uid": 130286 }"#);
        assert_eq!(found(&ours), (vec![(0, Some("Trendyol Süper Lig".to_owned()))], 0));
        assert_eq!(found(&cup("")), (vec![], 1));
        // The other way round, a competition nobody plays, and a rule that is what it would be made already.
        let least = r#"{ "competition": { "uid": 130286 }, "rule": "max_squad_size", "atLeast": 20 }"#;
        assert_eq!(found(least), (vec![], 1));
        assert_eq!(found(r#"{ "competition": { "uid": 5 }, "rule": "foreigners", "atMost": 99 }"#), (vec![], 1));
        let same =
            r#"{ "competition": { "uid": 130286 }, "rule": "max_squad_size", "atMost": 28, "season": "current" }"#;
        assert_eq!(found(same), (vec![(3, None)], 0));
    }

    #[test]
    fn a_rule_no_record_keeps_is_left_alone_and_said() {
        let mut found = competitions();
        found[0].current[0].unsaved = false;
        found[0].current[1].value = 100_000;
        let mut plan = PackagePlan::default();
        let open = r#"{ "competition": { "uid": 130286 }, "rule": "foreigners", "atMost": 99, "season": "current" }"#;
        plan_rule(&part(open), 130286, &found, &mut plan);
        assert_eq!((plan.part().found, plan.changes()), (2, 0));
        let codes: Vec<&str> = plan.part().skipped.iter().map(|left| left.skipped.code).collect();
        assert_eq!(codes, ["rule.noSource", "rule.notACount"]);
        assert_eq!(plan.part().skipped[0].skipped.field, "all_foreign_players_in_squad");
    }

    #[test]
    fn the_later_change_of_a_value_counts_and_starts_from_the_first() {
        let target = crate::edit::Target { entity: Entity::Player, uid: 7, address: 0, shift: 0 };
        let change = |field: &str, old: i64, new: i64| Planned {
            target,
            uid: 7,
            name: "Him".to_owned(),
            field: field.to_owned(),
            old,
            new,
        };
        let mut plan = PackagePlan::default();
        plan.part();
        plan.take(change("potential_ability", 150, 170));
        plan.take(change("current_ability", 120, 130));
        let whose = (Entity::Player, 7);
        assert_eq!(plan.value(whose, "potential_ability"), Some(170));
        assert_eq!(plan.value((Entity::Staff, 7), "potential_ability"), None);
        plan.parts.push(PartPlan::default());
        plan.take(change("potential_ability", 170, 180));
        plan.take(change("attribute.pace", 60, 70));
        assert_eq!((plan.parts[0].planned.len(), plan.parts[1].planned.len(), plan.changes()), (2, 1, 3));
        let first = &plan.parts[0].planned[0];
        assert_eq!((first.old, first.new), (150, 180));
        assert_eq!(plan.value(whose, "attribute.pace"), Some(70));
    }

    #[test]
    fn an_age_is_only_set_through_a_date_of_birth() {
        let young = |field: &str, age: i64| GroupPart {
            among: Whom::default(),
            template: Template {
                name: String::new(),
                entity: Entity::Player,
                only: vec![Condition { field: "age".to_owned(), at_least: Some(19), at_most: None }],
                keep_better: false,
                steps: vec![Step::field(field, Change::YearsOld(age))],
            },
        };
        let check = |field: &str, age: i64| {
            let parts = vec![Part::Group(Box::new(young(field, age)))];
            let package = Package { name: String::new(), about: String::new(), parts };
            package.check(table).map_err(|err| err.code())
        };
        assert_eq!(check("date_of_birth", 18), Ok(()));
        assert_eq!(check("date_of_birth", 3), Err("edit.outOfRange"));
        assert_eq!(check("contract.expires", 18), Err("edit.unsupported"));
    }
}
