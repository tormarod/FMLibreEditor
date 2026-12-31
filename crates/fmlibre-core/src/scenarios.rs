//! Scenarios: the packages the app comes with (see [`crate::packages`]), each made to order from where it is for and one
//! number, such as "Healthier clubs" for Türkiye from £25M.
//!
//! A new scenario is a new entry of [`CareerScenario`] with what it asks for and the parts it makes, and its name in the app's
//! dictionaries.

use serde::{Deserialize, Serialize};

use crate::edit::{Entity, YOUTH_RATING};
use crate::packages::{FOREIGNERS, GroupPart, Package, PackageError, Part, RulePart};
use crate::templates::{Change, Condition, DATE_OF_BIRTH, Step, Template};
use crate::whom::{Division, Named, Whom};

/// A limit no squad comes to, as the game's own lists have it where there is none.
const NO_LIMIT: i32 = 99;

/// The age stars are made, and the oldest a player of a golden generation is.
const STAR_AGE: i64 = 18;
const GENERATION_AGE: i64 = 21;

/// What a part of a club's money comes to beside the balance asked for: its transfer budget, and either one in a league
/// below the top.
const SHARE: i64 = 5;

/// One of them, in the order the app offers them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum CareerScenario {
    /// No limit on foreign players in a competition, this season and the next.
    OpenLeague,
    /// A nation's clubs, or a league's, with money in the bank and to spend.
    HealthyClubs,
    /// Every club with the same balance and transfer budget.
    EqualBudgets,
    /// The best players in the world at 18, as good as they are.
    YoungStars,
    /// Better youth setups in the leagues below a nation's top one.
    LowerLeagueYouth,
    /// More potential for a nation's young players, and for those it is still to bring up.
    GoldenGeneration,
}

/// Where a scenario is for, as it asks.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum PlaceAsked {
    /// A competition that limits foreign players.
    Competition,
    /// A nation or a league.
    NationOrLeague,
    /// A nation, a league, or every top division.
    AnyClubs,
    Nation,
}

/// The number a scenario asks for, as the game shows it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AmountAsked {
    pub kind: AmountKind,
    pub least: i64,
    pub most: i64,
    pub usual: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum AmountKind {
    /// Pounds.
    Money,
    /// An ability from 1 to 200, or points of one.
    Ability,
    /// A facility's level, from 1 to 20.
    Level,
}

/// A scenario and what it asks for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ScenarioAsks {
    pub scenario: CareerScenario,
    pub place: Option<PlaceAsked>,
    pub amount: Option<AmountAsked>,
}

const fn asks(
    scenario: CareerScenario,
    place: Option<PlaceAsked>,
    amount: Option<(AmountKind, i64, i64, i64)>,
) -> ScenarioAsks {
    let amount = match amount {
        Some((kind, least, most, usual)) => Some(AmountAsked { kind, least, most, usual }),
        None => None,
    };
    ScenarioAsks { scenario, place, amount }
}

/// Every scenario, in the order the app offers them.
const SCENARIOS: [ScenarioAsks; 6] = [
    asks(CareerScenario::OpenLeague, Some(PlaceAsked::Competition), None),
    asks(
        CareerScenario::HealthyClubs,
        Some(PlaceAsked::NationOrLeague),
        Some((AmountKind::Money, 1_000_000, 1_000_000_000, 25_000_000)),
    ),
    asks(
        CareerScenario::EqualBudgets,
        Some(PlaceAsked::AnyClubs),
        Some((AmountKind::Money, 0, 1_000_000_000, 25_000_000)),
    ),
    asks(CareerScenario::YoungStars, None, Some((AmountKind::Ability, 120, 200, 170))),
    asks(CareerScenario::LowerLeagueYouth, Some(PlaceAsked::Nation), Some((AmountKind::Level, 2, 20, 14))),
    asks(CareerScenario::GoldenGeneration, Some(PlaceAsked::Nation), Some((AmountKind::Ability, 5, 60, 20))),
];

/// Every scenario and what it asks for, in the order the app offers them.
pub fn scenarios() -> &'static [ScenarioAsks] {
    &SCENARIOS
}

/// Where a scenario ordered is for.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ScenarioPlace {
    Competition(Named),
    Nation(Named),
    League(Named),
    /// Every nation's top division.
    TopDivisions,
}

/// A scenario with its choices made.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ScenarioOrder {
    pub scenario: CareerScenario,
    #[serde(default)]
    pub place: Option<ScenarioPlace>,
    #[serde(default)]
    pub amount: Option<i64>,
}

impl ScenarioOrder {
    /// The package it is, without a name. Refused without a place it can be for, or a number in its range.
    pub fn package(&self) -> Result<Package, PackageError> {
        let asked = SCENARIOS.iter().find(|asked| asked.scenario == self.scenario).ok_or(PackageError::NotOne)?;
        let amount = match (asked.amount, self.amount) {
            (Some(range), amount) => {
                let amount = amount.unwrap_or(range.usual);
                if !(range.least..=range.most).contains(&amount) {
                    return Err(PackageError::Amount { least: range.least, most: range.most });
                }
                amount
            }
            (None, _) => 0,
        };
        let parts = match self.scenario {
            CareerScenario::OpenLeague => {
                let Some(ScenarioPlace::Competition(competition)) = &self.place else {
                    return Err(PackageError::NoPlace);
                };
                vec![Part::Rule(RulePart {
                    competition: competition.clone(),
                    rule: FOREIGNERS.to_owned(),
                    at_most: Some(NO_LIMIT),
                    at_least: None,
                    condition: None,
                    teams_from: None,
                    season: None,
                })]
            }
            CareerScenario::HealthyClubs => match &self.place {
                // A nation's clubs below its top division play for less.
                Some(ScenarioPlace::Nation(_)) => {
                    let whole = self.clubs()?;
                    let of = |division: Division| Whom { division: Some(division), ..whole.clone() };
                    vec![healthy(of(Division::Top), amount), healthy(of(Division::Lower), amount / SHARE)]
                }
                Some(ScenarioPlace::League(_)) => vec![healthy(self.clubs()?, amount)],
                _ => return Err(PackageError::NoPlace),
            },
            CareerScenario::EqualBudgets => {
                let same = |field: &str| Step::field(field, Change::Set(amount));
                vec![clubs(self.clubs()?, vec![same("finance.balance"), same("finance.transfer_budget")])]
            }
            CareerScenario::YoungStars => {
                let only = vec![at_least("current_ability", amount), at_least("age", STAR_AGE + 1)];
                let steps = vec![Step::field(DATE_OF_BIRTH, Change::YearsOld(STAR_AGE))];
                vec![group(Entity::Player, Whom::default(), only, steps)]
            }
            CareerScenario::LowerLeagueYouth => {
                let Some(ScenarioPlace::Nation(_)) = &self.place else { return Err(PackageError::NoPlace) };
                let among = Whom { division: Some(Division::Lower), ..self.clubs()? };
                let better = |field: &str| Step::field(field, Change::AtLeast(amount));
                let steps =
                    ["facilities.youth_facilities", "facilities.youth_coaching", "facilities.youth_recruitment"];
                vec![clubs(among, steps.map(better).to_vec())]
            }
            CareerScenario::GoldenGeneration => {
                let Some(ScenarioPlace::Nation(_)) = &self.place else { return Err(PackageError::NoPlace) };
                let young = Condition { field: "age".to_owned(), at_least: None, at_most: Some(GENERATION_AGE) };
                let more = |field: &str| vec![Step::field(field, Change::Add(amount))];
                vec![
                    group(Entity::Player, self.clubs()?, vec![young], more("potential_ability")),
                    group(Entity::NationalTeam, self.clubs()?, Vec::new(), more(YOUTH_RATING)),
                ]
            }
        };
        Ok(Package { name: String::new(), about: String::new(), parts })
    }

    /// Everyone of the place, for a scenario that is for a nation's, a league's or every top division's.
    fn clubs(&self) -> Result<Whom, PackageError> {
        let everyone = Whom::default();
        match &self.place {
            Some(ScenarioPlace::Nation(nation)) => Ok(Whom { nations: vec![nation.clone()], ..everyone }),
            Some(ScenarioPlace::League(league)) => Ok(Whom { leagues: vec![league.clone()], ..everyone }),
            Some(ScenarioPlace::TopDivisions) => Ok(Whom { division: Some(Division::Top), ..everyone }),
            Some(ScenarioPlace::Competition(_)) | None => Err(PackageError::NoPlace),
        }
    }
}

fn at_least(field: &str, value: i64) -> Condition {
    Condition { field: field.to_owned(), at_least: Some(value), at_most: None }
}

fn group(entity: Entity, among: Whom, only: Vec<Condition>, steps: Vec<Step>) -> Part {
    let template = Template { name: String::new(), entity, only, keep_better: false, steps };
    Part::Group(Box::new(GroupPart { among, template }))
}

fn clubs(among: Whom, steps: Vec<Step>) -> Part {
    group(Entity::Club, among, Vec::new(), steps)
}

/// Clubs with `balance` in the bank at least and a share of it to spend on players, and a fifth more for wages. Not
/// `finance.wage_budget`, what their wages come to now (see the recipe `richClub`).
fn healthy(among: Whom, balance: i64) -> Part {
    clubs(
        among,
        vec![
            Step::field("finance.balance", Change::AtLeast(balance)),
            Step::field("finance.transfer_budget", Change::AtLeast(balance / SHARE)),
            Step::field("finance.total_wage_budget", Change::Percent(120)),
        ],
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::edit::{Field, fields};

    fn table(entity: Entity) -> Vec<Field> {
        fields(&crate::layout_for(27).expect("FM27 layout"), entity)
    }

    fn turkiye() -> Named {
        Named { uid: 799, name: "Türkiye".to_owned() }
    }

    #[test]
    fn every_scenario_makes_a_package_the_editor_can_use() {
        for asked in scenarios() {
            let place = asked.place.map(|place| match place {
                PlaceAsked::Competition => {
                    ScenarioPlace::Competition(Named { uid: 130286, name: "Süper Lig".to_owned() })
                }
                PlaceAsked::AnyClubs => ScenarioPlace::TopDivisions,
                PlaceAsked::Nation | PlaceAsked::NationOrLeague => ScenarioPlace::Nation(turkiye()),
            });
            for amount in asked.amount.map_or(vec![None], |of| vec![None, Some(of.least), Some(of.most)]) {
                let order = ScenarioOrder { scenario: asked.scenario, place: place.clone(), amount };
                let package = order.package().expect("a package");
                package.check(table).unwrap_or_else(|err| panic!("{order:?}: {err}"));
                assert_eq!(Package::from_text(&package.to_text()).expect("read back"), package);
            }
        }
    }

    #[test]
    fn an_order_without_its_place_or_out_of_range_is_refused() {
        let code = |scenario: CareerScenario, place: Option<ScenarioPlace>, amount: Option<i64>| {
            crate::coded::Coded::code(&ScenarioOrder { scenario, place, amount }.package().expect_err("refused"))
        };
        let nation = || Some(ScenarioPlace::Nation(turkiye()));
        assert_eq!(code(CareerScenario::OpenLeague, nation(), None), "package.noPlace");
        assert_eq!(code(CareerScenario::GoldenGeneration, None, None), "package.noPlace");
        assert_eq!(code(CareerScenario::LowerLeagueYouth, Some(ScenarioPlace::TopDivisions), None), "package.noPlace");
        assert_eq!(code(CareerScenario::HealthyClubs, Some(ScenarioPlace::TopDivisions), None), "package.noPlace");
        assert_eq!(code(CareerScenario::LowerLeagueYouth, nation(), Some(21)), "package.amount");
        assert_eq!(code(CareerScenario::YoungStars, None, Some(0)), "package.amount");
    }

    #[test]
    fn a_nation_s_lower_leagues_get_a_fifth_of_the_top_division_s_money() {
        let order = ScenarioOrder {
            scenario: CareerScenario::HealthyClubs,
            place: Some(ScenarioPlace::Nation(turkiye())),
            amount: Some(50_000_000),
        };
        let least = |part: &Part| {
            let Part::Group(group) = part else { panic!("{part:?}") };
            let Step::Fields { change: Change::AtLeast(least), .. } = group.template.steps[0] else {
                panic!("{group:?}")
            };
            (group.among.division, least)
        };
        let parts: Vec<_> = order.package().expect("a package").parts.iter().map(least).collect();
        assert_eq!(parts, [(Some(Division::Top), 50_000_000), (Some(Division::Lower), 10_000_000)]);
    }
}
