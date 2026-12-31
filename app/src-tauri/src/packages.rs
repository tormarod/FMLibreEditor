//! Packages of changes made to be shared (see [`fmlibre_core::Package`]): the scenarios the app comes with, made to
//! order, and the user's own, kept in the app's data folder. One is made from changes in the log, or read from a text
//! someone shared; worked out for the save the game has loaded, shown, and written as one batch that `undo_batch` takes
//! back.

use std::collections::{BTreeMap, HashMap, HashSet};

use fmlibre_core::{
    EachPart, Entity, FmDate, Kind, LeftAlone, LeftOut, Missing, Named as NamedThing, One, Package, PackageError,
    PackagePlan, Part, PartPlan, Planned, PlannedRule, RulePart, RuleReadError, SaveLists, ScenarioAsks, ScenarioOrder,
    Season,
};
use serde::{Deserialize, Serialize};
use tauri::{Manager, State};

use crate::named_list::{Named, NamedList, clean_name, file_stem};
use crate::{
    AppState, Connection, DataFolders, ExportReport, ExportsFolder, Failure, FrozenFile, LoggedChange, MassFailure,
    MassReport, RuleInput, export_failure, new_export_file, not_connected,
};

/// The file in the app's data folder that keeps the packages.
pub(crate) const PACKAGES_FILE: &str = "packages.json";

/// The longest a package's words about itself are, in characters.
const LONGEST_ABOUT: usize = 300;

/// Most rows of a kind a preview lists for each part; the counts cover all of them.
const PREVIEW_ROWS: usize = 200;

/// The date of birth, which tells a person from another of his UID.
const DATE_OF_BIRTH: &str = "date_of_birth";

impl Named for Package {
    const LIST: &'static str = "packages";
    const MOST: usize = 50;

    fn name(&self) -> &str {
        &self.name
    }

    fn no_file(reason: String) -> Failure {
        let message = format!("The packages could not be read or saved: {reason}");
        Failure::new("package.files", message).with("reason", reason)
    }

    fn full() -> Failure {
        Failure::new("package.full", "No more packages can be kept: delete one first.")
    }

    fn taken(name: &str) -> Failure {
        Failure::new("package.taken", format!("There is a package called {name} already.")).with("name", name)
    }
}

impl From<PackageError> for Failure {
    fn from(err: PackageError) -> Self {
        Failure::coded(&err)
    }
}

/// What wrote a change that is one of many and was not made by hand, for the change log to say.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Origin {
    pub(crate) kind: OriginKind,
    /// What it is called.
    pub(crate) name: String,
    /// The run of an automation that wrote it, by its moment (see `fmlibre_core::Run`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) run: Option<u64>,
    /// Whether the log lists the change only until the next run writes its like, and the career's history not at all.
    #[serde(skip)]
    pub(crate) passing: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) enum OriginKind {
    Package,
    Automation,
}

/// A package that was worked out and shown, waiting to be applied as it was shown.
pub(crate) struct PendingPackage {
    id: u32,
    name: String,
    plan: PackagePlan,
}

/// What a package would do to the save, part by part.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct PackagePreview {
    /// What `apply_package` takes to write exactly these changes.
    id: u32,
    changes: usize,
    /// How many players, staff, clubs, national teams and competitions it changes something of, by their kind.
    affected: HashMap<Entity, usize>,
    parts: Vec<PartPreview>,
}

impl PackagePreview {
    pub(crate) fn of(id: u32, plan: &PackagePlan) -> Self {
        let parts = plan.parts.iter().map(PartPreview::of).collect();
        Self { id, changes: plan.changes(), affected: affected(plan), parts }
    }
}

/// What one of its parts comes to: how many it is for, and the first of what it changes, does not find and leaves
/// alone.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct PartPreview {
    found: usize,
    /// How many more it would be for if the game kept these values of them.
    without: usize,
    changes: usize,
    rows: Vec<Planned>,
    rules: Vec<PlannedRule>,
    heals: Vec<PackageHeal>,
    keeps_playing: Vec<PackageKeep>,
    missing_count: usize,
    missing: Vec<Missing>,
    skipped_count: usize,
    skipped: Vec<LeftAlone>,
    closed: Vec<LeftAlone>,
    left: Vec<LeftOut>,
}

#[derive(Serialize)]
struct PackageHeal {
    uid: u32,
    name: String,
    injuries: usize,
}

#[derive(Serialize)]
struct PackageKeep {
    uid: u32,
    name: String,
    retires: Option<FmDate>,
}

impl PartPreview {
    fn of(part: &PartPlan) -> Self {
        let heals = part.heals.iter().take(PREVIEW_ROWS);
        let keeps_playing = part.keeps_playing.iter().take(PREVIEW_ROWS);
        Self {
            found: part.found,
            without: part.without,
            changes: part.changes(),
            rows: part.planned.iter().take(PREVIEW_ROWS).cloned().collect(),
            rules: part.rules.clone(),
            heals: heals
                .map(|(uid, name, injuries)| PackageHeal { uid: *uid, name: name.clone(), injuries: *injuries })
                .collect(),
            keeps_playing: keeps_playing
                .map(|(uid, name, retires)| PackageKeep { uid: *uid, name: name.clone(), retires: *retires })
                .collect(),
            missing_count: part.missing.len(),
            missing: part.missing.iter().take(PREVIEW_ROWS).cloned().collect(),
            skipped_count: part.skipped.len(),
            skipped: part.skipped.iter().take(PREVIEW_ROWS).cloned().collect(),
            closed: part.closed.clone(),
            left: part.left.clone(),
        }
    }
}

/// How many of each kind of thing `plan` changes something of.
fn affected(plan: &PackagePlan) -> HashMap<Entity, usize> {
    let values = plan.parts.iter().flat_map(|part| &part.planned).map(|change| (change.target.entity, change.uid));
    let players = plan.parts.iter().flat_map(|part| {
        let healed = part.heals.iter().map(|(uid, ..)| *uid);
        healed.chain(part.keeps_playing.iter().map(|(uid, ..)| *uid)).map(|uid| (Entity::Player, uid))
    });
    let rules = plan.parts.iter().flat_map(|part| &part.rules).map(|rule| (Entity::Competition, rule.competition));
    let mut kinds: HashMap<Entity, HashSet<u32>> = HashMap::new();
    for (entity, uid) in values.chain(players).chain(rules) {
        kinds.entry(entity).or_default().insert(uid);
    }
    kinds.into_iter().map(|(kind, uids)| (kind, uids.len())).collect()
}

/// A package made from changes in the log, and how many of them are not in it.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct MadePackage {
    package: Package,
    /// The ones that are no value and no squad rule: moves, names, clauses, ...
    left: usize,
    /// How many of the people in it the game made in this career, whom no other career has.
    newgens: usize,
}

impl Connection {
    /// What a package is worked out for: the save as the lists have it.
    fn save_lists(&self) -> SaveLists<'_> {
        let checked = self.session.profile.as_ref().is_some_and(|profile| profile.squad_rules);
        SaveLists {
            players: &self.players,
            staff: &self.staff,
            clubs: &self.clubs,
            nationals: self.nationals.as_ref().ok(),
            own_clubs: &self.human_clubs,
            rules: self.rules.as_deref().filter(|_| checked),
        }
    }

    /// A package without a name of what the changes `ids` wrote: for each value the newest of them, and for each squad
    /// rule. Refused where none of them is one or the other.
    fn package_of(&self, ids: &[usize]) -> Result<MadePackage, Failure> {
        let mut picked: Vec<&LoggedChange> = self.log.iter().filter(|logged| ids.contains(&logged.id)).collect();
        picked.sort_by_key(|logged| logged.id);
        let (mut each, mut rules): (Vec<EachPart>, Vec<RulePart>) = (Vec::new(), Vec::new());
        let mut left = 0;
        for logged in picked {
            if let Some(rule) = self.rule_part(logged) {
                add_rule(&mut rules, rule);
                continue;
            }
            let change = &logged.change;
            let plain =
                if logged.earlier { logged.recall.is_none() && logged.undo.is_none() } else { logged.undo.is_none() };
            let field = self.session.field(change.entity, &change.field).ok();
            // A number a team-mate may wear elsewhere, and an address of this save.
            let shared = field.is_some_and(|field| field.kind != Kind::Pointer && field.key != "contract.squad_number");
            if !plain || !shared || change.entity == Entity::Competition {
                left += 1;
                continue;
            }
            let place = each.iter().position(|part| part.entity == change.entity).unwrap_or_else(|| {
                each.push(EachPart { entity: change.entity, each: Vec::new() });
                each.len() - 1
            });
            let part = &mut each[place].each;
            let one = part.iter().position(|one| one.uid == change.uid).unwrap_or_else(|| {
                let born = self.born_before(change.entity, change.uid);
                part.push(One { uid: change.uid, name: logged.name.clone(), born, values: BTreeMap::new() });
                part.len() - 1
            });
            part[one].values.insert(change.field.clone(), change.new);
        }
        let people = each.iter().filter(|part| part.entity == Entity::Player).flat_map(|part| &part.each);
        let newgens =
            people.filter(|one| self.players.get(one.uid).is_some_and(|p| p.made_by_game == Some(true))).count();
        let mut parts: Vec<Part> = rules.into_iter().map(Part::Rule).collect();
        parts.extend(each.into_iter().map(Part::Each));
        if parts.is_empty() {
            let message = "None of these changes can be in a package: it holds values and squad rules.";
            return Err(Failure::new("package.nothing", message));
        }
        let package = Package { name: String::new(), about: String::new(), parts };
        package.check(|entity| self.session.fields(entity))?;
        Ok(MadePackage { package, left, newgens })
    }

    /// The part of a package that sets the squad rule `logged` changed to what it was changed to; none for a change of
    /// anything else.
    fn rule_part(&self, logged: &LoggedChange) -> Option<RulePart> {
        let note = logged.rule.as_ref()?;
        let named = |uid: u32, name: &str| NamedThing { uid, name: name.to_owned() };
        // A change logged by an earlier version names the division without its UID: found by its name, where the rules
        // are read.
        let known = |name: &str| {
            let found = self.rules.iter().flatten().find(|rules| rules.competition.name == name);
            found.map(|rules| rules.competition.uid)
        };
        let teams_from = match (&note.condition_competition, note.condition_uid) {
            (name, Some(uid)) => Some(named(uid, name.as_deref().unwrap_or_default())),
            (Some(name), None) => Some(named(known(name)?, name)),
            (None, None) => None,
        };
        let value = i32::try_from(logged.change.new).ok()?;
        Some(RulePart {
            competition: named(logged.change.uid, &logged.name),
            rule: note.kind_name.clone().unwrap_or_else(|| format!("kind{}", note.kind)),
            at_most: (note.compare < 0).then_some(value),
            at_least: (note.compare >= 0).then_some(value),
            condition: note.condition.clone(),
            teams_from,
            season: Some(note.season),
        })
    }

    /// The day the person `uid` was born on before the editor changed it, as another save has it; none for a club, and
    /// where it is not known.
    fn born_before(&self, entity: Entity, uid: u32) -> Option<i64> {
        let now = match entity {
            Entity::Player => self.players.get(uid)?.date_of_birth,
            Entity::Staff => self.staff.get(uid)?.date_of_birth,
            _ => None,
        };
        let changed = self.log.iter().find(|logged| {
            let change = &logged.change;
            logged.undone_at.is_none() && (change.entity, change.uid) == (entity, uid) && change.field == DATE_OF_BIRTH
        });
        changed.map(|logged| logged.change.old).or(now.map(FmDate::to_number))
    }

    /// Works out `package` for this save, from the values the game holds now.
    pub(crate) fn plan_for_save(&self, package: &Package) -> Result<PackagePlan, Failure> {
        package.check(|entity| self.session.fields(entity))?;
        let mut plan = self.session.plan_package(package, &self.save_lists())?;
        for part in &mut plan.parts {
            if let Some(entity) = part.planned.first().map(|change| change.target.entity) {
                self.plan_within_limits(entity, &mut part.planned)?;
            }
        }
        Ok(plan)
    }

    /// Works out `package` for this save (see `plan_for_save`), and keeps the plan for `apply_package`.
    pub(crate) fn preview_package(&mut self, package: &Package) -> Result<PackagePreview, Failure> {
        let plan = self.plan_for_save(package)?;
        let preview = PackagePreview::of(self.fresh_id(), &plan);
        self.package = Some(PendingPackage { id: preview.id, name: package.name.clone(), plan });
        Ok(preview)
    }

    /// Writes the changes of `plan`, each only while the game still holds what it was planned from, and logs them as one
    /// batch written by `origin`.
    pub(crate) fn write_package(
        &mut self,
        path: Option<&std::path::Path>,
        plan: PackagePlan,
        origin: Origin,
    ) -> MassReport {
        let batch = self.fresh_id();
        let mut report = MassReport { batch, applied: 0, failed: Vec::new() };
        self.origin = Some(origin);
        // The game's own lists first, as `apply_template` does.
        for part in &plan.parts {
            let steps = part.heals.iter().map(|(uid, ..)| (*uid, true, false));
            for (uid, heal, keep) in steps.chain(part.keeps_playing.iter().map(|(uid, ..)| (*uid, false, true))) {
                let (done, mut refused) = self.change_lists(uid, heal, keep, batch);
                report.applied += done;
                report.failed.append(&mut refused);
            }
        }
        for part in plan.parts {
            for rule in part.rules {
                let input = RuleInput {
                    season: rule.season,
                    rule: rule.rule,
                    kind: rule.kind,
                    from: rule.old,
                    value: rule.new,
                };
                match self.set_competition_rules(path, rule.competition, &[input], Some(batch)) {
                    Ok(done) => report.applied += done.len(),
                    Err(error) => report.failed.push(MassFailure {
                        uid: rule.competition,
                        name: rule.name,
                        field: rule_key(rule.season, rule.kind_name, rule.kind),
                        error,
                    }),
                }
            }
            if let Some(entity) = part.planned.first().map(|change| change.target.entity) {
                let mut written = self.write_planned(entity, part.planned, batch);
                report.applied += written.applied;
                report.failed.append(&mut written.failed);
            }
        }
        self.origin = None;
        report
    }
}

/// The field a change of a squad rule is logged under (see `rule_field`).
fn rule_key(season: Season, name: Option<String>, kind: u16) -> String {
    let season = if season == Season::Next { "next" } else { "current" };
    format!("rule.{season}.{}", name.unwrap_or_else(|| format!("kind{kind}")))
}

/// Adds `rule` to `rules`, in place of an earlier one on the same rule. One that is the same in the other season's list
/// makes it one for both.
fn add_rule(rules: &mut Vec<RulePart>, rule: RulePart) {
    let about = |part: &RulePart| {
        let teams_from = part.teams_from.as_ref().map(|division| division.uid);
        (part.competition.uid, part.rule.clone(), part.condition.clone(), teams_from, part.at_most.is_some())
    };
    let same = |held: &&mut RulePart| about(held) == about(&rule);
    match rules.iter_mut().filter(same).find(|held| held.season == rule.season) {
        Some(held) => *held = rule,
        None => rules.push(rule),
    }
    // Both seasons' to the same count.
    let mut place = 0;
    while place < rules.len() {
        let twin = rules.iter().skip(place + 1).position(|other| {
            let part = &rules[place];
            let count = (part.at_most, part.at_least) == (other.at_most, other.at_least);
            about(part) == about(other) && count && part.season != other.season
        });
        if let Some(twin) = twin {
            rules.remove(place + 1 + twin);
            rules[place].season = None;
        }
        place += 1;
    }
}

/// `package` with a name and words about itself that a line of text holds.
fn tidy(mut package: Package) -> Result<Package, Failure> {
    let name = clean_name(&package.name);
    package.name = name.ok_or_else(|| Failure::new("package.name", "A package needs a name."))?;
    package.about = tidy_about(&package.about);
    Ok(package)
}

fn tidy_about(about: &str) -> String {
    let words: Vec<&str> =
        about.split(|c: char| c.is_whitespace() || c.is_control()).filter(|w| !w.is_empty()).collect();
    words.join(" ").chars().take(LONGEST_ABOUT).collect()
}

fn kept(folders: &DataFolders) -> Result<NamedList<Package>, Failure> {
    NamedList::read(folders.packages.as_deref(), |_| None)
}

/// The package called `name` among those kept.
fn kept_package(folders: &DataFolders, name: &str) -> Result<Package, Failure> {
    let found = kept(folders)?.all().into_iter().find(|package| package.name == name);
    found.ok_or_else(|| Failure::new("package.none", format!("No package called {name}.")).with("name", name))
}

/// The packages kept, in the order they were saved.
#[tauri::command(async)]
pub(crate) fn packages(folders: State<'_, DataFolders>) -> Result<Vec<Package>, Failure> {
    Ok(kept(&folders)?.all())
}

/// Keeps `package`, as an edit of the one called `instead_of` or as a new one, once each of its parts does something the
/// editor does; the packages as they are then.
#[tauri::command(async)]
pub(crate) fn keep_package(
    state: State<'_, AppState>,
    folders: State<'_, DataFolders>,
    package: Package,
    instead_of: Option<String>,
) -> Result<Vec<Package>, Failure> {
    let guard = state.lock()?;
    let connection = guard.as_ref().ok_or_else(not_connected)?;
    let package = tidy(package)?;
    package.check(|entity| connection.session.fields(entity))?;
    let mut list = kept(&folders)?;
    list.change(package, instead_of.as_deref())?;
    list.write(folders.packages.as_deref())?;
    Ok(list.all())
}

/// Deletes the package called `name`; the packages as they are then.
#[tauri::command(async)]
pub(crate) fn delete_package(folders: State<'_, DataFolders>, name: String) -> Result<Vec<Package>, Failure> {
    let mut list = kept(&folders)?;
    list.delete(&name);
    list.write(folders.packages.as_deref())?;
    Ok(list.all())
}

/// The package called `name` as the text to share it as.
#[tauri::command(async)]
pub(crate) fn package_text(folders: State<'_, DataFolders>, name: String) -> Result<String, Failure> {
    Ok(kept_package(&folders, &name)?.to_text())
}

/// Writes the package called `name` to a file of its own in the exports folder, to share.
#[tauri::command(async)]
pub(crate) fn export_package(
    folders: State<'_, DataFolders>,
    exports: State<'_, ExportsFolder>,
    name: String,
) -> Result<ExportReport, Failure> {
    let package = kept_package(&folders, &name)?;
    let folder = exports.0.clone();
    let folder = folder.ok_or_else(|| Failure::new("export.noFolder", "There is no folder to export to."))?;
    let failed = |err: std::io::Error| export_failure(&folder, err);
    std::fs::create_dir_all(&folder).map_err(failed)?;
    let (path, mut file) = new_export_file(&folder, &file_stem("package", &name), None, "json").map_err(failed)?;
    std::io::Write::write_all(&mut file, package.to_text().as_bytes()).map_err(failed)?;
    let file = path.file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default();
    Ok(ExportReport { path, file, folder, count: package.parts.len(), skipped: 0 })
}

/// The package in `text`, a file or a message someone shared, checked as `keep_package` checks one. Nothing is kept yet:
/// the window shows it first.
#[tauri::command(async)]
pub(crate) fn read_package(state: State<'_, AppState>, text: String) -> Result<Package, Failure> {
    let guard = state.lock()?;
    let connection = guard.as_ref().ok_or_else(not_connected)?;
    let mut package = Package::from_text(&text)?;
    // One without a name gets one in the window.
    package.name = clean_name(&package.name).unwrap_or_default();
    package.about = tidy_about(&package.about);
    package.check(|entity| connection.session.fields(entity))?;
    Ok(package)
}

/// The scenarios there are and what each asks for, in the order to offer them.
#[tauri::command(async)]
pub(crate) fn scenarios() -> &'static [ScenarioAsks] {
    fmlibre_core::scenarios()
}

/// The package a scenario is with its choices made, without a name.
#[tauri::command(async)]
pub(crate) fn order_scenario(order: ScenarioOrder) -> Result<Package, Failure> {
    Ok(order.package()?)
}

/// The nations and leagues a package can be for, each by name, and those of the club the user manages.
#[derive(Serialize)]
pub(crate) struct PackagePlaces {
    nations: Vec<NamedThing>,
    leagues: Vec<LeaguePlace>,
    nation: Option<u32>,
    league: Option<u32>,
}

#[derive(Serialize)]
struct LeaguePlace {
    uid: u32,
    name: String,
    /// The nation it is played in, where its clubs say one.
    nation: Option<String>,
}

/// Where a package can be for: every nation that has a club, and every league one plays in.
#[tauri::command(async)]
pub(crate) fn package_places(state: State<'_, AppState>) -> Result<PackagePlaces, Failure> {
    let guard = state.lock()?;
    let connection = guard.as_ref().ok_or_else(not_connected)?;
    let (mut nations, mut leagues) = (BTreeMap::new(), BTreeMap::new());
    for club in connection.clubs.iter() {
        if let (Some(uid), Some(nation)) = (club.nation_uid, &club.nation) {
            nations.entry(uid).or_insert_with(|| NamedThing { uid, name: nation.clone() });
        }
        if let (Some(uid), Some(league)) = (club.league_uid, &club.league) {
            let nation = club.league_nation.clone();
            leagues.entry(uid).or_insert_with(|| LeaguePlace { uid, name: league.clone(), nation });
        }
    }
    let own = connection.human_clubs.first().and_then(|&uid| connection.clubs.get(uid));
    let mut places = PackagePlaces {
        nations: nations.into_values().collect(),
        leagues: leagues.into_values().collect(),
        nation: own.and_then(|club| club.nation_uid),
        league: own.and_then(|club| club.league_uid),
    };
    places.nations.sort_by_cached_key(|nation| nation.name.to_lowercase());
    places.leagues.sort_by_cached_key(|league| (league.nation.clone(), league.name.to_lowercase()));
    Ok(places)
}

/// A competition that limits foreign players.
#[derive(Serialize)]
pub(crate) struct LimitedCompetition {
    uid: u32,
    name: String,
    nation: Option<String>,
}

/// The competitions being played that limit foreign players in a way the editor can change, this season or the next, by
/// nation and level; none where the editor changes no squad rules in this game.
#[tauri::command]
pub(crate) async fn limited_competitions(app: tauri::AppHandle) -> Result<Vec<LimitedCompetition>, Failure> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        read_rules(&state)?;
        let guard = state.lock()?;
        let connection = guard.as_ref().ok_or_else(not_connected)?;
        let limits = |season: Season, rules: &fmlibre_core::CompetitionRules| {
            let list = rules.rules(season).unwrap_or_default();
            list.iter().any(|rule| rule.limits_foreigners() && rule.editable())
        };
        let rules = connection.save_lists().rules.unwrap_or_default().iter();
        let mut found: Vec<_> =
            rules.filter(|rules| limits(Season::Current, rules) || limits(Season::Next, rules)).collect();
        // A cup says no level: after its nation's divisions.
        found.sort_by_key(|rules| {
            let competition = &rules.competition;
            (competition.nation.clone(), rules.level.unwrap_or(i32::MAX), competition.name.to_lowercase())
        });
        let listed = found.into_iter().map(|rules| LimitedCompetition {
            uid: rules.competition.uid,
            name: rules.competition.name.clone(),
            nation: rules.competition.nation.clone(),
        });
        Ok(listed.collect())
    })
    .await?
}

/// Has the competitions' squad rules read, beside the connection, where they are not read yet or were read in another
/// season (see `competition_rules`). What cannot be read is left as it is: the editor changes no squad rules then.
pub(crate) fn read_rules(state: &AppState) -> Result<(), Failure> {
    let mut failed = None;
    state.read_beside(
        |connection| connection.wants_rules().then_some(()),
        |session, ()| match session.checked_squad_rules() {
            Ok(found) => Some(found),
            Err(RuleReadError::Memory(err)) => {
                failed = Some(err.into());
                None
            }
            Err(RuleReadError::Unavailable(_)) => None,
        },
        |connection, found| connection.rules = Some(found),
    );
    failed.map_or(Ok(()), Err)
}

/// A package without a name of what the changes `ids` wrote (see `Connection::package_of`).
#[tauri::command(async)]
pub(crate) fn package_of_changes(state: State<'_, AppState>, ids: Vec<usize>) -> Result<MadePackage, Failure> {
    let guard = state.lock()?;
    guard.as_ref().ok_or_else(not_connected)?.package_of(&ids)
}

/// Works out `package` for the save the game has loaded, from the values it holds now. Nothing is written; the plan
/// waits for `apply_package` with the preview's id. Reads the squad rules first where a part is about them, off the
/// window's thread, as that takes a few seconds the first time.
#[tauri::command]
pub(crate) async fn plan_package(app: tauri::AppHandle, package: Package) -> Result<PackagePreview, Failure> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        if package.has_rules() {
            read_rules(&state)?;
        }
        let mut guard = state.lock()?;
        guard.as_mut().ok_or_else(not_connected)?.preview_package(&package)
    })
    .await?
}

/// Writes the package previewed as `id`, exactly as it was shown, as one batch that `undo_batch` takes back.
#[tauri::command(async)]
pub(crate) fn apply_package(
    state: State<'_, AppState>,
    file: State<'_, FrozenFile>,
    id: u32,
) -> Result<MassReport, Failure> {
    let mut guard = state.lock()?;
    let connection = guard.as_mut().ok_or_else(not_connected)?;
    let pending = match connection.package.take() {
        Some(pending) if pending.id == id => pending,
        other => {
            connection.package = other;
            return Err(Failure::new("package.outOfDate", "This preview is out of date. Preview the package again."));
        }
    };
    let origin = Origin { kind: OriginKind::Package, name: pending.name, run: None, passing: false };
    Ok(connection.write_package(file.0.as_deref(), pending.plan, origin))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rule(rule: &str, value: i32, season: Season) -> RulePart {
        RulePart {
            competition: NamedThing { uid: 1, name: "League".to_owned() },
            rule: rule.to_owned(),
            at_most: Some(value),
            at_least: None,
            condition: None,
            teams_from: None,
            season: Some(season),
        }
    }

    #[test]
    fn the_newest_change_of_a_rule_counts_and_both_seasons_alike_are_one() {
        let mut rules = Vec::new();
        add_rule(&mut rules, rule("foreign", 10, Season::Current));
        add_rule(&mut rules, rule("size", 30, Season::Current));
        add_rule(&mut rules, rule("foreign", 99, Season::Next));
        assert_eq!(rules.len(), 3);
        add_rule(&mut rules, rule("foreign", 99, Season::Current));
        let made: Vec<(&str, Option<i32>, Option<Season>)> =
            rules.iter().map(|part| (part.rule.as_str(), part.at_most, part.season)).collect();
        assert_eq!(made, [("foreign", Some(99), None), ("size", Some(30), Some(Season::Current))]);
    }

    #[test]
    fn a_package_s_words_are_one_line_and_not_too_long() {
        let package =
            |name: &str, about: &str| Package { name: name.to_owned(), about: about.to_owned(), parts: Vec::new() };
        let tidied = tidy(package("  An open\tleague ", "No limit.\n\n  Healthier   clubs.")).expect("a name");
        assert_eq!((tidied.name.as_str(), tidied.about.as_str()), ("An openleague", "No limit. Healthier clubs."));
        assert_eq!(tidy(package(" ", "")).expect_err("refused").code, "package.name");
        assert_eq!(tidy(package("x", &"y".repeat(900))).expect("a name").about.len(), LONGEST_ABOUT);
    }
}
