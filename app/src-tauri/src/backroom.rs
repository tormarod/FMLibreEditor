//! What a member of staff tends to do and which nations he knows, a player readied for a job in coaching, and the best
//! staff a club can have for its wages (see `fmlibre_core`'s `tendencies.rs`, `knowledge.rs` and `backroom.rs`): what
//! the window reads and changes of them.

use fmlibre_core::{
    BACKROOM_JOBS, BackroomPlan, BackroomRequest, ClubSummary, Entity, KnowledgeSet, MoveError, MoveTerms, StaffChange,
    StaffPlan, Tendency, TendencySet, usual_places,
};
use serde::{Deserialize, Serialize};
use tauri::State;

use crate::people::PersonNote;
use crate::{
    AppState, Connection, Failure, FieldEdit, LoggedChange, MassFailure, MassReport, Undo, not_connected, not_found,
    scouting_buyer,
};

/// The most someone wants to do a job once he retires, and the best coaching licence there is.
const KEENEST: i64 = 20;
const BEST_LICENCE: i64 = 1;

/// The rating a position is played well from, for who is a goalkeeper.
const NATURAL: u8 = 15;

/// What Best staff starts from.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Backroom {
    /// The jobs a team is made of, in the order to show them.
    jobs: Vec<BackroomJob>,
    /// What the club pays those of its first team in these jobs a week, pounds.
    wages: i64,
    /// What the club can still add to its wages a week, pounds; none where its finances cannot be read.
    wage_room: Option<i64>,
}

/// A job of the team: how many to look for to begin with, and the most a club has.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct BackroomJob {
    job: u8,
    count: u8,
    most: u8,
}

/// A place of the team that changes: who leaves it, and who takes it for what wage a week (one who has a club keeps the
/// wage of his contract).
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct BackroomChange {
    job: u8,
    leaves: Option<u32>,
    joins: Option<u32>,
    wage: Option<i64>,
}

impl Connection {
    /// Logs how much a member of staff tends to do something, as a change of his `tendency.<code>` from one value to the
    /// other (0 for no word on it).
    fn log_tendency(&mut self, done: TendencySet) -> LoggedChange {
        let change = (i64::from(done.before), i64::from(done.after));
        let field = format!("tendency.{}", done.id);
        self.log_person(&done.member, &field, change, None, None, Undo::Tendency(done))
    }

    /// Logs how well a member of staff knows a nation, as a change of his `knowledge` from one level to the other (0 for
    /// nothing).
    fn log_knowledge(&mut self, done: KnowledgeSet) -> LoggedChange {
        let level = |level: Option<u8>| i64::from(level.unwrap_or(0));
        let change = (level(done.before), level(done.after));
        let (member, note) = (done.member, PersonNote::nation(done.nation.name.clone(), done.women));
        self.log_person(&member, "knowledge", change, Some(note), None, Undo::Knowledge(done))
    }

    /// Works out how the member of staff `uid` joins `club` as `job`: signed for `wage` when he has no club, moved on
    /// his contract when he has. Refused where he works elsewhere by now, or for another wage than the team was put
    /// together with.
    fn plan_joining(&self, uid: u32, club: &ClubSummary, job: u8, wage: Option<i64>) -> Result<StaffPlan, MoveError> {
        let member = self.staff.get(uid).ok_or(MoveError::Moved { uid })?;
        let Some(from) = member.club_uid else {
            return self.session.plan_staff_signing(member, club, job, MoveTerms { wage, expires: None });
        };
        let plan = self.session.plan_staff_move(member, club, Some(job))?;
        let paid = self.session.field(Entity::Staff, "contract.wage");
        let paid = paid.and_then(|field| self.session.read_field(&member.target(), &field)).ok();
        if plan.from_club != from || (wage.is_some() && wage != paid) {
            return Err(MoveError::Moved { uid });
        }
        Ok(plan)
    }

    /// Releases the member of staff `uid` of `club`: refused where he works elsewhere by now.
    fn release_from(&self, uid: u32, club: &ClubSummary) -> Result<StaffChange, MoveError> {
        let member = self.staff.get(uid).ok_or(MoveError::Moved { uid })?;
        let plan = self.session.plan_staff_release(member)?;
        if plan.from_club != club.uid {
            return Err(MoveError::Moved { uid });
        }
        self.session.apply_staff_plan(&plan)
    }

    /// Makes one change of the team of `club` and logs it in `batch`: who leaves goes first, as some places hold one
    /// alone, and stays after all when the one to follow him cannot come. How many were moved, and who could not be, with
    /// why.
    fn change_backroom(
        &mut self,
        club: &ClubSummary,
        change: &BackroomChange,
        batch: u32,
    ) -> (usize, Option<(u32, MoveError)>) {
        let left = match change.leaves.map(|uid| self.release_from(uid, club).map_err(|err| (uid, err))).transpose() {
            Ok(left) => left,
            Err(refused) => return (0, Some(refused)),
        };
        let mut moved = 0;
        let joined = change.joins.map(|uid| {
            let plan = self.plan_joining(uid, club, change.job, change.wage);
            plan.and_then(|plan| Ok((self.session.apply_staff_plan(&plan)?, plan.contract))).map_err(|err| (uid, err))
        });
        if let Some(left) = left {
            // One who could not be taken back has left, and is in the log for it.
            if !matches!(joined, Some(Err(_))) || self.session.undo_staff_change(&left).is_err() {
                self.log_staff(left, None, Some(batch));
                moved += 1;
            }
        }
        match joined {
            None => (moved, None),
            Some(Ok((joined, contract))) => {
                self.log_staff(joined, contract, Some(batch));
                (moved + 1, None)
            }
            Some(Err(refused)) => (moved, Some(refused)),
        }
    }
}

/// Has the member of staff `uid` tend to do what `tendency` names as much as it says, 0 for no word on it. Logged and
/// undone like any change.
#[tauri::command(async)]
pub(crate) fn set_tendency(state: State<'_, AppState>, uid: u32, tendency: Tendency) -> Result<LoggedChange, Failure> {
    let mut guard = state.lock()?;
    let connection = guard.as_mut().ok_or_else(not_connected)?;
    let member = connection.staff.get(uid).ok_or_else(|| not_found(Entity::Staff, uid))?;
    let done = connection.session.set_tendency(member, tendency)?;
    Ok(connection.log_tendency(done))
}

/// Has the member of staff `uid` know the football of the nation `nation` as well as `level` says, 1 to 100, or not at
/// all: its women's or its men's, and with none for `women` the one he knows of others. Logged and undone like any
/// change.
#[tauri::command(async)]
pub(crate) fn set_nation_knowledge(
    state: State<'_, AppState>,
    uid: u32,
    nation: u32,
    women: Option<bool>,
    level: Option<u8>,
) -> Result<LoggedChange, Failure> {
    let mut guard = state.lock()?;
    let connection = guard.as_mut().ok_or_else(not_connected)?;
    let (member, _) = connection.target(Entity::Staff, uid)?;
    let nation = connection.nation(nation)?;
    let done = connection.session.set_nation_knowledge(&member, &nation, women, level)?;
    Ok(connection.log_knowledge(done))
}

/// Readies the player `uid` for a job in coaching once he retires: as keen as can be on managing and coaching, on
/// coaching goalkeepers too when he is one, and with the best coaching licence. Logged as one batch, which `undo_batch`
/// undoes; what the game holds already writes nothing.
#[tauri::command(async)]
pub(crate) fn prepare_for_coaching(state: State<'_, AppState>, uid: u32) -> Result<MassReport, Failure> {
    let mut guard = state.lock()?;
    let connection = guard.as_mut().ok_or_else(not_connected)?;
    let player = connection.players.get(uid).ok_or_else(|| not_found(Entity::Player, uid))?;
    let keeper = player.position_ratings.first().is_some_and(|&rating| rating >= NATURAL);
    let mut edits: Vec<FieldEdit> = ["manager", "assistant", "coach"]
        .into_iter()
        .chain(keeper.then_some("goalkeeping_coach"))
        .map(|job| FieldEdit { field: format!("job_interest.{job}"), value: KEENEST })
        .collect();
    edits.push(FieldEdit { field: "coaching_licence".to_owned(), value: BEST_LICENCE });
    let name = player.name.clone();
    let batch = connection.fresh_id();
    let report = connection.apply_edits(Entity::Player, uid, edits, Some(batch))?;
    let failed = report.failed.into_iter();
    let failed = failed.map(|failed| MassFailure { uid, name: name.clone(), field: failed.field, error: failed.error });
    Ok(MassReport { batch, applied: report.applied.len(), failed: failed.collect() })
}

/// What Best staff starts from for the club `club`: how many of each job to look for, as many as it has or as is usual
/// in its league, what it pays them, and what its wage budget has left. Only reads memory.
#[tauri::command(async)]
pub(crate) fn backroom(state: State<'_, AppState>, club: u32) -> Result<Backroom, Failure> {
    let guard = state.lock()?;
    let connection = guard.as_ref().ok_or_else(not_connected)?;
    let club = connection.clubs.get(club).ok_or_else(|| not_found(Entity::Club, club))?;
    let usual = usual_places(club, connection.staff.iter(), &connection.clubs);
    let job = |&(job, most)| BackroomJob { job, count: usual.get(&job).copied().unwrap_or(0), most };
    let own = connection.staff.iter().filter(|member| member.club_uid == Some(club.uid) && member.first_team);
    let placed = own.filter(|member| BACKROOM_JOBS.iter().any(|&(job, _)| member.job == Some(job)));
    Ok(Backroom {
        jobs: BACKROOM_JOBS.iter().map(job).collect(),
        wages: placed.filter_map(|member| member.wage).map(i64::from).sum(),
        wage_room: scouting_buyer(connection, club)?.wage_room(),
    })
}

/// The best staff the club `club` can have as `request` asks for them, place by place. Only reads memory, in a few
/// hundredths of a second.
#[tauri::command(async)]
pub(crate) fn plan_backroom(
    state: State<'_, AppState>,
    club: u32,
    request: BackroomRequest,
) -> Result<BackroomPlan, Failure> {
    let guard = state.lock()?;
    let connection = guard.as_ref().ok_or_else(not_connected)?;
    let club = connection.clubs.get(club).ok_or_else(|| not_found(Entity::Club, club))?;
    Ok(connection.session.best_staff(club, &connection.clubs, connection.staff.iter(), &request))
}

/// Makes the changes `changes` of `plan_backroom`'s team at the club `club`, one after another, each worked out from the
/// game as the one before left it. Logged as one batch, which `undo_batch` undoes, the last one first; a change that
/// fails leaves its place as it was, is reported, and the others go on.
#[tauri::command(async)]
pub(crate) fn build_backroom(
    state: State<'_, AppState>,
    club: u32,
    changes: Vec<BackroomChange>,
) -> Result<MassReport, Failure> {
    let mut guard = state.lock()?;
    let connection = guard.as_mut().ok_or_else(not_connected)?;
    let club = connection.clubs.get(club).ok_or_else(|| not_found(Entity::Club, club))?.clone();
    // Refused once, not once for every place.
    if let Some(lock) = connection.session.staff_lock() {
        return Err(MoveError::Locked(lock).into());
    }
    let batch = connection.fresh_id();
    let mut report = MassReport { batch, applied: 0, failed: Vec::new() };
    for change in &changes {
        let (moved, refused) = connection.change_backroom(&club, change, batch);
        report.applied += moved;
        if let Some((uid, err)) = refused {
            let name = connection.staff_name(uid);
            let error = connection.with_names(err.into());
            report.failed.push(MassFailure { uid, name, field: "club".to_owned(), error });
        }
    }
    Ok(report)
}
