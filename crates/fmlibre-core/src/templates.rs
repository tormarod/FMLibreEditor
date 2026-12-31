//! Templates: named sets of changes to a player, a member of staff or a club, worked out as one plan from the values the
//! game holds now and written as one batch. The app keeps the user's own and shares them as JSON; the recipes it comes
//! with are templates too (see `recipes.rs`).
//!
//! A template says what kind of thing it is for, whom among them (`only`), what it does step by step, and whether a
//! value that is better already stays (`keepBetter`):
//!
//! ```json
//! {
//!   "name": "Youth plan",
//!   "entity": "player",
//!   "only": [{ "field": "age", "atMost": 21 }],
//!   "keepBetter": true,
//!   "steps": [
//!     { "field": "potential_ability", "add": 15 },
//!     { "field": "personality.professionalism", "atLeast": 15 },
//!     { "field": "attribute.injury_proneness", "atMost": 6 },
//!     { "group": "technical", "for": "outfield", "atLeastByAge": [[16, 11], [21, 14]] },
//!     { "do": "heal" }
//!   ]
//! }
//! ```
//!
//! Values are written as the game shows them: an attribute from 1 to 20, money in pounds, a day as 20340630. A step
//! names a field the editor writes (see [`crate::edit`]) or a whole group of attributes; several steps for a field work
//! one after another, each on what the one before it made. A value nobody has set (no asking price, a contract without an
//! end) meets no condition, and is only changed by a step that sets it, a day not even then. Two steps change the game's
//! own lists and have a plan of their own, healing ([`ListStep::Heal`]) and keeping a player from retiring
//! ([`ListStep::KeepPlaying`]).
//!
//! A plan never has someone's current ability above his potential: a step on one of the two stops at the other, and
//! where both are changed the potential goes up to the ability. It says which values change, which stay because they
//! are as good already, which are left alone and why, and which of the steps on the game's lists have nothing to do.

use std::collections::BTreeMap;
use std::fmt;

use serde::{Deserialize, Serialize};

use crate::clubs::{ClubSummary, SUPPORTER_MIX};
use crate::coded::Coded;
use crate::date::FmDate;
use crate::details::ATTRIBUTE_GROUPS;
use crate::edit::{EditError, Entity, Field, Kind, Scale, Target, lower_is_better};
use crate::health::Lock;
use crate::mass::{ONE_AT_A_TIME, Operation, Planned, Skipped, Verdict};
use crate::medical::HealPlan;
use crate::national::NationalTeamSummary;
use crate::players::{PLAYABLE_RATING, PlayerSummary};
use crate::realistic::ChangeGroup;
use crate::retirement::{Planned as Retirements, RetirementPlan};
use crate::session::Session;
use crate::staff::{STAFF_ATTRIBUTE_GROUPS, StaffSummary};
use crate::transfer::MoveError;

/// The most steps and conditions a template holds.
pub const MOST_STEPS: usize = 200;
pub const MOST_CONDITIONS: usize = 10;

/// The condition on someone's age, which is no field.
const AGE: &str = "age";

/// The field an age is set through, and the ages it may be set to: from the youngest the game has players of to where
/// [`MOST_YEARS`](crate::mass::MOST_YEARS) still reach everyone it is likely to be asked of.
pub(crate) const DATE_OF_BIRTH: &str = "date_of_birth";
pub const AGES: std::ops::RangeInclusive<i64> = 14..=70;

/// The two abilities, the first of which is never above the second.
const ABILITY: &str = "current_ability";
const POTENTIAL: &str = "potential_ability";

/// The key a shared template starts with, and the version of the format it says.
const MARK: &str = "fmlibreTemplate";
const FORMAT: u32 = 1;

/// The fields of the six kinds of a club's supporters.
const MIX: &str = "supporter_mix.";

/// A named set of changes to one kind of thing.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", from = "TemplateFile")]
pub struct Template {
    pub name: String,
    pub entity: Entity,
    /// Whom it is for: those who meet every one of these; everyone, without one.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub only: Vec<Condition>,
    /// Leaves a value alone where a step would make it worse.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub keep_better: bool,
    pub steps: Vec<Step>,
}

/// A template as a file has it: those the app kept before templates had steps held stored values of fields.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct TemplateFile {
    #[serde(default)]
    name: String,
    entity: Entity,
    #[serde(default)]
    only: Vec<Condition>,
    #[serde(default)]
    keep_better: bool,
    #[serde(default)]
    steps: Vec<Step>,
    #[serde(default)]
    values: Vec<StoredValue>,
}

#[derive(Deserialize)]
struct StoredValue {
    field: String,
    value: i64,
}

impl From<TemplateFile> for Template {
    fn from(file: TemplateFile) -> Self {
        let mut steps = file.steps;
        steps.extend(file.values.into_iter().map(|held| Step::field(&held.field, Change::Stored(held.value))));
        Self { name: file.name, entity: file.entity, only: file.only, keep_better: file.keep_better, steps }
    }
}

/// A value someone must have for a template to be for him, as the game shows it: one of the two ends at least.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Condition {
    /// `age`, or the key of a field.
    pub field: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub at_least: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub at_most: Option<i64>,
}

impl Condition {
    fn met(&self, value: i64) -> bool {
        self.at_least.is_none_or(|least| value >= least) && self.at_most.is_none_or(|most| value <= most)
    }
}

/// One thing a template does.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Step {
    /// Changes one field, or every attribute of a group, for those it is for.
    Fields {
        #[serde(flatten)]
        fields: Fields,
        #[serde(default, rename = "for", skip_serializing_if = "Who::is_anyone")]
        who: Who,
        #[serde(flatten)]
        change: Change,
    },
    /// Changes one of the game's own lists.
    List {
        #[serde(rename = "do")]
        list: ListStep,
    },
}

impl Step {
    pub fn field(key: &str, change: Change) -> Self {
        Step::Fields { fields: Fields::Field(key.to_owned()), who: Who::Anyone, change }
    }

    pub fn group(name: &str, who: Who, change: Change) -> Self {
        Step::Fields { fields: Fields::Group(name.to_owned()), who, change }
    }
}

/// The steps that change the game's own lists; both are a player's.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ListStep {
    /// Heals every current injury, as Heal does.
    Heal,
    /// Takes the retirement the game plans for him out of its plans, and gives him the trait "Will play football as
    /// long as possible" in place of "Will retire at top", as Prevent retirement does.
    KeepPlaying,
}

/// The fields a step changes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Fields {
    /// The field with this key, such as `potential_ability` or `attribute.stamina`.
    Field(String),
    /// Every attribute of this group, such as `technical` (see [`ATTRIBUTE_GROUPS`] and [`STAFF_ATTRIBUTE_GROUPS`]).
    Group(String),
}

/// The players a step is for.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Who {
    #[default]
    Anyone,
    /// Those the game plays in goal: rated [`PLAYABLE_RATING`] or more there.
    Goalkeepers,
    /// Everyone else.
    Outfield,
}

impl Who {
    fn is_anyone(&self) -> bool {
        *self == Who::Anyone
    }

    fn includes(self, facts: &Facts) -> bool {
        match self {
            Who::Anyone => true,
            Who::Goalkeepers => facts.goalkeeper,
            Who::Outfield => !facts.goalkeeper,
        }
    }
}

/// What a step does to a value, written as the game shows it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Change {
    /// Makes it this.
    Set(i64),
    /// Makes it this, as the game stores it: a value kept from a change, on the finer scale of an attribute.
    Stored(i64),
    /// Adds this, which may be negative.
    Add(i64),
    /// Multiplies it by this many hundredths.
    Percent(i64),
    /// Raises it to this, and leaves a higher one as it is.
    AtLeast(i64),
    /// Lowers it to this, and leaves a lower one as it is.
    AtMost(i64),
    /// Raises it to what his age asks for: the value beside the first age in the list that he is not older than, and
    /// the last one's for anyone older.
    AtLeastByAge(Vec<(u16, i64)>),
    /// Moves a date by this many years.
    AddYears(i64),
    /// Makes someone this old: his date of birth moves by whole years, and keeps its day.
    YearsOld(i64),
    /// A date made to run until this many years after the game's date at least, by whole years (see
    /// [`Operation::AtLeastByYears`]).
    YearsAhead(i64),
}

impl Change {
    /// `err`, about what the change asks of `field`, with the values as the game shows them, as the change has them.
    fn as_shown(&self, field: &Field, err: EditError) -> EditError {
        let asked = match self {
            Change::Set(shown) | Change::AtLeast(shown) | Change::AtMost(shown) => Some(*shown),
            _ => None,
        };
        match (err, asked) {
            (EditError::OutOfRange { field: key, .. }, Some(value)) => {
                let (min, max) = (field.scale.shown(field.min), field.scale.shown(field.max));
                EditError::OutOfRange { field: key, value, min, max }
            }
            (err, _) => err,
        }
    }

    /// The operation the change is for `field` and the one `facts` describe, with its value as the field stores it.
    fn operation(&self, field: &Field, facts: &Facts) -> Result<Operation, EditError> {
        let unsupported = |reason| EditError::Unsupported { field: field.key.clone(), reason };
        let stored = |shown: i64| field.scale.stored(shown);
        Ok(match *self {
            Change::Set(shown) => Operation::Set { value: stored(shown) },
            Change::Stored(value) => Operation::Set { value },
            Change::Add(shown) => Operation::Add { amount: stored(shown) },
            Change::Percent(percent) => Operation::Scale { percent },
            Change::AtLeast(shown) => Operation::AtLeast { value: stored(shown) },
            Change::AtMost(shown) => Operation::AtMost { value: stored(shown) },
            Change::AtLeastByAge(ref by_age) => {
                let age = facts.age.ok_or_else(|| unsupported("the player's age is not known"))?;
                let shown =
                    by_age.iter().find(|&&(oldest, _)| age <= oldest).or(by_age.last()).map(|&(_, value)| value);
                let shown = shown.ok_or_else(|| unsupported("the template has no value for his age"))?;
                Operation::AtLeast { value: stored(shown) }
            }
            Change::AddYears(years) => Operation::AddYears { years },
            Change::YearsOld(age) => {
                if field.key != DATE_OF_BIRTH {
                    return Err(unsupported("only a date of birth is set by an age"));
                }
                if !AGES.contains(&age) {
                    let (min, max) = (*AGES.start(), *AGES.end());
                    return Err(EditError::OutOfRange { field: field.key.clone(), value: age, min, max });
                }
                let now = facts.age.ok_or_else(|| unsupported("the player's age is not known"))?;
                Operation::AddYears { years: i64::from(now) - age }
            }
            Change::YearsAhead(years) => {
                let day = facts.today.and_then(|today| today.plus_years(years));
                let day = day.ok_or_else(|| unsupported("the in-game date is not known"))?;
                Operation::AtLeastByYears { value: day.to_number() }
            }
        })
    }
}

/// The player, member of staff, club or national team changes are worked out for, as the lists have it.
#[derive(Debug, Clone, Copy)]
pub enum Subject<'a> {
    Player(&'a PlayerSummary),
    Staff(&'a StaffSummary),
    Club(&'a ClubSummary),
    /// A national team, which only a package has changes for (see `packages.rs`).
    NationalTeam(&'a NationalTeamSummary),
}

impl Subject<'_> {
    pub(crate) fn target(&self) -> Target {
        match self {
            Subject::Player(player) => player.target(),
            Subject::Staff(member) => member.target(),
            Subject::Club(club) => club.target(),
            Subject::NationalTeam(team) => team.target(),
        }
    }

    pub(crate) fn name(&self) -> &str {
        match self {
            Subject::Player(player) => &player.name,
            Subject::Staff(member) => &member.name,
            Subject::Club(club) => &club.name,
            Subject::NationalTeam(team) => &team.name,
        }
    }

    fn facts(&self, today: Option<FmDate>) -> Facts {
        match self {
            Subject::Player(player) => {
                let goalkeeper = player.position_ratings[0] >= PLAYABLE_RATING;
                Facts { age: player.age, goalkeeper, today }
            }
            Subject::Staff(member) => Facts { age: member.age, goalkeeper: false, today },
            Subject::Club(_) | Subject::NationalTeam(_) => Facts { today, ..Facts::default() },
        }
    }
}

/// What a template's steps go by: who the player is, and the game's date.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct Facts {
    pub age: Option<u16>,
    pub goalkeeper: bool,
    pub today: Option<FmDate>,
}

/// The attributes of the group `name` of `entity`, by their fields' keys; none where it has no such group.
fn group_keys(entity: Entity, name: &str) -> Vec<String> {
    let groups = match entity {
        Entity::Player => ATTRIBUTE_GROUPS,
        Entity::Staff => STAFF_ATTRIBUTE_GROUPS,
        _ => &[],
    };
    let keys = groups.iter().filter(|(group, _)| *group == name).flat_map(|(_, keys)| keys.iter());
    keys.map(|key| format!("attribute.{key}")).collect()
}

/// A template looked up among the fields of this game's layout, to be worked out for one after another.
#[derive(Debug)]
pub struct Ready<'a> {
    template: &'a Template,
    today: Option<FmDate>,
    /// The fields the steps change and the conditions look at, each once.
    fields: Vec<Field>,
    steps: Vec<ReadyStep<'a>>,
    /// The conditions, with the field each looks at; none for his age.
    only: Vec<(&'a Condition, Option<usize>)>,
    /// The values the steps name that the editor writes nobody's of: the layout has no such field, or its own check
    /// did not pass.
    closed: Vec<(String, EditError)>,
    /// What keeps the editor from writing the game's own lists, where a step does.
    lists: Option<Lock>,
    /// The retirements the game has planned, read once, where a step takes players out of them.
    retirements: Option<Retirements>,
}

/// A step on fields, by their places in [`Ready::fields`].
#[derive(Debug)]
struct ReadyStep<'a> {
    places: Vec<usize>,
    who: Who,
    change: &'a Change,
}

impl<'a> Ready<'a> {
    /// `template` among `table`, the fields of its kind of thing; `lock` says what keeps a field from being written.
    pub(crate) fn new(
        template: &'a Template,
        table: &[Field],
        today: Option<FmDate>,
        lock: impl Fn(&Field) -> Option<Lock>,
    ) -> Result<Self, TemplateError> {
        let mut ready = Self {
            template,
            today,
            fields: Vec::new(),
            steps: Vec::new(),
            only: Vec::new(),
            closed: Vec::new(),
            lists: None,
            retirements: None,
        };
        for step in &template.steps {
            let Step::Fields { fields, who, change } = step else { continue };
            let keys = match fields {
                Fields::Field(key) => vec![key.clone()],
                // A group's attribute this layout does not place is not one of the game's here.
                Fields::Group(name) => {
                    let known = |key: &String| table.iter().any(|field| field.key == *key);
                    group_keys(template.entity, name).into_iter().filter(known).collect()
                }
            };
            let mut places = Vec::with_capacity(keys.len());
            for key in keys {
                if ready.closed.iter().any(|(closed, _)| *closed == key) {
                    continue;
                }
                let Some(place) = ready.place(table, &key) else {
                    ready.closed.push((key.clone(), EditError::UnknownField { entity: template.entity, key }));
                    continue;
                };
                match lock(&ready.fields[place]) {
                    // What keeps the editor from writing anything refuses the template; a check of one part of the
                    // game that did not pass only leaves that part's fields alone.
                    Some(lock @ (Lock::UnknownBuild | Lock::SaveChanged)) => return Err(TemplateError::Locked(lock)),
                    Some(lock) => ready.closed.push((key.clone(), EditError::Locked { field: key, lock })),
                    None => places.push(place),
                }
            }
            ready.steps.push(ReadyStep { places, who: *who, change });
        }
        for condition in &template.only {
            let place = match condition.field.as_str() {
                AGE => None,
                key => Some(ready.place(table, key).ok_or_else(|| {
                    TemplateError::Edit(EditError::UnknownField { entity: template.entity, key: key.to_owned() })
                })?),
            };
            ready.only.push((condition, place));
        }
        // One of the two abilities is changed with an eye on the other (see `order_abilities`).
        if ready.fields.iter().any(|field| [ABILITY, POTENTIAL].contains(&field.key.as_str())) {
            for key in [ABILITY, POTENTIAL] {
                let _ = ready.place(table, key);
            }
        }
        Ok(ready)
    }

    /// The place of the field `key` among those looked at, taken from `table` the first time it is asked for.
    fn place(&mut self, table: &[Field], key: &str) -> Option<usize> {
        if let Some(place) = self.fields.iter().position(|field| field.key == key) {
            return Some(place);
        }
        self.fields.push(table.iter().find(|field| field.key == key)?.clone());
        Some(self.fields.len() - 1)
    }

    /// The operations the steps come to for the one `facts` describe, field by field, in their order.
    #[cfg(test)]
    pub(crate) fn operations(&self, facts: &Facts) -> Vec<(&Field, Result<Vec<Operation>, EditError>)> {
        self.placed_operations(facts).into_iter().map(|(place, found)| (&self.fields[place], found)).collect()
    }

    /// The fields the steps name that the editor writes nobody's of, and why.
    pub(crate) fn closed(&self) -> &[(String, EditError)] {
        &self.closed
    }

    /// The operations the steps come to for the one `facts` describe, by the fields' places: those of each field in
    /// their order, or why one of them cannot be done.
    fn placed_operations(&self, facts: &Facts) -> Vec<(usize, Result<Vec<Operation>, EditError>)> {
        let mut operations: Vec<(usize, Result<Vec<Operation>, EditError>)> = Vec::new();
        for step in self.steps.iter().filter(|step| step.who.includes(facts)) {
            for &place in &step.places {
                let field = &self.fields[place];
                let operation = step.change.operation(field, facts);
                let operation = operation.and_then(|operation| operation.fits(field).map(|()| operation));
                match operations.iter_mut().find(|(earlier, _)| *earlier == place) {
                    None => operations.push((place, operation.map(|operation| vec![operation]))),
                    Some((_, found)) => match (operation, found.as_mut()) {
                        (Ok(operation), Ok(earlier)) => earlier.push(operation),
                        // A value set does not ask what came before it.
                        (Ok(operation @ Operation::Set { .. }), Err(_)) => *found = Ok(vec![operation]),
                        (Ok(_), Err(_)) => {}
                        (Err(err), _) => *found = Err(err),
                    },
                }
            }
        }
        operations
    }

    /// The conditions someone does not meet: his age is known without a look at the game, and `values`, those of the
    /// fields, are asked for only if he meets it.
    fn unmet(&self, facts: &Facts, values: Option<&[Option<i64>]>) -> Vec<Unmet> {
        let shown = |place: &Option<usize>| match place {
            None => facts.age.map(i64::from),
            Some(place) => {
                let field = &self.fields[*place];
                let stored = values?.get(*place).copied().flatten().filter(|&stored| !field.is_unset(stored));
                stored.map(|stored| field.scale.shown(stored))
            }
        };
        let asked = self.only.iter().filter(|(_, place)| place.is_none() || values.is_some());
        asked
            .map(|(condition, place)| (condition, shown(place)))
            .filter(|(condition, value)| !value.is_some_and(|value| condition.met(value)))
            .map(|(condition, value)| Unmet { condition: (*condition).clone(), value })
            .collect()
    }

    /// Keeps the current ability `plan` would write at or under the potential (see [`abilities_in_order`]); `values` are
    /// those of the fields.
    fn order_abilities(&self, plan: &mut TemplatePlan, values: &[Option<i64>]) {
        let held = |key: &str| {
            let place = self.fields.iter().position(|field| field.key == key)?;
            values.get(place).copied().flatten()
        };
        let (Some(ability), Some(potential)) = (held(ABILITY), held(POTENTIAL)) else {
            return;
        };
        let new = |key: &str| plan.planned.iter().find(|change| change.field == key).map(|change| change.new);
        let planned = (new(ABILITY), new(POTENTIAL));
        let (now_ability, now_potential) = abilities_in_order((ability, potential), planned);
        for (key, old, new) in [(ABILITY, ability, now_ability), (POTENTIAL, potential, now_potential)] {
            let Some(at) = plan.planned.iter().position(|change| change.field == key) else {
                continue;
            };
            if new == old {
                plan.planned.remove(at);
                plan.kept.push(Kept { field: key.to_owned(), value: old });
            } else {
                plan.planned[at].new = new;
            }
        }
    }

    /// How many fields the steps change.
    pub(crate) fn asked(&self) -> usize {
        let mut places: Vec<usize> = self.steps.iter().flat_map(|step| &step.places).copied().collect();
        places.sort_unstable();
        places.dedup();
        places.len()
    }

    /// Whether the template may be for `subject`, by what is known of him without a look at the game: his age.
    pub fn may_be_for(&self, subject: &Subject<'_>) -> bool {
        self.may_be_for_over(subject, &|_| None)
    }

    /// The same once changes planned before leave some of his values as `made` says (see
    /// [`Session::plan_template_over`]).
    pub(crate) fn may_be_for_over(&self, subject: &Subject<'_>, made: &dyn Fn(&str) -> Option<i64>) -> bool {
        self.unmet(&self.facts(subject, made), None).is_empty()
    }

    /// What the steps go by for `subject`, whose date of birth may be another by then.
    fn facts(&self, subject: &Subject<'_>, made: &dyn Fn(&str) -> Option<i64>) -> Facts {
        let facts = subject.facts(self.today);
        match made(DATE_OF_BIRTH).and_then(FmDate::from_number) {
            Some(born) => Facts { age: self.today.and_then(|today| born.age_on(today)), ..facts },
            None => facts,
        }
    }

    /// Takes the fields `single` says are changed one person at a time out of the steps, and counts them among the ones
    /// the editor writes nobody's of.
    pub(crate) fn leave_out(&mut self, single: impl Fn(&Field) -> bool) {
        let Self { fields, steps, closed, .. } = self;
        for step in steps {
            step.places.retain(|&place| {
                let field = &fields[place];
                let out = single(field);
                if out && !closed.iter().any(|(key, _)| *key == field.key) {
                    let err = EditError::Unsupported { field: field.key.clone(), reason: ONE_AT_A_TIME };
                    closed.push((field.key.clone(), err));
                }
                !out
            });
        }
    }

    /// Whether the template has the step `wanted`.
    fn has(&self, wanted: ListStep) -> bool {
        self.template.steps.iter().any(|step| matches!(step, Step::List { list } if *list == wanted))
    }
}

/// Whether `new` is a worse value of the field `key` than `old`: lower, or higher where lower is better; never where
/// neither way is better (a date, a wage, a trait).
fn worse(field: &Field, old: i64, new: i64) -> bool {
    const RATED: [&str; 7] =
        ["attribute.", "personality.", "position.", "reputation.", "facilities.", "international.", "stadium."];
    const RATED_ALONE: [&str; 16] = [
        ABILITY,
        POTENTIAL,
        "reputation",
        "condition",
        "match_sharpness",
        "morale",
        "contract.happiness",
        "contract.playing_time_happiness",
        "youth_rating",
        "finance.balance",
        "finance.transfer_budget",
        "finance.wage_budget",
        "finance.total_wage_budget",
        "attendance",
        "min_attendance",
        "max_attendance",
    ];
    let key = field.key.as_str();
    if lower_is_better(key) || matches!(key, "personality.controversy" | "jadedness") {
        return new > old;
    }
    let rated = RATED.iter().any(|group| key.starts_with(group)) || RATED_ALONE.contains(&key);
    rated && field.kind != Kind::Date && new < old
}

/// A value a template leaves as it is because it is as good already, or better.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Kept {
    pub field: String,
    /// As stored.
    pub value: i64,
}

/// A step on the game's lists that a template leaves out, and why: the reason in English, and its code with the values
/// it names, so the app can say it in another language.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LeftOut {
    pub step: ListStep,
    pub reason: String,
    pub code: &'static str,
    pub params: BTreeMap<&'static str, String>,
}

impl LeftOut {
    /// Whether the step only has nothing to do for someone, and could run.
    pub(crate) fn nothing_to_do(&self) -> bool {
        matches!(self.code, "heal.notInjured" | "retirement.none")
    }
}

/// A condition someone does not meet, and his value, as the game shows it; none where he has none.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Unmet {
    #[serde(flatten)]
    pub condition: Condition,
    pub value: Option<i64>,
}

/// A template worked out for one player, member of staff or club from the values the game holds now, ready to be
/// written.
#[derive(Debug, Clone)]
pub struct TemplatePlan {
    pub entity: Entity,
    pub uid: u32,
    pub name: String,
    /// The conditions he does not meet: with one of them nothing is planned.
    pub unmet: Vec<Unmet>,
    /// The values that change.
    pub planned: Vec<Planned>,
    /// The values that stay, as good already as the template would make them.
    pub kept: Vec<Kept>,
    /// The values left alone, and why.
    pub skipped: Vec<Skipped>,
    /// Healing his injuries, where he has any.
    pub heal: Option<HealPlan>,
    /// Keeping him from retiring, where there is something to write for it.
    pub retirement: Option<RetirementPlan>,
    /// The steps on the game's lists that have nothing to do, or cannot run.
    pub left: Vec<LeftOut>,
}

impl TemplatePlan {
    /// How many writes applying the plan logs: one for each value, and one for each step on the game's lists.
    pub fn changes(&self) -> usize {
        self.planned.len() + usize::from(self.heal.is_some()) + usize::from(self.retirement.is_some())
    }
}

/// A template worked out for many at once.
#[derive(Debug, Default)]
pub struct MassPlan {
    /// How many of them it is for: those who meet its conditions.
    pub matching: usize,
    pub planned: Vec<Planned>,
    pub skipped: Vec<Skipped>,
    /// How many of them have nothing to change.
    pub unchanged: usize,
    /// Whom it heals, and of how many injuries.
    pub heals: Vec<(u32, String, usize)>,
    /// Whom it keeps from retiring, and the day the game planned, where it had planned one.
    pub keeps_playing: Vec<(u32, String, Option<FmDate>)>,
    /// The steps on the game's lists that it could not even look at for some of them, each reason once: a check of the
    /// game did not pass. One with nothing to do for someone is not among them.
    pub left: Vec<LeftOut>,
}

#[derive(Debug)]
pub enum TemplateError {
    /// There is no recipe with this key.
    NoRecipe {
        key: String,
    },
    /// A template of one kind of thing asked for another.
    WrongEntity {
        entity: Entity,
    },
    /// The editor writes nothing to this game now (see [`Lock`]).
    Locked(Lock),
    Edit(EditError),
    /// What was given is no template.
    NotOne,
    /// It has a part this version does not know, or says it is of a later version of the format.
    Unknown {
        part: String,
    },
    /// Its step with this number, from 1, does not read, or does something its field does not take.
    Step {
        number: usize,
    },
    /// Its condition on this field has no limit, or limits that are not in order.
    Condition {
        field: String,
    },
    /// It has no step.
    NoSteps,
    /// It has more steps or conditions than a template holds.
    TooLong,
}

impl fmt::Display for TemplateError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            TemplateError::NoRecipe { key } => write!(f, "there is no recipe {key}"),
            TemplateError::WrongEntity { entity } => write!(f, "the template is not for a {entity}"),
            TemplateError::Locked(lock) => write!(f, "{lock}"),
            TemplateError::Edit(err) => write!(f, "{err}"),
            TemplateError::NotOne => f.write_str("this is not a template of FMLibreEditor"),
            TemplateError::Unknown { part } => {
                write!(f, "this version does not know {part} in the template, which may come from a later one")
            }
            TemplateError::Step { number } => write!(f, "change {number} of the template cannot be read"),
            TemplateError::Condition { field } => {
                write!(f, "the condition on {field} needs a least or a most value, the least first")
            }
            TemplateError::NoSteps => f.write_str("choose at least one value to change"),
            TemplateError::TooLong => {
                write!(f, "a template holds up to {MOST_STEPS} changes and {MOST_CONDITIONS} conditions")
            }
        }
    }
}

impl std::error::Error for TemplateError {}

impl Coded for TemplateError {
    fn code(&self) -> &'static str {
        match self {
            TemplateError::NoRecipe { .. } => "recipe.unknown",
            TemplateError::WrongEntity { .. } => "recipe.wrongEntity",
            TemplateError::Locked(lock) => lock.code(),
            TemplateError::Edit(err) => err.code(),
            TemplateError::NotOne => "template.notOne",
            TemplateError::Unknown { .. } => "template.unknownPart",
            TemplateError::Step { .. } => "template.step",
            TemplateError::Condition { .. } => "template.condition",
            TemplateError::NoSteps => "mass.noOperations",
            TemplateError::TooLong => "template.tooLong",
        }
    }

    fn params(&self) -> Vec<(&'static str, String)> {
        match self {
            TemplateError::NoRecipe { key } => vec![("recipe", key.clone())],
            TemplateError::WrongEntity { entity } => vec![("entity", entity.to_string())],
            TemplateError::Locked(lock) => lock.params(),
            TemplateError::Edit(err) => err.params(),
            TemplateError::Unknown { part } => vec![("part", part.clone())],
            TemplateError::Step { number } => vec![("number", number.to_string())],
            TemplateError::Condition { field } => vec![("field", field.clone())],
            TemplateError::TooLong => {
                vec![("steps", MOST_STEPS.to_string()), ("conditions", MOST_CONDITIONS.to_string())]
            }
            TemplateError::NotOne | TemplateError::NoSteps => Vec::new(),
        }
    }
}

impl From<EditError> for TemplateError {
    fn from(err: EditError) -> Self {
        TemplateError::Edit(err)
    }
}

impl Template {
    /// Whether it can be used: it has steps, each does something its field takes, and its conditions name fields among
    /// `table`, those of its kind of thing.
    pub fn check(&self, table: &[Field]) -> Result<(), TemplateError> {
        if !matches!(self.entity, Entity::Player | Entity::Staff | Entity::Club) {
            return Err(TemplateError::WrongEntity { entity: self.entity });
        }
        self.check_steps(table)
    }

    /// The same whatever kind of thing it is for: a package has changes for national teams too.
    pub(crate) fn check_steps(&self, table: &[Field]) -> Result<(), TemplateError> {
        if self.steps.is_empty() {
            return Err(TemplateError::NoSteps);
        }
        if self.steps.len() > MOST_STEPS || self.only.len() > MOST_CONDITIONS {
            return Err(TemplateError::TooLong);
        }
        let named = |key: &str| {
            let found = table.iter().find(|field| field.key == key);
            found.ok_or_else(|| EditError::UnknownField { entity: self.entity, key: key.to_owned() })
        };
        for condition in &self.only {
            let wrong = || TemplateError::Condition { field: condition.field.clone() };
            if condition.field == AGE {
                // Clubs and national teams have none.
                if !matches!(self.entity, Entity::Player | Entity::Staff) {
                    return Err(wrong());
                }
            } else {
                named(&condition.field)?;
            }
            match (condition.at_least, condition.at_most) {
                (None, None) => return Err(wrong()),
                (Some(least), Some(most)) if least > most => return Err(wrong()),
                _ => {}
            }
        }
        // Someone of any age, on any day: what a step comes to is only looked at for whether its field takes it.
        let facts = Facts { age: Some(20), goalkeeper: false, today: FmDate::from_number(20270101) };
        for (step, number) in self.steps.iter().zip(1..) {
            let wrong = || TemplateError::Step { number };
            match step {
                Step::List { .. } if self.entity != Entity::Player => return Err(wrong()),
                Step::List { .. } => {}
                Step::Fields { fields, change, .. } => {
                    let fields = match fields {
                        Fields::Field(key) => vec![named(key)?],
                        Fields::Group(name) => {
                            let keys = group_keys(self.entity, name);
                            table.iter().filter(|field| keys.contains(&field.key)).collect()
                        }
                    };
                    if fields.is_empty() || matches!(change, Change::AtLeastByAge(by_age) if by_age.is_empty()) {
                        return Err(wrong());
                    }
                    for field in fields {
                        change.operation(field, &facts)?.fits(field).map_err(|err| change.as_shown(field, err))?;
                    }
                }
            }
        }
        self.check_supporters()
    }

    /// Whether the template leaves a club's supporters whole: their six kinds are shares of a hundred, so it sets all of
    /// them, to a hundred together, or none.
    fn check_supporters(&self) -> Result<(), TemplateError> {
        let shares = || {
            self.steps.iter().filter_map(|step| match step {
                Step::Fields { fields: Fields::Field(key), change, .. } if key.starts_with(MIX) => Some((key, change)),
                _ => None,
            })
        };
        let Some((field, _)) = shares().next() else { return Ok(()) };
        let mut mix = BTreeMap::new();
        for (key, change) in shares() {
            match change {
                Change::Set(share) | Change::Stored(share) => mix.insert(key, *share),
                _ => break,
            };
        }
        if mix.len() == SUPPORTER_MIX.len() && mix.values().sum::<i64>() == 100 {
            return Ok(());
        }
        let reason = "a club's supporters only change all six kinds at once, to 100% together";
        Err(EditError::Unsupported { field: field.clone(), reason }.into())
    }

    /// The text to share it as.
    pub fn to_text(&self) -> String {
        let mut text = serde_json::json!({ MARK: FORMAT });
        if let (Some(whole), Ok(serde_json::Value::Object(own))) = (text.as_object_mut(), serde_json::to_value(self)) {
            whole.extend(own);
        }
        serde_json::to_string_pretty(&text).unwrap_or_default()
    }

    /// The template in `text`, as [`Template::to_text`] writes one. Says which step does not read.
    pub fn from_text(text: &str) -> Result<Self, TemplateError> {
        let mut value = read_json(text).ok_or(TemplateError::NotOne)?;
        let version = value.as_object_mut().and_then(|whole| whole.remove(MARK)).ok_or(TemplateError::NotOne)?;
        if version.as_u64() != Some(u64::from(FORMAT)) {
            return Err(TemplateError::Unknown { part: format!("{MARK}: {version}") });
        }
        Self::from_value(value)
    }

    /// The template `value` is, as a file has one, without the mark a shared one starts with.
    pub(crate) fn from_value(value: serde_json::Value) -> Result<Self, TemplateError> {
        // Reading it would pass over what it does not know without a word: a template meant for a few would be for all.
        const PARTS: [&str; 5] = ["name", "entity", "only", "keepBetter", "steps"];
        let whole = value.as_object().ok_or(TemplateError::NotOne)?;
        if let Some(part) = whole.keys().find(|key| !PARTS.contains(&key.as_str())) {
            return Err(TemplateError::Unknown { part: part.clone() });
        }
        let steps = value.get("steps").and_then(|steps| steps.as_array()).ok_or(TemplateError::NoSteps)?;
        if steps.len() > MOST_STEPS {
            return Err(TemplateError::TooLong);
        }
        for (step, number) in steps.iter().zip(1..) {
            if !says_one_thing(step) || Step::deserialize(step).is_err() {
                return Err(TemplateError::Step { number });
            }
        }
        serde_json::from_value(value).map_err(|_| TemplateError::NotOne)
    }
}

/// The JSON in `text`, as an editor or a chat hands it over: with a mark of the byte order before it, or blanks around.
pub(crate) fn read_json(text: &str) -> Option<serde_json::Value> {
    serde_json::from_str(text.trim_start_matches('\u{feff}').trim()).ok()
}

/// Whether `step`, one of a file, says one thing: what it changes and one change, or one of the steps on the game's
/// lists, and nothing the editor does not know. Reading it would pass over the rest without a word.
fn says_one_thing(step: &serde_json::Value) -> bool {
    const WHAT: [&str; 3] = ["field", "group", "for"];
    const CHANGES: [&str; 10] =
        ["set", "stored", "add", "percent", "atLeast", "atMost", "atLeastByAge", "addYears", "yearsOld", "yearsAhead"];
    let Some(step) = step.as_object() else { return false };
    let named = |names: &[&str]| step.keys().filter(|key| names.contains(&key.as_str())).count();
    if step.contains_key("do") {
        return step.len() == 1;
    }
    named(&CHANGES) == 1 && named(&WHAT) + 1 == step.len() && named(&WHAT[..2]) == 1
}

/// What a step's operation comes to for one value (see [`settle`]).
enum Settled {
    Change { old: i64, new: i64 },
    Kept(i64),
    Skip(EditError),
}

/// What `operation` makes of `value`, read from `field`, for a template: as a mass edit judges it, but a value the game
/// already shows at a limit stays, and with `keep_better` one it would make worse. An attribute is stored on a finer
/// scale than the 1 to 20 the game shows, so one stored as 98 is 20 at least already, and is not written to 100.
fn settle(field: &Field, operation: Operation, value: Option<i64>, keep_better: bool) -> Settled {
    let limit = matches!(operation, Operation::AtLeast { .. } | Operation::AtMost { .. });
    match operation.judge(field, value) {
        Verdict::Change { old, new }
            if (limit && field.scale != Scale::Plain && field.scale.shown(old) == field.scale.shown(new))
                || (keep_better && worse(field, old, new)) =>
        {
            Settled::Kept(old)
        }
        Verdict::Change { old, new } => Settled::Change { old, new },
        Verdict::Same { value } => Settled::Kept(value),
        Verdict::Skip(err) => Settled::Skip(err),
    }
}

/// What `operations` make of `value` one after another (see [`settle`]). One that cannot be done leaves the field alone,
/// unless a later one sets it: what it is set to does not go by what it was.
fn settle_all(field: &Field, operations: &[Operation], value: Option<i64>, keep_better: bool) -> Settled {
    let Some(old) = value else {
        return Settled::Skip(EditError::NoRecord { field: field.key.clone() });
    };
    let (mut now, mut skipped) = (old, None);
    for &operation in operations {
        match settle(field, operation, Some(now), keep_better) {
            Settled::Skip(err) => {
                skipped.get_or_insert(err);
                continue;
            }
            Settled::Change { new, .. } => now = new,
            Settled::Kept(_) => {}
        }
        if matches!(operation, Operation::Set { .. }) {
            skipped = None;
        }
    }
    match skipped {
        Some(err) => Settled::Skip(err),
        None if now == old => Settled::Kept(old),
        None => Settled::Change { old, new: now },
    }
}

/// The current and the potential ability `planned` would leave someone with, whose values are `ability` and
/// `potential` now: the first never above the second (see the module's notes). As they are planned where they are in
/// order, and where they were not before.
fn abilities_in_order(now: (i64, i64), planned: (Option<i64>, Option<i64>)) -> (i64, i64) {
    let (ability, potential) = (planned.0.unwrap_or(now.0), planned.1.unwrap_or(now.1));
    if ability <= potential || now.0 > now.1 {
        return (ability, potential);
    }
    match planned {
        (Some(_), None) => (potential.max(now.0), potential),
        _ => (ability, ability),
    }
}

impl Session {
    /// `template` looked up among this game's fields. Refused while the editor writes nothing to this game: a build it
    /// does not know, or a save loaded since it read the lists; and where whom it is for would tell what the realistic
    /// career mode hides (see [`Session::withheld`]).
    pub fn ready_template<'a>(&self, template: &'a Template) -> Result<Ready<'a>, TemplateError> {
        let asked = template.only.iter().map(|condition| condition.field.as_str());
        if let Some(lock) = self.withheld(template.entity, asked) {
            return Err(TemplateError::Locked(lock));
        }
        let table = self.fields(template.entity);
        let mut ready = Ready::new(template, &table, self.game_date(), |field| self.field_lock(field))?;
        // The game's own lists ask more of the game's checks than a field does.
        ready.lists = self.structure_lock();
        if ready.lists.is_none() && ready.has(ListStep::KeepPlaying) {
            ready.retirements = self.planned().ok().flatten();
        }
        Ok(ready)
    }

    /// Works out a template for `subject` from the values the game holds now. Nothing is written.
    ///
    /// Nothing is planned for someone who does not meet its conditions. A field whose own check did not pass is left
    /// alone and said, like one whose record is missing, and the rest is still planned.
    pub fn plan_template(&self, ready: &Ready<'_>, subject: Subject<'_>) -> Result<TemplatePlan, TemplateError> {
        self.plan_template_over(ready, subject, &|_| None)
    }

    /// The same where changes planned before it leave some of the values as `made` says, by their fields' keys: it goes
    /// on from those, and plans each value as a change of what it then is.
    pub(crate) fn plan_template_over(
        &self,
        ready: &Ready<'_>,
        subject: Subject<'_>,
        made: &dyn Fn(&str) -> Option<i64>,
    ) -> Result<TemplatePlan, TemplateError> {
        let target = subject.target();
        let entity = ready.template.entity;
        if target.entity != entity {
            return Err(TemplateError::WrongEntity { entity: target.entity });
        }
        let facts = ready.facts(&subject, made);
        let mut plan = TemplatePlan {
            entity,
            uid: target.uid,
            name: subject.name().to_owned(),
            unmet: ready.unmet(&facts, None),
            planned: Vec::new(),
            kept: Vec::new(),
            skipped: Vec::new(),
            heal: None,
            retirement: None,
            left: Vec::new(),
        };
        if !plan.unmet.is_empty() {
            return Ok(plan);
        }
        let mut values = self.read_fields(&target, &ready.fields)?;
        for (field, value) in ready.fields.iter().zip(&mut values) {
            *value = made(&field.key).or(*value);
        }
        plan.unmet = ready.unmet(&facts, Some(&values));
        if !plan.unmet.is_empty() {
            return Ok(plan);
        }

        let name = plan.name.clone();
        let skip = |field: &str, err: &EditError| Skipped {
            uid: target.uid,
            name: name.clone(),
            field: field.to_owned(),
            reason: err.to_string(),
            code: err.code(),
            params: err.params().into_iter().collect(),
        };
        plan.skipped = ready.closed.iter().map(|(field, err)| skip(field, err)).collect();
        for (place, operations) in ready.placed_operations(&facts) {
            let field = &ready.fields[place];
            let settled = match operations {
                Ok(operations) => settle_all(field, &operations, values[place], ready.template.keep_better),
                Err(err) => Settled::Skip(err),
            };
            // A goalkeeper's squad status is not for an outfield player, nor the other way round.
            let settled = match settled {
                Settled::Change { new, .. } => match self.check_choice(&target, field, new) {
                    Ok(()) => settled,
                    Err(err) => Settled::Skip(err),
                },
                settled => settled,
            };
            match settled {
                Settled::Change { old, new } => plan.planned.push(Planned {
                    target,
                    uid: target.uid,
                    name: name.clone(),
                    field: field.key.clone(),
                    old,
                    new,
                }),
                Settled::Kept(value) => plan.kept.push(Kept { field: field.key.clone(), value }),
                Settled::Skip(err) => plan.skipped.push(skip(&field.key, &err)),
            }
        }
        ready.order_abilities(&mut plan, &values);

        if let Subject::Player(player) = subject {
            let mut leave = |step: ListStep, err: &MoveError| {
                plan.left.push(LeftOut {
                    step,
                    reason: err.to_string(),
                    code: err.code(),
                    params: err.params().into_iter().collect(),
                });
            };
            let open = |group: ChangeGroup| {
                let lock = ready.lists.or_else(|| self.group_lock(group));
                lock.map_or(Ok(()), |lock| Err(MoveError::Locked(lock)))
            };
            if ready.has(ListStep::Heal) {
                match open(ChangeGroup::Fitness).and_then(|()| self.plan_heal(player)) {
                    Ok(heal) => plan.heal = Some(heal),
                    Err(err) => leave(ListStep::Heal, &err),
                }
            }
            if ready.has(ListStep::KeepPlaying) {
                let planned = open(ChangeGroup::Personal).and_then(|()| match &ready.retirements {
                    Some(lists) => self.plan_keep_playing_in(lists, player),
                    None => self.plan_keep_playing(player),
                });
                match planned {
                    Ok(retirement) => plan.retirement = Some(retirement),
                    Err(err) => leave(ListStep::KeepPlaying, &err),
                }
            }
        }
        Ok(plan)
    }

    /// Works out a template for each of `subjects`. Refused, once for all of them, where one of its fields is changed
    /// one at a time or would not be written.
    pub fn plan_template_for<'s>(
        &self,
        ready: &Ready<'_>,
        subjects: impl Iterator<Item = Subject<'s>>,
    ) -> Result<MassPlan, TemplateError> {
        if let Some((field, err)) = ready.closed.first() {
            return Err(TemplateError::Edit(match err {
                EditError::Locked { lock, .. } => EditError::Locked { field: field.clone(), lock: *lock },
                _ => EditError::UnknownField { entity: ready.template.entity, key: field.clone() },
            }));
        }
        let changed = ready.steps.iter().flat_map(|step| &step.places).map(|&place| &ready.fields[place]);
        if let Some(field) = changed.into_iter().find(|field| !field.mass) {
            let reason = ONE_AT_A_TIME;
            return Err(TemplateError::Edit(EditError::Unsupported { field: field.key.clone(), reason }));
        }
        let mut mass = MassPlan::default();
        for subject in subjects {
            let target = subject.target();
            let plan = match self.plan_template(ready, subject) {
                Ok(plan) => plan,
                // Someone who cannot be read is left alone, with every value he would have got.
                Err(TemplateError::Edit(err)) => {
                    mass.matching += 1;
                    mass.skipped.push(Skipped {
                        uid: target.uid,
                        name: subject.name().to_owned(),
                        field: ready.fields.first().map(|field| field.key.clone()).unwrap_or_default(),
                        reason: err.to_string(),
                        code: err.code(),
                        params: err.params().into_iter().collect(),
                    });
                    continue;
                }
                Err(err) => return Err(err),
            };
            if !plan.unmet.is_empty() {
                continue;
            }
            mass.matching += 1;
            mass.unchanged += usize::from(plan.changes() == 0);
            if let Some(heal) = &plan.heal {
                mass.heals.push((plan.uid, plan.name.clone(), heal.injuries));
            }
            if let Some(retirement) = &plan.retirement {
                mass.keeps_playing.push((plan.uid, plan.name.clone(), retirement.date));
            }
            for left in plan.left {
                let known = mass.left.iter().any(|other| (other.step, other.code) == (left.step, left.code));
                if !left.nothing_to_do() && !known {
                    mass.left.push(left);
                }
            }
            mass.planned.extend(plan.planned);
            mass.skipped.extend(plan.skipped);
        }
        Ok(mass)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::edit::fields;
    use crate::health::Check;

    fn all(entity: Entity) -> Vec<Field> {
        fields(&crate::layout_for(27).expect("FM27 layout"), entity)
    }

    fn named(key: &str) -> Field {
        all(Entity::Player).into_iter().find(|field| field.key == key).expect(key)
    }

    fn facts(age: u16, goalkeeper: bool) -> Facts {
        Facts { age: Some(age), goalkeeper, today: FmDate::from_number(20260718) }
    }

    fn template(steps: Vec<Step>) -> Template {
        Template { name: "Youth plan".into(), entity: Entity::Player, only: Vec::new(), keep_better: false, steps }
    }

    /// The template of the module's own example.
    const EXAMPLE: &str = r#"{
        "fmlibreTemplate": 1,
        "name": "Youth plan",
        "entity": "player",
        "only": [{ "field": "age", "atMost": 21 }],
        "keepBetter": true,
        "steps": [
            { "field": "potential_ability", "add": 15 },
            { "field": "personality.professionalism", "atLeast": 15 },
            { "field": "attribute.injury_proneness", "atMost": 6 },
            { "group": "technical", "for": "outfield", "atLeastByAge": [[16, 11], [21, 14]] },
            { "do": "heal" }
        ]
    }"#;

    #[test]
    fn a_template_reads_back_from_the_text_it_is_shared_as() {
        let read = Template::from_text(EXAMPLE).expect("a template");
        assert_eq!(read.only, vec![Condition { field: "age".into(), at_least: None, at_most: Some(21) }]);
        assert!(read.keep_better);
        assert_eq!(
            read.steps,
            vec![
                Step::field("potential_ability", Change::Add(15)),
                Step::field("personality.professionalism", Change::AtLeast(15)),
                Step::field("attribute.injury_proneness", Change::AtMost(6)),
                Step::group("technical", Who::Outfield, Change::AtLeastByAge(vec![(16, 11), (21, 14)])),
                Step::List { list: ListStep::Heal },
            ]
        );
        assert!(read.check(&all(Entity::Player)).is_ok());
        assert_eq!(Template::from_text(&read.to_text()).expect("its own text"), read);
        // A file saved with a byte order mark reads too.
        assert_eq!(Template::from_text(&format!("\u{feff}{}\n", read.to_text())).expect("with a mark"), read);
    }

    #[test]
    fn what_is_no_template_is_refused_and_told_why() {
        let code = |text: &str| Template::from_text(text).expect_err("no template").code();
        assert_eq!(code("hello"), "template.notOne");
        assert_eq!(code("{}"), "template.notOne");
        // A part or a version it does not know is not passed over.
        assert_eq!(code(&EXAMPLE.replace(r#""only""#, r#""conditions""#)), "template.unknownPart");
        assert_eq!(code(&EXAMPLE.replace(r#""keepBetter""#, r#""keep_better""#)), "template.unknownPart");
        assert_eq!(
            code(&EXAMPLE.replace(r#""fmlibreTemplate": 1"#, r#""fmlibreTemplate": 2"#)),
            "template.unknownPart"
        );
        assert_eq!(code(r#"{ "name": "x", "entity": "player", "steps": [] }"#), "template.notOne");
        assert_eq!(code(r#"{ "fmlibreTemplate": 1, "name": "x", "entity": "player" }"#), "mass.noOperations");
        let odd = r#"{ "fmlibreTemplate": 1, "name": "x", "entity": "player",
            "steps": [{ "field": "height", "set": 190 }, { "field": "height", "double": 2 }] }"#;
        assert!(matches!(Template::from_text(odd), Err(TemplateError::Step { number: 2 })));
        // A step says one thing.
        for step in [
            r#"{ "field": "attribute.pace", "atLeast": 10, "atMost": 15 }"#,
            r#"{ "field": "attribute.pace", "group": "mental", "set": 15 }"#,
            r#"{ "field": "attribute.pace", "set": 15, "unless": "injured" }"#,
            r#"{ "field": "attribute.pace" }"#,
            r#"{ "set": 15 }"#,
            r#"{ "do": "heal", "set": 15 }"#,
            r#"{ "do": "teleport" }"#,
            "15",
        ] {
            let text = format!(r#"{{ "fmlibreTemplate": 1, "name": "x", "entity": "player", "steps": [{step}] }}"#);
            assert!(matches!(Template::from_text(&text), Err(TemplateError::Step { number: 1 })), "{step}");
        }

        let table = all(Entity::Player);
        let refused = |steps: Vec<Step>| template(steps).check(&table).expect_err("refused").code();
        assert_eq!(refused(Vec::new()), "mass.noOperations");
        assert_eq!(refused(vec![Step::field("attribute.telepathy", Change::Set(20))]), "edit.unknownField");
        assert_eq!(refused(vec![Step::field("attribute.pace", Change::Set(21))]), "edit.outOfRange");
        let above = template(vec![Step::field("attribute.pace", Change::AtLeast(25))]).check(&table);
        let above = above.expect_err("above the range").params();
        assert_eq!(above[1..], [("value", "25".to_owned()), ("min", "1".to_owned()), ("max", "20".to_owned())]);
        // The 31st of February is no day.
        assert_eq!(refused(vec![Step::field("contract.expires", Change::Set(20270231))]), "edit.notADate");
        assert_eq!(refused(vec![Step::group("magic", Who::Anyone, Change::Set(20))]), "template.step");
        assert_eq!(refused(vec![Step::field("contract.expires", Change::Add(1))]), "edit.unsupported");
        assert_eq!(refused(vec![Step::field("attribute.pace", Change::Set(20)); MOST_STEPS + 1]), "template.tooLong");
        let with = |field: &str, at_least, at_most| Template {
            only: vec![Condition { field: field.into(), at_least, at_most }],
            ..template(vec![Step::field("attribute.pace", Change::Set(20))])
        };
        assert!(with("age", Some(18), Some(21)).check(&table).is_ok());
        assert!(with("position.st", Some(15), None).check(&table).is_ok());
        assert_eq!(with("age", None, None).check(&table).expect_err("no limit").code(), "template.condition");
        assert_eq!(
            with("age", Some(22), Some(21)).check(&table).expect_err("out of order").code(),
            "template.condition"
        );
        assert_eq!(
            with("shoe_size", Some(40), None).check(&table).expect_err("no such value").code(),
            "edit.unknownField"
        );
        // Healing is a player's, and a club has no age.
        let club = Template { entity: Entity::Club, ..template(vec![Step::List { list: ListStep::Heal }]) };
        assert!(matches!(club.check(&all(Entity::Club)), Err(TemplateError::Step { number: 1 })));
        // The kinds of a club's supporters: all six, to a hundred together.
        let supporters = |shares: &[(&str, i64)]| {
            let steps = shares.iter().map(|&(key, share)| Step::field(&format!("{MIX}{key}"), Change::Set(share)));
            Template { entity: Entity::Club, ..template(steps.collect()) }.check(&all(Entity::Club))
        };
        let mix = [("hardcore", 10), ("core", 30), ("family", 25), ("fair_weather", 15), ("corporate", 15)];
        let whole = |casual: i64| [&mix[..], &[("casual", casual)]].concat();
        assert!(supporters(&whole(5)).is_ok());
        assert_eq!(supporters(&whole(6)).expect_err("a hundred and one").code(), "edit.unsupported");
        assert_eq!(supporters(&mix).expect_err("five of six").code(), "edit.unsupported");
        let club = Template { entity: Entity::Club, ..with("age", Some(1), None) };
        assert_eq!(club.check(&all(Entity::Club)).expect_err("no age").code(), "template.condition");
    }

    #[test]
    fn the_values_kept_before_templates_had_steps_are_steps_now() {
        let file = r#"{ "name": "Mine", "entity": "player", "values": [{ "field": "attribute.pace", "value": 77 }] }"#;
        let read: Template = serde_json::from_str(file).expect("an earlier template");
        assert_eq!(
            read,
            Template { name: "Mine".into(), ..template(vec![Step::field("attribute.pace", Change::Stored(77))]) }
        );
        let written = serde_json::to_string(&read).expect("written");
        assert_eq!(written, r#"{"name":"Mine","entity":"player","steps":[{"field":"attribute.pace","stored":77}]}"#);
        assert_eq!(serde_json::from_str::<Template>(&written).expect("read"), read);
    }

    #[test]
    fn the_steps_for_a_field_work_one_after_another() {
        let table = all(Entity::Player);
        let mental = template(vec![
            Step::group("mental", Who::Anyone, Change::AtLeast(12)),
            Step::field("attribute.determination", Change::Set(16)),
            Step::group("goalkeeping", Who::Goalkeepers, Change::AtLeast(14)),
            Step::field(POTENTIAL, Change::Add(15)),
            Step::field(POTENTIAL, Change::AtMost(190)),
        ]);
        let ready = Ready::new(&mental, &table, None, |_| None).expect("ready");
        let of = |facts: &Facts, key: &str| {
            let found = ready.operations(facts).into_iter().find(|(field, _)| field.key == key);
            found.map(|(_, operations)| operations.expect("operations"))
        };
        let outfield = facts(20, false);
        assert_eq!(of(&outfield, "attribute.vision"), Some(vec![Operation::AtLeast { value: 60 }]));
        let both = vec![Operation::AtLeast { value: 60 }, Operation::Set { value: 80 }];
        assert_eq!(of(&outfield, "attribute.determination"), Some(both.clone()));
        assert_eq!(of(&outfield, "attribute.handling"), None);
        assert_eq!(of(&facts(20, true), "attribute.handling"), Some(vec![Operation::AtLeast { value: 70 }]));
        // Each on what the one before it made: a finishing set to 18 is 12 at least, and 15 more is not above 190.
        let settled = |key: &str, operations: &[Operation], value: i64| match settle_all(
            &named(key),
            operations,
            Some(value),
            false,
        ) {
            Settled::Change { new, .. } => new,
            Settled::Kept(value) => value,
            Settled::Skip(err) => panic!("{key}: {err}"),
        };
        assert_eq!(settled("attribute.determination", &both, 30), 80);
        let after = [Operation::Set { value: 90 }, Operation::AtLeast { value: 60 }];
        assert_eq!(settled("attribute.finishing", &after, 45), 90);
        let potential = of(&outfield, POTENTIAL).expect("both steps");
        assert_eq!(settled(POTENTIAL, &potential, 180), 190);
        assert_eq!(settled(POTENTIAL, &potential, 120), 135);
        // No asking price is not one to add to, but one can be set after that; and nothing is done with half of it.
        let price = named("asking_price");
        let (add, set) = (Operation::Add { amount: 1_000_000 }, Operation::Set { value: 5_000_000 });
        let of_none = |operations: &[Operation]| settle_all(&price, operations, Some(-1), false);
        assert!(matches!(of_none(&[add, set]), Settled::Change { old: -1, new: 5_000_000 }));
        assert!(matches!(of_none(&[add, set, add]), Settled::Change { old: -1, new: 6_000_000 }));
        assert!(matches!(of_none(&[add, Operation::AtLeast { value: 2 }]), Settled::Skip(EditError::Unset { .. })));
        let named: Vec<&str> = ready.operations(&outfield).iter().map(|(field, _)| field.key.as_str()).collect();
        assert_eq!(named.len(), named.iter().collect::<std::collections::BTreeSet<_>>().len());
    }

    #[test]
    fn a_template_is_only_for_those_who_meet_its_conditions() {
        let table = all(Entity::Player);
        let strikers = Template {
            only: vec![
                Condition { field: "age".into(), at_least: Some(18), at_most: Some(21) },
                Condition { field: "attribute.pace".into(), at_least: Some(15), at_most: None },
            ],
            ..template(vec![Step::field("potential_ability", Change::Add(15))])
        };
        let ready = Ready::new(&strikers, &table, None, |_| None).expect("ready");
        // His potential, then his pace: 77 is shown as 15, 72 as 14.
        let values = |pace: Option<i64>| [Some(150), pace];
        assert!(ready.unmet(&facts(19, false), Some(&values(Some(77)))).is_empty());
        assert_eq!(
            ready.unmet(&facts(22, false), None),
            vec![Unmet { condition: strikers.only[0].clone(), value: Some(22) }]
        );
        assert!(ready.unmet(&facts(19, false), None).is_empty());
        let slow = ready.unmet(&facts(19, false), Some(&values(Some(72))));
        assert_eq!(slow, vec![Unmet { condition: strikers.only[1].clone(), value: Some(14) }]);
        // Nobody meets a condition on what he does not have, or what is not known.
        assert_eq!(ready.unmet(&facts(19, false), Some(&values(None)))[0].value, None);
        assert_eq!(ready.unmet(&Facts::default(), None).len(), 1);
        // Nor on what nobody has set: an asking price of -1 is none, and a contract's end of 0 is no day.
        let cheap = Template {
            only: vec![
                Condition { field: "asking_price".into(), at_least: None, at_most: Some(1_000_000) },
                Condition { field: "contract.expires".into(), at_least: None, at_most: Some(20270630) },
            ],
            ..template(vec![Step::field("contract.wage", Change::Percent(110))])
        };
        let ready = Ready::new(&cheap, &table, None, |_| None).expect("ready");
        let values = |price: i64, end: i64| [Some(5_000), Some(price), Some(end)];
        assert!(ready.unmet(&facts(19, false), Some(&values(900_000, 20270630))).is_empty());
        assert_eq!(ready.unmet(&facts(19, false), Some(&values(-1, 20270630)))[0].value, None);
        assert_eq!(ready.unmet(&facts(19, false), Some(&values(0, 0)))[0].condition.field, "contract.expires");
    }

    #[test]
    fn a_better_value_stays_where_the_template_says_so() {
        let settled = |key: &str, operation: Operation, value: i64, keep: bool| match settle(
            &named(key),
            operation,
            Some(value),
            keep,
        ) {
            Settled::Change { new, .. } => Some(new),
            Settled::Kept(_) => None,
            Settled::Skip(err) => panic!("{key}: {err}"),
        };
        assert_eq!(settled("attribute.pace", Operation::Set { value: 60 }, 80, false), Some(60));
        assert_eq!(settled("attribute.pace", Operation::Set { value: 60 }, 80, true), None);
        assert_eq!(settled("attribute.pace", Operation::Set { value: 60 }, 40, true), Some(60));
        assert_eq!(settled("attribute.pace", Operation::Add { amount: -10 }, 80, true), None);
        // Lower is better there.
        assert_eq!(settled("attribute.injury_proneness", Operation::Set { value: 30 }, 10, true), None);
        assert_eq!(settled("attribute.injury_proneness", Operation::Set { value: 30 }, 70, true), Some(30));
        // A club's reputation and a player's happiness, whose keys stand alone.
        let clubs = all(Entity::Club);
        let reputation = clubs.iter().find(|field| field.key == "reputation").expect("reputation");
        assert!(matches!(settle(reputation, Operation::Set { value: 6_000 }, Some(9_000), true), Settled::Kept(9_000)));
        assert_eq!(settled("contract.happiness", Operation::Set { value: 50 }, 90, true), None);
        // Neither way is better: a wage, and a trait taken away.
        assert_eq!(settled("contract.wage", Operation::Set { value: 1_000 }, 5_000, true), Some(1_000));
        assert_eq!(settled("trait.3", Operation::Set { value: 0 }, 1, true), Some(0));
    }

    #[test]
    fn a_current_ability_never_passes_the_potential() {
        // Raised alone, it stops at the potential; the potential lowered alone stops at it.
        assert_eq!(abilities_in_order((130, 135), (Some(150), None)), (135, 135));
        assert_eq!(abilities_in_order((140, 160), (None, Some(120))), (140, 140));
        // Both given out of order: the potential goes up to the ability.
        assert_eq!(abilities_in_order((100, 120), (Some(150), Some(140))), (150, 150));
        // In order, they stay as planned; what was out of order before is left to the user.
        assert_eq!(abilities_in_order((100, 120), (Some(110), Some(140))), (110, 140));
        assert_eq!(abilities_in_order((150, 140), (Some(155), None)), (155, 140));
    }

    #[test]
    fn a_value_by_age_takes_the_last_one_past_the_list() {
        let ability = named("current_ability");
        let by_age = Change::AtLeastByAge(vec![(15, 110), (17, 130)]);
        let at = |age| by_age.operation(&ability, &facts(age, false)).expect("an operation");
        assert_eq!(at(14), Operation::AtLeast { value: 110 });
        assert_eq!(at(15), Operation::AtLeast { value: 110 });
        assert_eq!(at(16), Operation::AtLeast { value: 130 });
        assert_eq!(at(30), Operation::AtLeast { value: 130 });
        // Without an age there is nothing to go by.
        let unknown = Facts { age: None, ..facts(0, false) };
        assert!(matches!(by_age.operation(&ability, &unknown), Err(EditError::Unsupported { .. })));
    }

    #[test]
    fn a_value_the_game_shows_as_asked_already_stays() {
        let (fitness, proneness) = (named("attribute.natural_fitness"), named("attribute.injury_proneness"));
        let best = Operation::AtLeast { value: fitness.scale.stored(20) };
        // 98 shows as 20 already; 97 shows as 19. Set to 20, or raised by a few percent, it is written all the same.
        let set = Operation::Set { value: 100 };
        assert!(matches!(settle(&fitness, set, Some(98), false), Settled::Change { old: 98, new: 100 }));
        let more = Operation::Scale { percent: 105 };
        assert!(matches!(settle(&fitness, more, Some(40), false), Settled::Change { old: 40, new: 42 }));
        assert!(matches!(settle(&fitness, best, Some(98), false), Settled::Kept(98)));
        assert!(matches!(settle(&fitness, best, Some(97), false), Settled::Change { old: 97, new: 100 }));
        assert!(matches!(settle(&fitness, best, Some(100), false), Settled::Kept(100)));
        let least = Operation::AtMost { value: proneness.scale.stored(1) };
        assert!(matches!(settle(&proneness, least, Some(7), false), Settled::Kept(7)));
        assert!(matches!(settle(&proneness, least, Some(8), false), Settled::Change { old: 8, new: 5 }));
        assert!(matches!(settle(&proneness, least, Some(3), false), Settled::Kept(3)));
        // Money is shown as stored: a pound more is a change.
        let clubs = all(Entity::Club);
        let balance = clubs.iter().find(|field| field.key == "finance.balance").expect("balance");
        let rich = Operation::AtLeast { value: 500_000_000 };
        assert!(matches!(settle(balance, rich, Some(499_999_999), false), Settled::Change { new: 500_000_000, .. }));
        assert!(matches!(settle(balance, rich, Some(-20_000_000), false), Settled::Change { new: 500_000_000, .. }));
        assert!(matches!(settle(balance, rich, Some(900_000_000), false), Settled::Kept(900_000_000)));
        assert!(matches!(settle(balance, rich, None, false), Settled::Skip(EditError::NoRecord { .. })));
    }

    #[test]
    fn a_field_the_layout_lacks_or_a_check_closed_is_left_alone_and_said() {
        let table = all(Entity::Club);
        let odd = Template {
            entity: Entity::Club,
            ..template(vec![
                Step::field("finance.balance", Change::AtLeast(1)),
                Step::field("finance.nothing", Change::AtLeast(1)),
                Step::field("facilities.training", Change::AtLeast(20)),
            ])
        };
        let ready = Ready::new(&odd, &table, None, |field| {
            field.key.starts_with("facilities.").then_some(Lock::Failed(Check::Clubs))
        });
        let ready = ready.expect("ready");
        assert_eq!(ready.operations(&Facts::default()).len(), 1);
        let left: Vec<(&str, &str)> = ready.closed.iter().map(|(key, err)| (key.as_str(), err.code())).collect();
        assert_eq!(left[0], ("finance.nothing", "edit.unknownField"));
        assert_eq!(left[1].0, "facilities.training");
        // What closes the whole game to the editor refuses the template.
        let closed = Ready::new(&odd, &table, None, |_| Some(Lock::SaveChanged)).expect_err("closed");
        assert_eq!(closed.code(), "guard.saveChanged");
    }
}
