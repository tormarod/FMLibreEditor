//! Whom a group of changes is for, said so that it holds in any save: nations, leagues and clubs by their UIDs, which
//! are the database's own and the same in every career started from it, and where in its nation's leagues a club plays.
//!
//! ```json
//! { "nations": [{ "uid": 799, "name": "Türkiye" }], "division": "lower" }
//! ```
//!
//! Every part given must hold, and any one of a list is enough for it. A person's nation is his own, a club's the one
//! its profile names; a league, a club and a division are those of the club a person is at, so someone without one is in
//! none.

use std::collections::{HashMap, HashSet};
use std::sync::OnceLock;

use serde::{Deserialize, Serialize};

use crate::clubs::{ClubIndex, ClubSummary};
use crate::templates::Subject;

/// Something of the game's database by its UID, and what it was called where it was picked: the name is for the reader
/// alone.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Named {
    pub uid: u32,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub name: String,
}

/// Where a club plays among its nation's leagues.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Division {
    /// In its nation's top division (see [`top_leagues`]).
    Top,
    /// In a league below it.
    Lower,
}

/// Whom a group of changes is for: everyone of its kind, without any of these.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields, default)]
pub struct Whom {
    /// Women's football alone, or men's.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub women: Option<bool>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub nations: Vec<Named>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub leagues: Vec<Named>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub clubs: Vec<Named>,
    /// The clubs the user's managers run.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub my_clubs: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub division: Option<Division>,
}

impl Whom {
    pub fn is_everyone(&self) -> bool {
        *self == Self::default()
    }
}

/// What tells whom a [`Whom`] is: the clubs as the lists have them, and the ones the user's managers run.
pub struct Places<'a> {
    clubs: &'a ClubIndex,
    own: &'a [u32],
    /// Worked out from every club the first time a division is asked for.
    top: OnceLock<HashSet<u32>>,
}

impl<'a> Places<'a> {
    pub fn new(clubs: &'a ClubIndex, own: &'a [u32]) -> Self {
        Self { clubs, own, top: OnceLock::new() }
    }

    fn in_division(&self, club: &ClubSummary, division: Division) -> bool {
        let Some(league) = club.league_uid else { return false };
        let top = self.top.get_or_init(|| top_leagues(self.clubs.iter()));
        top.contains(&league) == (division == Division::Top)
    }

    /// Whether `subject` is one of those `whom` is for.
    pub fn includes(&self, whom: &Whom, subject: &Subject<'_>) -> bool {
        let (women, nation, club) = match subject {
            Subject::Player(player) => (player.woman == Some(true), player.nation_uid, player.club_uid),
            Subject::Staff(member) => (member.woman == Some(true), member.nation_uid, member.club_uid),
            Subject::Club(club) => (club.women, club.nation_uid, Some(club.uid)),
            Subject::NationalTeam(team) => (team.women, Some(team.nation_uid), None),
        };
        let among = |named: &[Named], uid: Option<u32>| {
            named.is_empty() || uid.is_some_and(|uid| named.iter().any(|one| one.uid == uid))
        };
        if whom.women.is_some_and(|wanted| wanted != women) || !among(&whom.nations, nation) {
            return false;
        }
        if !among(&whom.clubs, club) || (whom.my_clubs && !club.is_some_and(|uid| self.own.contains(&uid))) {
            return false;
        }
        if whom.leagues.is_empty() && whom.division.is_none() {
            return true;
        }
        let club = match subject {
            Subject::Club(club) => Some(*club),
            _ => club.and_then(|uid| self.clubs.get(uid)),
        };
        club.is_some_and(|club| {
            among(&whom.leagues, club.league_uid)
                && whom.division.is_none_or(|division| self.in_division(club, division))
        })
    }
}

/// The top division of each nation, men's and women's, by UID: the league whose middle club has the highest reputation.
///
/// The game keeps a league's level for the competitions it is playing alone, about 200 of some 2,200 leagues. In a save
/// of FM 27.2.1 this told the one of level 0 in 69 of the 70 nations that have it; in the other, India, it is the Super
/// League, whose clubs are the best known there and which has no level.
pub fn top_leagues<'a>(clubs: impl IntoIterator<Item = &'a ClubSummary>) -> HashSet<u32> {
    let mut leagues: HashMap<u32, (&str, bool, Vec<u16>)> = HashMap::new();
    for club in clubs {
        if let (Some(league), Some(nation)) = (club.league_uid, club.league_nation.as_deref()) {
            let known = leagues.entry(league).or_insert_with(|| (nation, club.women, Vec::new()));
            known.2.push(club.reputation.unwrap_or(0));
        }
    }
    let mut best: HashMap<(&str, bool), (u16, usize, u32)> = HashMap::new();
    for (uid, (nation, women, mut reputations)) in leagues {
        reputations.sort_unstable();
        let league = (reputations[reputations.len() / 2], reputations.len(), uid);
        let held = best.entry((nation, women)).or_insert(league);
        *held = league.max(*held);
    }
    best.into_values().map(|(_, _, uid)| uid).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::players::PlayerSummary;

    fn club(uid: u32, league: Option<(u32, &str)>, reputation: u16) -> ClubSummary {
        let nation = league.map(|(_, nation)| nation.to_owned());
        ClubSummary {
            reputation: Some(reputation),
            nation_uid: nation.as_deref().map(|name| name.len() as u32),
            league_uid: league.map(|(uid, _)| uid),
            league_nation: nation.clone(),
            nation,
            ..ClubSummary::test(uid, &format!("Club {uid}"))
        }
    }

    fn named(uid: u32) -> Vec<Named> {
        vec![Named { uid, name: String::new() }]
    }

    #[test]
    fn a_nation_s_top_division_is_the_one_whose_middle_club_is_best_known() {
        // One well known club went down: its league is still the lower one.
        let mut clubs: Vec<ClubSummary> = (0..5).map(|i| club(i, Some((10, "Spain")), 6000 + i as u16)).collect();
        clubs.extend((5..10).map(|i| club(i, Some((11, "Spain")), 4000)));
        clubs[5].reputation = Some(9000);
        clubs.push(ClubSummary { women: true, ..club(20, Some((12, "Spain")), 3000) });
        clubs.push(club(30, Some((13, "Malta")), 1000));
        clubs.push(club(31, None, 9000));
        assert_eq!(top_leagues(&clubs), HashSet::from([10, 12, 13]));
    }

    #[test]
    fn everything_asked_for_must_hold_and_one_of_a_list_is_enough() {
        let clubs = ClubIndex::new(vec![
            club(1, Some((10, "Spain")), 6000),
            club(2, Some((11, "Spain")), 4000),
            club(3, Some((13, "Malta")), 1000),
            club(4, None, 500),
        ]);
        let own = [2];
        let places = Places::new(&clubs, &own);
        let picked = |whom: &Whom| -> Vec<u32> {
            clubs.iter().filter(|club| places.includes(whom, &Subject::Club(club))).map(|club| club.uid).collect()
        };
        assert_eq!(picked(&Whom::default()), [1, 2, 3, 4]);
        // Both nations' names are five letters long, which is their number here.
        assert_eq!(picked(&Whom { nations: named(5), ..Whom::default() }), [1, 2, 3]);
        assert_eq!(picked(&Whom { division: Some(Division::Top), ..Whom::default() }), [1, 3]);
        assert_eq!(picked(&Whom { division: Some(Division::Lower), ..Whom::default() }), [2]);
        assert_eq!(picked(&Whom { leagues: [named(10), named(13)].concat(), ..Whom::default() }), [1, 3]);
        assert_eq!(picked(&Whom { my_clubs: true, ..Whom::default() }), [2]);
        assert_eq!(picked(&Whom { my_clubs: true, leagues: named(10), ..Whom::default() }), [0u32; 0]);
        assert_eq!(picked(&Whom { women: Some(true), ..Whom::default() }), [0u32; 0]);

        // A player goes by his own nation, and by the league of the club he is at.
        let player = PlayerSummary { nation_uid: Some(7), club_uid: Some(1), ..PlayerSummary::test(9, "Him") };
        let free = PlayerSummary { club_uid: None, ..PlayerSummary::test(8, "Free") };
        let is = |whom: &Whom, player| places.includes(whom, &Subject::Player(player));
        assert!(is(&Whom { nations: named(7), leagues: named(10), ..Whom::default() }, &player));
        assert!(!is(&Whom { nations: named(5), ..Whom::default() }, &player));
        assert!(!is(&Whom { division: Some(Division::Lower), ..Whom::default() }, &free));
        assert!(is(&Whom::default(), &free));
    }

    #[test]
    fn it_reads_back_as_written_and_refuses_what_it_does_not_know() {
        let whom = Whom { nations: named(5), division: Some(Division::Lower), ..Whom::default() };
        let text = serde_json::to_string(&whom).expect("text");
        assert_eq!(text, r#"{"nations":[{"uid":5}],"division":"lower"}"#);
        assert_eq!(serde_json::from_str::<Whom>(&text).expect("read"), whom);
        assert!(serde_json::from_str::<Whom>(r#"{ "planets": [] }"#).is_err());
    }
}
