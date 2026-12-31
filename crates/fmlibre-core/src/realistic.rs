//! The realistic career mode: what the editor keeps from the user of a career, and what it leaves alone there, so that
//! the game keeps its surprises. The rules are the user's own, for one career; the app keeps them with it.
//!
//! - What is shown: the rows of the lists are covered as soon as they are read, and profiles and exports with them, so
//!   that a search, an order or a report knows no more than the window shows. A hidden ability is 0 there, a hidden
//!   attribute too, and one shown as a range is the lowest of it (see [`RealisticRules::banded`]).
//! - What is changed: a value of a group the user closed, or a hidden one, is not written (see
//!   [`Session::field_lock`]). Undo is always there: it puts back what the game had.
//! - What was changed all the same is told by the career's changes, by the group each is of (see [`ChangeGroup::of`]).

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use serde::{Deserialize, Serialize, Serializer};

use crate::details::PlayerDetails;
use crate::edit::{Entity, Field};
use crate::filter::player_attribute;
use crate::health::Lock;
use crate::players::PlayerSummary;
use crate::session::Session;
use crate::staff::{StaffDetails, StaffSummary};
use crate::timeline::{CURRENT_ABILITY, DEVELOPMENT_GIVEN, POTENTIAL_ABILITY, Progress, VALUE};

/// How wide the range an ability is shown as is: 140 to 159.
pub const ABILITY_BAND: i64 = 20;
/// The most an ability is.
const MOST_ABILITY: i64 = 200;

/// The hidden attributes, by their keys in [`crate::ATTRIBUTE_GROUPS`].
const HIDDEN: [&str; 5] = ["consistency", "dirtiness", "important_matches", "injury_proneness", "versatility"];

/// What the user may change of a career, by kind: a group is closed whole.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ChangeGroup {
    /// Abilities, attributes, personality, positions, traits and development, and how staff work.
    Abilities,
    /// Fitness, morale, injuries, bans, cohesion, tactics, captains and promises.
    Fitness,
    /// Contracts, transfers, loans, registrations, permits and jobs.
    Contracts,
    /// Clubs and nations: money, facilities, stadiums, prize money and records.
    Clubs,
    /// The rules of competitions, substitutions and transfer windows.
    Competitions,
    /// Names, birth, nations, languages, relations, reputation and retirement.
    Personal,
}

impl ChangeGroup {
    pub const ALL: [ChangeGroup; 6] = [
        ChangeGroup::Abilities,
        ChangeGroup::Fitness,
        ChangeGroup::Contracts,
        ChangeGroup::Clubs,
        ChangeGroup::Competitions,
        ChangeGroup::Personal,
    ];

    /// The group's name where the window is told of it.
    pub fn key(self) -> &'static str {
        match self {
            ChangeGroup::Abilities => "abilities",
            ChangeGroup::Fitness => "fitness",
            ChangeGroup::Contracts => "contracts",
            ChangeGroup::Clubs => "clubs",
            ChangeGroup::Competitions => "competitions",
            ChangeGroup::Personal => "personal",
        }
    }

    /// The group a change of `field` is of: one of the fields the editor writes, or of the names a change of something
    /// larger is kept under (a move as `club`, a rule as `rule.…`).
    pub fn of(entity: Entity, field: &str) -> Self {
        Self::known(entity, field).unwrap_or(ChangeGroup::Personal)
    }

    fn known(entity: Entity, field: &str) -> Option<Self> {
        let (part, rest) = field.split_once('.').unwrap_or((field, ""));
        Some(match (part, rest) {
            ("current_ability" | "potential_ability" | "attribute" | "personality" | "position" | "trait", _)
            | ("tendency" | "style" | "formation" | "set_piece" | "manager", _)
            | ("coaching_focus" | "coaching_licence" | "preferred_job" | "knowledge", _) => ChangeGroup::Abilities,
            (
                "condition" | "match_sharpness" | "jadedness" | "morale" | "injuries" | "recurring_injuries" | "bans",
                _,
            )
            | ("cohesion" | "tactics" | "captain" | "vice_captain" | "promise", _)
            | ("contract", "happiness" | "playing_time_happiness" | "unhappiness") => ChangeGroup::Fitness,
            ("contract" | "loan" | "asking_price" | "clause" | "club" | "registration" | "permit", _)
            | ("unsackable" | "job_interest", _) => ChangeGroup::Contracts,
            ("rule" | "substitutes" | "window", _) => ChangeGroup::Competitions,
            ("facilities" | "finance" | "season_tickets" | "social_media" | "supporters" | "supporter_mix", _)
            | ("stadium" | "record" | "prize", _) => ChangeGroup::Clubs,
            _ if matches!(entity, Entity::Club | Entity::NationalTeam) => ChangeGroup::Clubs,
            ("height" | "date_of_birth" | "nation" | "city_of_birth" | "reputation" | "international", _)
            | ("tie" | "bond" | "language" | "name" | "retirement", _) => ChangeGroup::Personal,
            _ => return None,
        })
    }
}

impl fmt::Display for ChangeGroup {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            ChangeGroup::Abilities => "abilities and attributes",
            ChangeGroup::Fitness => "fitness, morale and tactics",
            ChangeGroup::Contracts => "contracts and transfers",
            ChangeGroup::Clubs => "clubs and money",
            ChangeGroup::Competitions => "competitions",
            ChangeGroup::Personal => "personal details",
        })
    }
}

/// An ability as the user sees it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SeenAbility {
    Exact(i64),
    /// The lowest and the highest it can be.
    Range(i64, i64),
}

impl fmt::Display for SeenAbility {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            SeenAbility::Exact(ability) => write!(f, "{ability}"),
            SeenAbility::Range(lowest, highest) => write!(f, "{lowest}-{highest}"),
        }
    }
}

impl Serialize for SeenAbility {
    /// A number, or the range as a text.
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match self {
            SeenAbility::Exact(ability) => serializer.serialize_i64(*ability),
            SeenAbility::Range(..) => serializer.collect_str(self),
        }
    }
}

/// The rules of the realistic career mode. None of them holds while it is off; what the user chose stays for the next
/// time.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct RealisticRules {
    pub on: bool,
    /// Nobody's potential ability is shown.
    pub hide_potential: bool,
    /// Nor are the hidden attributes and the personality.
    pub hide_hidden: bool,
    /// Abilities are shown as ranges.
    pub ranges: bool,
    /// Abilities, attributes and traits are shown only of the user's own players and of those the scouts know well (see
    /// [`crate::ScoutsView::is_well_known`]).
    pub scouted_only: bool,
    /// What the user does not change.
    pub closed: BTreeSet<ChangeGroup>,
}

impl Default for RealisticRules {
    /// What the mode is switched on with the first time: everything hidden, and abilities left alone.
    fn default() -> Self {
        Self {
            on: false,
            hide_potential: true,
            hide_hidden: true,
            ranges: true,
            scouted_only: true,
            closed: BTreeSet::from([ChangeGroup::Abilities]),
        }
    }
}

impl RealisticRules {
    /// Whether the changes of `group` are closed. Abilities are while only those of players the scouts know are shown:
    /// a change of someone else's would be one of what the user does not see.
    pub fn closes(&self, group: ChangeGroup) -> bool {
        self.on && (self.closed.contains(&group) || (group == ChangeGroup::Abilities && self.scouted_only))
    }

    /// Whether potential abilities are kept from the user.
    pub fn hides_potential(&self) -> bool {
        self.on && self.hide_potential
    }

    /// Whether the hidden attributes and the personality are.
    pub fn hides_hidden(&self) -> bool {
        self.on && self.hide_hidden
    }

    /// Whether abilities are shown as ranges.
    pub fn shows_ranges(&self) -> bool {
        self.on && self.ranges
    }

    /// Whether only players the scouts know well are shown whole.
    pub fn asks_scouts(&self) -> bool {
        self.on && self.scouted_only
    }

    /// Whether anything is shown otherwise than the game has it.
    pub fn covers(&self) -> bool {
        self.on && (self.hide_potential || self.hide_hidden || self.ranges || self.scouted_only)
    }

    /// Whether the value of `key` is hidden of everyone, so that it can neither be changed nor be what people are
    /// chosen by: a potential, a hidden attribute, a rating of the personality, or an ability shown as a range.
    pub fn hides(&self, key: &str) -> bool {
        match key.split_once('.') {
            None => match key {
                "potential_ability" => self.hides_potential() || self.shows_ranges(),
                "current_ability" => self.shows_ranges(),
                _ => false,
            },
            Some(("attribute", attribute)) => self.hides_hidden() && HIDDEN.contains(&attribute),
            Some(("personality", _)) => self.hides_hidden(),
            Some(_) => false,
        }
    }

    /// The lowest ability of the range `ability` is shown as: 140 for 140 to 159, and the last range takes 200 in. One
    /// that is none stays none, and the lowest of a range is itself.
    pub fn banded(ability: i64) -> i64 {
        if ability <= 0 {
            return 0;
        }
        (ability.min(MOST_ABILITY - 1) / ABILITY_BAND * ABILITY_BAND).max(1)
    }

    /// `ability`, of a row these rules cover, as the user sees it: none where it is hidden.
    pub fn seen(&self, ability: i64) -> Option<SeenAbility> {
        if !self.covers() || (ability > 0 && !self.ranges) {
            return Some(SeenAbility::Exact(ability));
        }
        let lowest = Self::banded(ability);
        let highest = (lowest / ABILITY_BAND + 1) * ABILITY_BAND;
        let highest = if highest < MOST_ABILITY { highest - 1 } else { MOST_ABILITY };
        (lowest > 0).then_some(SeenAbility::Range(lowest, highest))
    }

    /// The least to ask of an ability of rows these rules cover where `least` and `most` are asked of it: the lowest of
    /// the range `least` is in, and, where the rows may keep it from the user (`kept_back`), something at all: one that
    /// is hidden keeps to neither.
    pub(crate) fn least_asked(&self, kept_back: bool, least: Option<i64>, most: Option<i64>) -> Option<i64> {
        let asked = least.or(most.filter(|_| kept_back).map(|_| 1))?;
        let asked = if kept_back { asked.max(1) } else { asked };
        Some(if self.shows_ranges() { Self::banded(asked) } else { asked })
    }

    /// Whether choosing people by the value of `key` as the game has it would tell what is kept from the user: one
    /// hidden of everyone, or, while only players the scouts know are shown, an ability, an attribute or a trait of
    /// players.
    pub fn withholds(&self, entity: Entity, key: &str) -> bool {
        let scouted = entity == Entity::Player && self.asks_scouts();
        let part = key.split('.').next().unwrap_or(key);
        self.hides(key)
            || (scouted
                && matches!(part, "current_ability" | "potential_ability" | "attribute" | "personality" | "trait"))
    }

    /// A potential as a covered row has it.
    pub(crate) fn seen_potential(&self, potential: i64) -> i64 {
        if self.hides_potential() {
            0
        } else if self.shows_ranges() {
            Self::banded(potential)
        } else {
            potential
        }
    }

    /// What is shown of a current and a potential ability.
    fn abilities(&self, current: u16, potential: i16) -> (u16, i16) {
        let current = if self.shows_ranges() { Self::banded(current.into()) as u16 } else { current };
        (current, self.seen_potential(potential.into()) as i16)
    }

    /// Covers `player` as the rules say; `known` is whether he is one of the user's own, or one the scouts know well.
    pub fn cover_player(&self, player: &mut PlayerSummary, known: bool) {
        if !self.covers() {
            return;
        }
        if self.scouted_only && !known {
            (player.current_ability, player.potential_ability) = (0, 0);
            player.attributes.fill(0);
            player.traits = 0;
            return;
        }
        (player.current_ability, player.potential_ability) =
            self.abilities(player.current_ability, player.potential_ability);
        if self.hide_hidden {
            for place in HIDDEN.iter().filter_map(|key| player_attribute(key)) {
                if let Some(value) = player.attributes.get_mut(place) {
                    *value = 0;
                }
            }
        }
    }

    /// Covers `member`, whose abilities the scouts say nothing of.
    pub fn cover_staff(&self, member: &mut StaffSummary) {
        if self.covers() {
            (member.current_ability, member.potential_ability) =
                self.abilities(member.current_ability, member.potential_ability);
        }
    }

    /// Covers a player's profile, read for a row already covered: one kept back whole has no ability there.
    pub fn cover_player_details(&self, details: &mut PlayerDetails) {
        if !self.covers() {
            return;
        }
        let known = !self.scouted_only || details.summary.current_ability > 0;
        self.cover_player(&mut details.summary, known);
        if !known {
            details.attributes.clear();
            details.traits.clear();
        }
        if self.hide_hidden || !known {
            details.personality.clear();
            details.attributes.retain(|key, _| !HIDDEN.contains(&key.as_str()));
        }
    }

    /// Covers the profile of a member of staff.
    pub fn cover_staff_details(&self, details: &mut StaffDetails) {
        self.cover_staff(&mut details.summary);
        if self.hides_hidden() {
            details.personality.clear();
        }
    }

    /// Covers how a player developed: what is not shown of him now is not shown of his past either. `known` as in
    /// [`RealisticRules::cover_player`].
    pub fn cover_progress(&self, progress: &mut Progress, known: bool) {
        if !self.covers() {
            return;
        }
        let ability = |field: &str| matches!(field, CURRENT_ABILITY | POTENTIAL_ABILITY | DEVELOPMENT_GIVEN);
        progress.series.retain(|field, _| match field.as_str() {
            VALUE => true,
            _ if self.scouted_only && !known => false,
            POTENTIAL_ABILITY if self.hide_potential => false,
            field if ability(field) => !self.ranges,
            field => !(self.hide_hidden && HIDDEN.contains(&field)),
        });
    }

    /// Whether the editor may tell what becomes of players: it works that out from their abilities, their potentials
    /// and their personalities.
    pub fn foretells(&self) -> bool {
        !(self.on && (self.hide_potential || self.hide_hidden || self.ranges))
    }

    /// Whether the rules now are looser than `before`: the mode gone off, something shown that was not, or a group open
    /// that was closed.
    pub fn looser_than(&self, before: &Self) -> bool {
        let shows = |was: bool, is: bool| was && !is;
        before.on
            && (shows(before.hides_potential(), self.hides_potential())
                || shows(before.hides_hidden(), self.hides_hidden())
                || shows(before.shows_ranges(), self.shows_ranges())
                || shows(before.asks_scouts(), self.asks_scouts())
                || ChangeGroup::ALL.into_iter().any(|group| shows(before.closes(group), self.closes(group))))
    }
}

/// How many changes of one group the user has in force, and whom they are of.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GroupCount {
    /// The changes the game still holds, as far as the editor knows: those not undone.
    pub changes: usize,
    pub undone: usize,
    /// How many people, clubs and competitions the changes are of.
    pub subjects: usize,
    /// When the last of them was made, in milliseconds since 1970.
    pub last: Option<u64>,
}

/// A change as the report of a career counts it: what it is of, its field, when it was made in milliseconds since 1970,
/// and whether it was undone.
#[derive(Debug, Clone, Copy)]
pub struct Counted<'a> {
    pub entity: Entity,
    pub uid: u32,
    pub field: &'a str,
    pub at: u64,
    pub undone: bool,
}

/// Counts `changes` by group.
pub fn count_changes<'a>(changes: impl IntoIterator<Item = Counted<'a>>) -> BTreeMap<ChangeGroup, GroupCount> {
    let mut counts: BTreeMap<ChangeGroup, GroupCount> = BTreeMap::new();
    let mut seen = BTreeSet::new();
    for change in changes {
        let group = ChangeGroup::of(change.entity, change.field);
        let count = counts.entry(group).or_default();
        if change.undone {
            count.undone += 1;
            continue;
        }
        count.changes += 1;
        count.subjects += usize::from(seen.insert((group, change.entity.to_string(), change.uid)));
        count.last = count.last.max(Some(change.at));
    }
    counts
}

impl Session {
    /// The rules of the realistic career mode the editor goes by now.
    pub fn realistic(&self) -> RealisticRules {
        self.realistic.read().unwrap_or_else(|poisoned| poisoned.into_inner()).clone()
    }

    /// Goes by `rules` from now on. Rows already read are not covered again: the caller reads them anew.
    pub fn set_realistic(&self, rules: RealisticRules) {
        *self.realistic.write().unwrap_or_else(|poisoned| poisoned.into_inner()) = rules;
    }

    /// Why changes of `group` may not be made now, where the user has closed it: asked where something larger than one
    /// value is changed.
    pub fn group_lock(&self, group: ChangeGroup) -> Option<Lock> {
        let rules = self.realistic.read().unwrap_or_else(|poisoned| poisoned.into_inner());
        rules.closes(group).then_some(Lock::Closed(group))
    }

    /// Why the user may not change `field`, where it is the rules of the realistic career mode that say so.
    pub(crate) fn rules_lock(&self, field: &Field) -> Option<Lock> {
        let rules = self.realistic.read().unwrap_or_else(|poisoned| poisoned.into_inner());
        let group = ChangeGroup::of(field.entity, &field.key);
        if rules.closes(group) {
            return Some(Lock::Closed(group));
        }
        rules.hides(&field.key).then_some(Lock::Hidden)
    }

    /// Whether the value of `field` is kept from the user of anyone (see [`RealisticRules::hides`]).
    pub fn hides(&self, field: &Field) -> bool {
        self.realistic.read().unwrap_or_else(|poisoned| poisoned.into_inner()).hides(&field.key)
    }

    /// Refuses to choose people of the kind `entity` by the values of `keys` where that would tell what is kept from
    /// the user (see [`RealisticRules::withholds`]).
    pub(crate) fn withheld<'a>(&self, entity: Entity, keys: impl IntoIterator<Item = &'a str>) -> Option<Lock> {
        let rules = self.realistic.read().unwrap_or_else(|poisoned| poisoned.into_inner());
        keys.into_iter().any(|key| rules.withholds(entity, key)).then_some(Lock::Hidden)
    }

    /// The current ability of `player` as the game holds it, for what the editor works out from it: his row may show a
    /// range, or nothing.
    pub fn true_ability(&self, player: &PlayerSummary) -> u16 {
        self.ability_at(player.address + self.layout.player.current_ability, player.current_ability)
    }

    /// The same of a member of staff.
    pub(crate) fn true_staff_ability(&self, member: &StaffSummary) -> u16 {
        self.ability_at(member.address + self.layout.staff.current_ability, member.current_ability)
    }

    /// The ability at `address`, where the rows are covered; `shown`, the row's, where they are not.
    pub(crate) fn ability_at(&self, address: u64, shown: u16) -> u16 {
        if !self.realistic().covers() {
            return shown;
        }
        self.process.read_bytes(address, 2).map_or(shown, |bytes| u16::from_le_bytes([bytes[0], bytes[1]]))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::details::ATTRIBUTE_GROUPS;
    use crate::export::tests::{arteta, saka};

    fn player(current: u16, potential: i16) -> PlayerSummary {
        PlayerSummary {
            current_ability: current,
            potential_ability: potential,
            attributes: vec![12; ATTRIBUTE_GROUPS.iter().map(|(_, keys)| keys.len()).sum()],
            traits: 0b101,
            ..PlayerSummary::test(1, "A Player")
        }
    }

    fn rules() -> RealisticRules {
        RealisticRules { on: true, ..RealisticRules::default() }
    }

    #[test]
    fn an_ability_is_shown_as_the_range_it_is_in() {
        let ranges =
            [(-7, 0), (0, 0), (1, 1), (19, 1), (20, 20), (139, 120), (140, 140), (159, 140), (199, 180), (200, 180)];
        for (ability, lowest) in ranges {
            assert_eq!(RealisticRules::banded(ability), lowest, "{ability}");
            assert_eq!(RealisticRules::banded(lowest), lowest, "{lowest} again");
        }
    }

    #[test]
    fn an_ability_is_written_as_it_is_seen() {
        let seen = |rules: &RealisticRules, ability| rules.seen(ability).map(|seen| seen.to_string());
        let off = RealisticRules::default();
        assert_eq!(seen(&off, 147).as_deref(), Some("147"));
        assert_eq!(seen(&off, 0).as_deref(), Some("0"));
        assert_eq!(seen(&rules(), 0), None);
        for (ability, range) in [(1, "1-19"), (20, "20-39"), (140, "140-159"), (180, "180-200")] {
            assert_eq!(seen(&rules(), ability).as_deref(), Some(range));
        }
        let exact = RealisticRules { ranges: false, ..rules() };
        assert_eq!(seen(&exact, 147).as_deref(), Some("147"));
        assert_eq!(seen(&exact, 0), None);
        assert_eq!(serde_json::to_string(&rules().seen(140)).expect("written"), r#""140-159""#);
        assert_eq!(serde_json::to_string(&exact.seen(147)).expect("written"), "147");
    }

    #[test]
    fn nobody_is_chosen_by_what_is_kept_back() {
        let scouts = rules();
        assert!(scouts.withholds(Entity::Player, "attribute.pace") && scouts.withholds(Entity::Player, "trait.3"));
        assert!(!scouts.withholds(Entity::Staff, "attribute.tactical"));
        assert!(!scouts.withholds(Entity::Player, "position.st") && !scouts.withholds(Entity::Player, "morale"));
        let anyone = RealisticRules { scouted_only: false, ..scouts };
        assert!(!anyone.withholds(Entity::Player, "attribute.pace"));
        assert!(anyone.withholds(Entity::Player, "attribute.versatility"));
        assert!(anyone.withholds(Entity::Staff, "potential_ability"));
        assert!(!RealisticRules::default().withholds(Entity::Player, "potential_ability"));
    }

    #[test]
    fn a_player_is_covered_as_the_rules_say() {
        let hidden = player_attribute("consistency").expect("placed");
        let covered = |rules: &RealisticRules, known| {
            let mut covered = player(147, 171);
            rules.cover_player(&mut covered, known);
            let once = (covered.current_ability, covered.potential_ability, covered.attributes.clone(), covered.traits);
            // Covered again, nothing more is taken.
            rules.cover_player(&mut covered, known);
            assert_eq!(once, (covered.current_ability, covered.potential_ability, covered.attributes, covered.traits));
            (once.0, once.1, once.2[0], once.2[hidden], once.3)
        };

        let off = RealisticRules::default();
        assert_eq!(covered(&off, false), (147, 171, 12, 12, 0b101));
        assert_eq!(covered(&rules(), true), (140, 0, 12, 0, 0b101));
        assert_eq!(covered(&rules(), false), (0, 0, 0, 0, 0));
        let anyone = RealisticRules { scouted_only: false, ..rules() };
        assert_eq!(covered(&anyone, false), (140, 0, 12, 0, 0b101));
        let potential = RealisticRules { ranges: false, hide_hidden: false, ..anyone.clone() };
        assert_eq!(covered(&potential, false), (147, 0, 12, 12, 0b101));
        let ranges = RealisticRules { hide_potential: false, ..anyone };
        assert_eq!(covered(&ranges, false), (140, 160, 12, 0, 0b101));
    }

    #[test]
    fn staff_keep_their_attributes() {
        let mut member = StaffSummary {
            current_ability: 133,
            potential_ability: 150,
            attributes: vec![14; 3],
            ..StaffSummary::test(2, "A Coach")
        };
        rules().cover_staff(&mut member);
        assert_eq!((member.current_ability, member.potential_ability, member.attributes[0]), (120, 0, 14));
    }

    #[test]
    fn a_profile_is_covered_as_its_row_is() {
        let covered = |rules: &RealisticRules, known| {
            let mut details = saka();
            rules.cover_player(&mut details.summary, known);
            rules.cover_player_details(&mut details);
            let shown = (details.summary.current_ability, details.summary.potential_ability);
            (shown, details.attributes.len(), details.personality.len(), details.traits.len())
        };
        let whole = saka();
        let (attributes, traits) = (whole.attributes.len(), whole.traits.len());
        assert_eq!(covered(&RealisticRules::default(), false), ((181, 188), attributes, 8, traits));
        assert_eq!(covered(&rules(), true), ((180, 0), attributes - HIDDEN.len(), 0, traits));
        assert_eq!(covered(&rules(), false), ((0, 0), 0, 0, 0));

        let mut manager = arteta();
        rules().cover_staff_details(&mut manager);
        let summary = &manager.summary;
        assert_eq!((summary.current_ability, summary.potential_ability), (160, 0));
        assert!(manager.personality.is_empty() && !manager.attributes.is_empty());
    }

    #[test]
    fn a_past_is_covered_as_the_present_is() {
        let fields = [CURRENT_ABILITY, POTENTIAL_ABILITY, VALUE, DEVELOPMENT_GIVEN, "consistency", "pace"];
        let left = |rules: &RealisticRules, known| {
            let series = fields.iter().map(|field| ((*field).to_owned(), Vec::new())).collect();
            let mut progress = Progress { dates: Vec::new(), series };
            rules.cover_progress(&mut progress, known);
            progress.series.into_keys().collect::<Vec<_>>()
        };
        assert_eq!(left(&RealisticRules::default(), false).len(), fields.len());
        assert_eq!(left(&rules(), true), ["pace", VALUE]);
        assert_eq!(left(&rules(), false), [VALUE]);
        let exact = RealisticRules { ranges: false, ..rules() };
        assert_eq!(left(&exact, true), [CURRENT_ABILITY, DEVELOPMENT_GIVEN, "pace", VALUE]);
        assert!(!exact.foretells() && RealisticRules::default().foretells());
        let scouts = RealisticRules { hide_potential: false, hide_hidden: false, ..exact };
        assert!(scouts.foretells());
    }

    #[test]
    fn what_is_hidden_or_closed_is_not_changed() {
        let rules = rules();
        assert!(rules.hides("potential_ability") && rules.hides("current_ability"));
        assert!(rules.hides("attribute.consistency") && !rules.hides("attribute.pace"));
        assert!(rules.hides("personality.ambition") && !rules.hides("finance.balance"));
        assert!(rules.closes(ChangeGroup::Abilities) && !rules.closes(ChangeGroup::Clubs));

        // While only what the scouts know is shown, abilities stay closed.
        let open = RealisticRules { closed: BTreeSet::new(), ..rules.clone() };
        assert!(open.closes(ChangeGroup::Abilities));
        assert!(!RealisticRules { scouted_only: false, ..open }.closes(ChangeGroup::Abilities));

        let off = RealisticRules { on: false, ..rules };
        assert!(ChangeGroup::ALL.into_iter().all(|group| !off.closes(group)));
        assert!(!off.hides("potential_ability") && !off.covers());
    }

    #[test]
    fn rules_are_loosened_by_showing_or_opening_more() {
        let strict = rules();
        assert!(!strict.looser_than(&strict));
        assert!(!strict.looser_than(&RealisticRules::default()), "switched on");
        assert!(RealisticRules::default().looser_than(&strict), "switched off");
        assert!(RealisticRules { ranges: false, ..strict.clone() }.looser_than(&strict));
        let closed = BTreeSet::from([ChangeGroup::Abilities, ChangeGroup::Clubs]);
        let stricter = RealisticRules { closed, ..strict.clone() };
        assert!(!stricter.looser_than(&strict));
        assert!(strict.looser_than(&stricter));
    }

    /// Every field either layout has is of a group on purpose, and so are the names of the larger changes.
    #[test]
    fn every_field_is_of_a_group() {
        let layout = crate::layout_for(27).expect("a layout");
        for entity in [Entity::Player, Entity::Staff, Entity::Club, Entity::NationalTeam] {
            for field in crate::edit::fields(&layout, entity) {
                assert!(ChangeGroup::known(entity, &field.key).is_some(), "{entity} {}", field.key);
            }
        }
        let larger = [
            (Entity::Player, "club", ChangeGroup::Contracts),
            (Entity::Player, "injuries", ChangeGroup::Fitness),
            (Entity::Player, "bans", ChangeGroup::Fitness),
            (Entity::Player, "recurring_injuries", ChangeGroup::Fitness),
            (Entity::Player, "cohesion", ChangeGroup::Fitness),
            (Entity::Player, "tactics", ChangeGroup::Fitness),
            (Entity::Player, "retirement", ChangeGroup::Personal),
            (Entity::Player, "clause", ChangeGroup::Contracts),
            (Entity::Player, "registration", ChangeGroup::Contracts),
            (Entity::Player, "permit", ChangeGroup::Contracts),
            (Entity::Player, "tie.workPermit", ChangeGroup::Personal),
            (Entity::Player, "bond.club", ChangeGroup::Personal),
            (Entity::Player, "language", ChangeGroup::Personal),
            (Entity::Player, "international.retired", ChangeGroup::Personal),
            (Entity::Player, "promise.held", ChangeGroup::Fitness),
            (Entity::Player, "contract.happiness", ChangeGroup::Fitness),
            (Entity::Player, "contract.wage", ChangeGroup::Contracts),
            (Entity::Player, "name.common", ChangeGroup::Personal),
            (Entity::Player, "reputation.world", ChangeGroup::Personal),
            (Entity::Staff, "contract.job", ChangeGroup::Contracts),
            (Entity::Staff, "tendency.3", ChangeGroup::Abilities),
            (Entity::Staff, "knowledge", ChangeGroup::Abilities),
            (Entity::Club, "captain", ChangeGroup::Fitness),
            (Entity::Club, "stadium.name", ChangeGroup::Clubs),
            (Entity::Club, "record.debts", ChangeGroup::Clubs),
            (Entity::Club, "prize.place.3", ChangeGroup::Clubs),
            (Entity::Club, "reputation", ChangeGroup::Clubs),
            (Entity::Club, "window", ChangeGroup::Competitions),
            (Entity::Club, "substitutes", ChangeGroup::Competitions),
            (Entity::Competition, "rule.0.foreign", ChangeGroup::Competitions),
            (Entity::NationalTeam, "youth_rating", ChangeGroup::Clubs),
        ];
        for (entity, field, group) in larger {
            assert_eq!(ChangeGroup::known(entity, field), Some(group), "{field}");
        }
    }

    #[test]
    fn changes_are_counted_by_group_and_by_whom_they_are_of() {
        let change = |entity, uid, field, at, undone| Counted { entity, uid, field, at, undone };
        let counted = count_changes([
            change(Entity::Player, 1, "attribute.pace", 40, false),
            change(Entity::Player, 1, "attribute.passing", 30, false),
            change(Entity::Player, 2, "current_ability", 50, true),
            change(Entity::Club, 1, "finance.balance", 20, false),
        ]);
        let abilities = GroupCount { changes: 2, undone: 1, subjects: 1, last: Some(40) };
        assert_eq!(counted.get(&ChangeGroup::Abilities), Some(&abilities));
        let clubs = GroupCount { changes: 1, undone: 0, subjects: 1, last: Some(20) };
        assert_eq!(counted.get(&ChangeGroup::Clubs), Some(&clubs));
        assert_eq!(counted.len(), 2);
    }

    #[test]
    fn the_rules_are_kept_as_the_window_names_them() {
        let text = serde_json::to_string(&rules()).expect("written");
        assert_eq!(
            text,
            r#"{"on":true,"hidePotential":true,"hideHidden":true,"ranges":true,"scoutedOnly":true,"closed":["abilities"]}"#
        );
        assert_eq!(serde_json::from_str::<RealisticRules>(&text).expect("read"), rules());
        assert_eq!(serde_json::from_str::<RealisticRules>("{}").expect("read"), RealisticRules::default());
    }
}
