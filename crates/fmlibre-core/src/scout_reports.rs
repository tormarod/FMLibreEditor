//! What the user's scouts make of players: how well they know each, what they take his abilities for, and how much they
//! recommend him.
//!
//! A human manager's object holds a list of the reports the staff wrote, one for each player scouted (see
//! [`ScoutReportsLayout`] and docs/recon/fm27-scout-reports.md): what the game's "Players Scouted" lists and the
//! reports on a player's page show. The game reckons everything it shows of a player from how well the scouts know him,
//! and this reads the same: his abilities as the stars the scouts give him, a range while they are not sure, their
//! recommendation, and their knowledge of him in percent and in the game's own steps. Nothing here writes.

use std::collections::HashMap;

use fmlibre_mem::is_user_pointer;
use serde::{Deserialize, Serialize};

use crate::date::FmDate;
use crate::players::{PlayerIndex, PlayerSummary};
use crate::profile::ScoutReportsLayout;
use crate::session::Session;
use crate::staff::StaffSummary;

/// The step from which the game shows nearly everything of a player ("Reasonable", 61% and up): most attributes as they
/// are and his traits. Below it, it shows ranges, and asks for more scouting.
pub const WELL_KNOWN: u8 = 4;

/// The best step, "Extensive".
pub const MOST_KNOWN: u8 = 5;

/// The most stars the scouts give, in halves: 11 to 20 are a half to five gold ones, 1 to 10 as many silver ones.
pub const MOST_STARS: u8 = 20;

/// The parts of a report the player list can show, sort by and look for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScoutsSay {
    /// The stars of his current and of his potential ability: what the scouts are sure of, then the most it may be.
    Ability,
    Potential,
    Recommendation,
    /// In percent.
    Knowledge,
}

impl ScoutsSay {
    /// The part of `key`, as the window names it.
    pub fn parse(key: &str) -> Option<Self> {
        Some(match key {
            "ability" => Self::Ability,
            "potential" => Self::Potential,
            "recommendation" => Self::Recommendation,
            "knowledge" => Self::Knowledge,
            _ => return None,
        })
    }

    /// What `view` says, as one number to sort by; stars as a hundred times the least and the most of them.
    pub fn of(self, view: &ScoutsView) -> i64 {
        let stars = |[least, most]: [u8; 2]| i64::from(least) * 100 + i64::from(most);
        match self {
            Self::Ability => stars(view.ability),
            Self::Potential => stars(view.potential),
            Self::Recommendation => view.recommendation.into(),
            Self::Knowledge => view.knowledge.into(),
        }
    }
}

/// What the player list asks of the scouts' reports; unset, it asks for none.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ScoutsBound {
    /// Only players there is a report on.
    pub reported: bool,
    /// The least they recommend him, 0 to 100, and the fewest stars they are sure of, up to [`MOST_STARS`].
    pub recommendation: Option<u8>,
    pub ability: Option<u8>,
    pub potential: Option<u8>,
}

impl ScoutsBound {
    /// Whether what the scouts say of a player keeps to it: nothing at all keeps to nothing asked.
    pub(crate) fn holds(&self, view: Option<&ScoutsView>) -> bool {
        let Some(view) = view else {
            return *self == Self::default();
        };
        let at_least = |least: Option<u8>, value: u8| least.is_none_or(|least| value >= least);
        at_least(self.recommendation, view.recommendation)
            && at_least(self.ability, view.ability[0])
            && at_least(self.potential, view.potential[0])
    }
}

/// The most reports a manager is taken to have, and how many of a list have to be reports on players of the save, in
/// hundredths.
const MOST_REPORTS: u64 = 100_000;
const REPORTS: usize = 90;

/// What the user's scouts make of a player.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ScoutsView {
    /// How well they know him in percent, and the game's word for that: 1 to [`MOST_KNOWN`].
    pub knowledge: u8,
    pub level: u8,
    /// How much they recommend him, 0 to 100.
    pub recommendation: u8,
    /// The least and the most stars they give his current and his potential ability, up to [`MOST_STARS`].
    pub ability: [u8; 2],
    pub potential: [u8; 2],
    /// The day of the report.
    pub date: Option<FmDate>,
}

impl ScoutsView {
    /// Whether they know him well enough to say what he can do (see [`WELL_KNOWN`]).
    pub fn is_well_known(&self) -> bool {
        self.level >= WELL_KNOWN
    }

    /// The report whose first bytes are `report`, with the stars of his potential from the record it points at; none
    /// where they hold what no report does.
    fn read(layout: &ScoutReportsLayout, report: &[u8], potential: [u8; 2]) -> Option<Self> {
        let at = |offset: u64| report.get(offset as usize).copied();
        let pair = |offset: u64| Some([at(offset)?, at(offset + 1)?]);
        let word = |offset: u64| Some(u16::from_le_bytes(pair(offset)?));
        let view = Self {
            knowledge: at(layout.knowledge)?,
            level: at(layout.level)?,
            recommendation: at(layout.recommendation)?,
            ability: pair(layout.ability)?,
            potential,
            date: FmDate::from_raw(word(layout.date)?, word(layout.date + 2)?),
        };
        let stars = |[least, most]: [u8; 2]| (1..=MOST_STARS).contains(&least) && (least..=MOST_STARS).contains(&most);
        let holds = view.knowledge <= 100
            && view.level <= MOST_KNOWN
            && view.recommendation <= 100
            && stars(view.ability)
            && stars(view.potential);
        holds.then_some(view)
    }
}

/// Gives each player of `players` what `reports` say of him, and takes away what they no longer do.
pub fn fill_scouted(players: &mut PlayerIndex, reports: &HashMap<u32, ScoutsView>) {
    let changed: Vec<(u32, Option<ScoutsView>)> = players
        .iter()
        .map(|player| (player.uid, reports.get(&player.uid).copied(), player.scouted))
        .filter(|(_, now, before)| now != before)
        .map(|(uid, now, _)| (uid, now))
        .collect();
    for (uid, view) in changed {
        players.update(uid, |player: &mut PlayerSummary| player.scouted = view);
    }
}

impl Session {
    /// What the scouts of the human managers among `staff` make of `players`, by their UIDs; none where the layout does
    /// not place their reports, or what is there are no reports on these players. Of one whom two managers have had
    /// scouted, the report of those who know him better.
    pub fn scout_reports<'a>(
        &self,
        staff: impl IntoIterator<Item = &'a StaffSummary>,
        players: &PlayerIndex,
    ) -> Option<HashMap<u32, ScoutsView>> {
        let layout = self.layout.scout_reports.as_ref()?;
        let managers: Vec<&StaffSummary> = staff.into_iter().filter(|member| member.is_human).collect();
        if managers.is_empty() {
            return None;
        }
        // The game points at people by the block with their UID; on the Mac that is not where their person starts.
        let p = &self.layout.player;
        let whose: HashMap<u64, u32> = players
            .iter()
            .flat_map(|player| {
                let at = |offset: u64| (player.address + p.at(offset, player.shift), player.uid);
                [at(p.identity()), at(p.person_block)]
            })
            .collect();
        let mut views: HashMap<u32, ScoutsView> = HashMap::new();
        for manager in managers {
            for (uid, view) in self.reports_at(manager.address + layout.list, layout, &whose)? {
                let known = views.entry(uid).or_insert(view);
                if (view.level, view.knowledge, view.date) > (known.level, known.knowledge, known.date) {
                    *known = view;
                }
            }
        }
        Some(views)
    }

    /// The reports of the list at `at`, by the UIDs of the players they are about, whom `whose` names by where the game
    /// points at them; none where it is no list of reports.
    fn reports_at(
        &self,
        at: u64,
        layout: &ScoutReportsLayout,
        whose: &HashMap<u64, u32>,
    ) -> Option<Vec<(u32, ScoutsView)>> {
        let (begin, end) = (self.process.read_u64(at).ok()?, self.process.read_u64(at + 8).ok()?);
        if begin == 0 && end == 0 {
            return Some(Vec::new());
        }
        let count = end.checked_sub(begin).filter(|size| size % 8 == 0)? / 8;
        if !is_user_pointer(begin) || count > MOST_REPORTS {
            return None;
        }
        let entries = self.process.read_bytes(begin, (count * 8) as usize).ok()?;
        let entries = entries.as_chunks::<8>().0;
        let reports: Vec<(u32, ScoutsView)> =
            entries.iter().filter_map(|entry| self.report_at(u64::from_le_bytes(*entry), layout, whose)).collect();
        (reports.len() * 100 >= entries.len() * REPORTS).then_some(reports)
    }

    fn report_at(&self, at: u64, layout: &ScoutReportsLayout, whose: &HashMap<u64, u32>) -> Option<(u32, ScoutsView)> {
        let report = Some(at).filter(|&at| is_user_pointer(at))?;
        let report = self.process.read_bytes(report, layout.end() as usize).ok()?;
        let pointer = |offset: u64| {
            let bytes = report.get(offset as usize..offset as usize + 8)?;
            Some(u64::from_le_bytes(bytes.try_into().ok()?))
        };
        let uid = *whose.get(&pointer(layout.player)?)?;
        let detail = pointer(layout.detail).filter(|&detail| is_user_pointer(detail))?;
        let potential = self.process.read_bytes(detail + layout.potential, 2).ok()?;
        ScoutsView::read(layout, &report, [potential[0], potential[1]]).map(|view| (uid, view))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The reports on two players, as the game had them on 22 October 2033 (Game Pass 0.9.2701.0): the first knows
    /// Dorgéles Néné "Minimal" (40%) and calls him 3 to 3.5 stars, the second Timothy Weah "Extensive" (100%), 3.5.
    pub(super) const NENE: [u8; 0x48] = [
        0x08, 0x63, 0x86, 0x2a, 0xb5, 0x01, 0, 0, 0x80, 0xb0, 0x38, 0x25, 0xb5, 0x01, 0, 0, 0xf0, 0x36, 0x2f, 0x1f,
        0xb5, 0x01, 0, 0, 0xef, 0x34, 0xf1, 0x07, 0xff, 0xff, 0xff, 0xff, 0xf9, 0x4d, 0xfe, 0xff, 0xf9, 0x4d, 0xfe,
        0xff, 0xb8, 0x03, 0, 0, 0x7d, 0x02, 0, 0, 0xc0, 0xc8, 0x94, 0x2c, 0xb5, 0x01, 0, 0, 0, 0x08, 0, 0, 0x42, 0x10,
        0x11, 0x28, 0x02, 0, 0xff, 0, 0, 0, 0, 0,
    ];
    pub(super) const WEAH: [u8; 0x48] = [
        0x38, 0x27, 0x65, 0x2a, 0xb5, 0x01, 0, 0, 0, 0xff, 0x33, 0x25, 0xb5, 0x01, 0, 0, 0xf0, 0x36, 0x2f, 0x1f, 0xb5,
        0x01, 0, 0, 0x20, 0x1b, 0xf1, 0x07, 0xff, 0xff, 0xff, 0xff, 0xb4, 0xf8, 0xff, 0xff, 0xf9, 0x4d, 0xfe, 0xff,
        0xb8, 0x03, 0, 0, 0x7d, 0x02, 0, 0, 0xf0, 0xe5, 0x95, 0x2c, 0xb5, 0x01, 0, 0, 0, 0x08, 0, 0, 0x49, 0x11, 0x11,
        0x64, 0x05, 0, 0xff, 0, 0, 0, 0, 0,
    ];

    pub(super) fn layout() -> ScoutReportsLayout {
        crate::layout_for(27).and_then(|layout| layout.scout_reports).expect("the reports")
    }

    #[test]
    fn a_report_says_how_well_a_player_is_known_and_what_he_is_worth() {
        let nene = ScoutsView::read(&layout(), &NENE, [16, 17]).expect("a report");
        assert_eq!((nene.knowledge, nene.level, nene.recommendation), (40, 2, 66));
        assert_eq!((nene.ability, nene.potential), ([16, 17], [16, 17]));
        assert_eq!(nene.date.map(|day| (day.year, day.month, day.day)), Some((2033, 8, 27)));
        assert!(!nene.is_well_known());

        let weah = ScoutsView::read(&layout(), &WEAH, [17, 17]).expect("a report");
        assert_eq!((weah.knowledge, weah.level, weah.recommendation), (100, MOST_KNOWN, 73));
        assert!(weah.is_well_known());
    }

    #[test]
    fn players_are_looked_for_by_what_the_scouts_say() {
        let nene = ScoutsView::read(&layout(), &NENE, [16, 18]).expect("a report");
        let said = |key: &str| ScoutsSay::parse(key).map(|part| part.of(&nene));
        assert_eq!(said("ability"), Some(1617));
        assert_eq!((said("potential"), said("recommendation"), said("knowledge")), (Some(1618), Some(66), Some(40)));
        assert_eq!(said("price"), None);

        let nothing = ScoutsBound::default();
        assert!(nothing.holds(Some(&nene)) && nothing.holds(None));
        assert!(!ScoutsBound { reported: true, ..nothing }.holds(None));
        let recommended = |least| ScoutsBound { recommendation: Some(least), ..nothing };
        assert!(recommended(66).holds(Some(&nene)) && !recommended(67).holds(Some(&nene)));
        assert!(!recommended(0).holds(None), "a bound asks for a report");
        // The stars the scouts are sure of, not those he may have.
        let potential = |least| ScoutsBound { potential: Some(least), ..nothing };
        assert!(potential(16).holds(Some(&nene)) && !potential(17).holds(Some(&nene)));
        assert!(!ScoutsBound { ability: Some(17), ..nothing }.holds(Some(&nene)));
    }

    #[test]
    fn what_no_report_holds_is_none() {
        let read = |change: &dyn Fn(&mut [u8; 0x48]), potential| {
            let mut report = WEAH;
            change(&mut report);
            ScoutsView::read(&layout(), &report, potential)
        };
        assert!(read(&|_| (), [17, 17]).is_some());
        assert!(read(&|report| report[0x3f] = 101, [17, 17]).is_none());
        assert!(read(&|report| report[0x40] = 6, [17, 17]).is_none());
        // The least is no more than the most, and there are five stars of each kind.
        assert!(read(&|report| report[0x3d] = 18, [17, 17]).is_none());
        assert!(read(&|_| (), [0, 17]).is_none());
        assert!(read(&|_| (), [17, 21]).is_none());
        assert!(ScoutsView::read(&layout(), &WEAH[..0x20], [17, 17]).is_none());
    }
}

/// The reports laid out in memory of the test's own as the game lays them out (see `Session::over`): Windows only.
#[cfg(all(test, windows))]
mod memory {
    use super::tests::{NENE, WEAH, layout};
    use super::*;
    use crate::session::Blocks;
    use fmlibre_mem::Process;

    /// A human manager in block 0, two players in blocks 1 and 2, the entries of the list in block 3, the reports in
    /// block 4 and what they point at in blocks 5 and 6.
    struct World {
        memory: Blocks,
        session: Session,
        players: PlayerIndex,
    }

    const UIDS: [u32; 2] = [12_088_462, 48_042_432];

    impl World {
        fn new() -> Self {
            let memory = Blocks::new(7);
            let process = Process::open_read_write(std::process::id()).expect("the test opens its own process");
            let session = Session::over(process, crate::layout_for(27).expect("FM27 layout"));
            let of = |place: usize, uid: u32, name: &str| {
                // The second also is on a staff: his person is further on.
                let shift = if place == 1 { 0xF8 } else { 0 };
                let mut player = PlayerSummary::test(uid, name);
                (player.address, player.shift) = (memory.at(1 + place as u64), shift);
                player
            };
            let players = vec![of(0, UIDS[0], "Dorgéles Néné"), of(1, UIDS[1], "Timothy Weah")];
            let world = Self { session, players: PlayerIndex::new(players), memory };
            for (place, report) in [NENE, WEAH].iter().enumerate() {
                let at = world.memory.at(4) + 0x100 * place as u64;
                world.session.put(at, report);
                let player = world.players.get(UIDS[place]).expect("listed");
                let p = &world.session.layout.player;
                world.session.put_pointer(at + layout().player, player.address + p.at(p.identity(), player.shift));
                let detail = world.memory.at(5 + place as u64);
                world.session.put_pointer(at + layout().detail, detail);
                world.session.put(detail + layout().potential, &[16, 17]);
                world.session.put_pointer(world.memory.at(3) + 8 * place as u64, at);
            }
            world.list(2);
            world
        }

        /// Has the manager's list end after `count` entries.
        fn list(&self, count: u64) {
            let list = self.memory.at(0) + layout().list;
            self.session.put_pointer(list, self.memory.at(3));
            self.session.put_pointer(list + 8, self.memory.at(3) + 8 * count);
        }

        fn read(&self) -> Option<HashMap<u32, ScoutsView>> {
            let mut manager = StaffSummary::test(2_002_083_597, "The user");
            (manager.is_human, manager.address) = (true, self.memory.at(0));
            // The assistant has none.
            self.session.scout_reports([&StaffSummary::test(1, "An assistant"), &manager], &self.players)
        }
    }

    #[test]
    fn a_managers_reports_are_found_by_the_players_they_name() {
        let mut world = World::new();
        let views = world.read().expect("reports");
        assert_eq!((views.len(), views[&UIDS[0]].knowledge, views[&UIDS[1]].knowledge), (2, 40, 100));

        fill_scouted(&mut world.players, &views);
        assert_eq!(world.players.get(UIDS[1]).and_then(|player| player.scouted), Some(views[&UIDS[1]]));
        // One whose report is gone is not scouted any more.
        world.list(1);
        let views = world.read().expect("reports");
        fill_scouted(&mut world.players, &views);
        let scouted = UIDS.map(|uid| world.players.get(uid).is_some_and(|player| player.scouted.is_some()));
        assert_eq!(scouted, [true, false]);
    }

    #[test]
    fn a_list_of_something_else_is_none() {
        let world = World::new();
        // An entry that is no report on a player of the save: too many of so few.
        world.session.put_pointer(world.memory.at(3) + 16, world.memory.at(6));
        world.list(3);
        assert_eq!(world.read(), None);
        // A new career has an empty list, or none yet.
        world.list(0);
        assert_eq!(world.read(), Some(HashMap::new()));
        world.session.put(world.memory.at(0) + layout().list, &[0; 16]);
        assert_eq!(world.read(), Some(HashMap::new()));
        // Without a manager there is nobody to know anyone.
        assert_eq!(world.session.scout_reports([], &world.players), None);
    }
}
