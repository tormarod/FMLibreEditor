// What a logged change says, worded for the Changes view: the value before and the value written as shown, what it
// came to where those say little, the notes under them, and how long it stays. The rows of the list and the export of
// the log both read it, so that the file holds what the list shows.

import { clauseLine } from "./ClauseList";
import { recordNotes, recordSides } from "./clubRecordText";
import { valueText } from "./editDraft";
import { dateFromNumber, shownValue } from "./editing";
import { formatDate, formatDateRange, formatIsoLocal, formatMoney, formatNumber, formatWage } from "./format";
import {
  changesText as text,
  competitionsText,
  editText,
  leaguePrizesText,
  fieldLabel,
  jobLabel,
  peopleText,
  profileText,
  staffStyleText,
  swapNote,
  substitutionRuleText,
  teamLabel,
  wageWithPeriod,
} from "./labels";
import { bondText, languageText } from "./PeopleGroup";
import { promiseText } from "./PromiseList";
import { limitWord } from "./squadRules";
import { ruleLabel } from "./TiesGroup";
import { clauseLines } from "./transferClauses";
import type { ChangeExportRow, Clause, EditField, LoggedChange, Revision } from "./types";

/** What the Changes view says of one change. */
export interface ChangeWords {
  /** What the change came to where its values say little ("Healed 2 injuries"); null where they say it all. */
  summary: string | null;
  /** The value before and the value written, as shown: "17" and "20", "Arsenal" and "Chelsea". */
  from: string;
  to: string;
  /** What is said under it: the other player of a swap, a fee, the team of a captaincy. */
  notes: string[];
}

/** One side of a change to a player's tie: the nation or club, and a training's rule; "None" for no tie. */
function tieEnd(end: { name: string; rule: number | null } | null): string {
  if (end === null) {
    return profileText.none;
  }
  return end.rule === null ? end.name : `${end.name} · ${ruleLabel(end.rule)}`;
}

/** One side of a change to a contract clause: its name, what it depends on and its amount; "None" for no clause. */
function clauseEnd(clause: Clause | null): string {
  return clause === null ? profileText.none : clauseLine(clause);
}

/**
 * What a captaincy says under its values: the team, unless it is the first one, and when the two captains swapped, who
 * holds the other role now. The log knows the team only by its place in the club's list, so it is named by that.
 */
function captaincyNotes({ captaincy, field }: LoggedChange): string[] {
  if (!captaincy) {
    return [];
  }
  const notes: string[] = [];
  if (captaincy.team !== 0) {
    notes.push(teamLabel({ index: captaincy.team, kind: captaincy.kind, ageLimit: captaincy.ageLimit }));
  }
  if (captaincy.swapped) {
    notes.push(swapNote(field === "captain" ? "captain" : "viceCaptain", captaincy.from));
  }
  return notes;
}

/** What a term of a move agreed was and is, written out: "Fee: £40,000,000 → £35,000,000". */
function revisionLine({ term, old, new: now }: Revision): string {
  const shown = (value: number | undefined): string => {
    if (value === undefined) {
      return profileText.none;
    }
    return term === "fee"
      ? formatMoney(value)
      : term === "wage"
        ? wageWithPeriod(formatWage(value))
        : formatDate(dateFromNumber(value));
  };
  return term === "clauses" ? text.revisedTerms.clauses : text.revised(text.revisedTerms[term], shown(old), shown(now));
}

/** What a change to a move agreed for a later day says: that it is off, or what changed, and the clauses as they are now. */
function revisedNotes(moved: NonNullable<LoggedChange["moved"]>): string[] {
  const { revised, arranged } = moved;
  const day = arranged === undefined ? "" : formatDate(dateFromNumber(arranged));
  if (revised === undefined || revised === "calledOff") {
    return [text.calledOff(day)];
  }
  return [text.changedMove(day), ...revised.changed.map(revisionLine), ...clauseLines(moved)];
}

/** What is said under a change's values: a swap, a release made to make room, a fee, an option taken away, a captaincy's team. */
function notesOf(change: LoggedChange): string[] {
  const { moved, recall } = change;
  if (moved?.revised !== undefined) {
    return revisedNotes(moved);
  }
  const notes: string[] = [];
  if (moved?.with !== undefined) {
    notes.push(text.swappedWith(moved.with));
  }
  if (moved?.released !== undefined) {
    notes.push(text.released(moved.released));
  }
  notes.push(...(moved?.permits ?? []).map(text.workPermit), ...(moved?.noPermit ?? []).map(text.noWorkPermit));
  if (moved?.fee !== undefined) {
    notes.push(text.fee(formatMoney(moved.fee)));
  }
  if (moved !== undefined) {
    notes.push(...clauseLines(moved));
  }
  if (moved?.arranged !== undefined) {
    const day = formatDate(dateFromNumber(moved.arranged));
    notes.push(
      moved.loanUntil === undefined
        ? text.arranged(day)
        : text.arrangedLoan(day, formatDate(dateFromNumber(moved.loanUntil))),
    );
  }
  if (recall !== undefined) {
    notes.push(text.optionRemoved(formatMoney(recall.optionFee)));
  }
  return [...notes, ...captaincyNotes(change)];
}

/** The two sides of a change to what someone likes, speaks or was promised, by the field it is logged as a change of. */
function personSides(
  { field, old, new: now }: LoggedChange,
  { reason }: NonNullable<LoggedChange["person"]>,
): { from: string; to: string } {
  const { promises } = peopleText;
  switch (field) {
    case "bond.club":
    case "bond.person": {
      const kind = field === "bond.club" ? "club" : "person";
      return { from: bondText(kind, old, undefined), to: bondText(kind, now, reason) };
    }
    case "language":
      return { from: languageText(old), to: languageText(now) };
    case "knowledge":
      return { from: levelText(old), to: levelText(now) };
    case "promise.until":
      return { from: formatDate(dateFromNumber(old)), to: formatDate(dateFromNumber(now)) };
    case "promise.kept":
      return { from: promiseState(old), to: promises.kept };
    default:
      // A promise taken away.
      return { from: promiseState(old - 1), to: profileText.none };
  }
}

/** How far a promise was before a change, by the number the change has for it. */
function promiseState(state: number): string {
  const { open, kept, broken } = peopleText.promises;
  return [open, kept, broken][state] ?? open;
}

/** How much someone tends to do something or knows of a nation, on one side of a change: 0 for not at all. */
const levelText = (level: number): string => (level === 0 ? profileText.none : formatNumber(level));

/** What such a change is about: the club, the person, the language or the nation, or what the promise is about. */
function personNotes(field: string, { name, about }: NonNullable<LoggedChange["person"]>): string[] {
  if (field === "knowledge") {
    return name === null ? [] : [about === "women" ? staffStyleText.womenOf(name) : name];
  }
  return about !== undefined ? [promiseText(about, name)] : name !== null ? [name] : [];
}

/**
 * The words of `change`; `field` is its entry in the field table, to turn stored values into shown ones and to tell a
 * date or an amount of money from a plain number (none when the table lacks it, or has not been read yet).
 *
 * A move to another club is logged with the clubs' UIDs as its values: their names say more (a release has no new
 * club: he became a free agent), and so do the players' for a captaincy. A heal is logged as a change of his injuries
 * from how many he had to none, and lifting his bans as one of his bans: "Healed 2 injuries" says it better than
 * "2 → 0". Keeping him from retiring is logged with the date he was to retire on, which it names. No club is a free
 * agent's for a player, and unemployed for a member of staff.
 */
export function changeWords(change: LoggedChange, field: EditField | undefined): ChangeWords {
  const notes = notesOf(change);
  const sides = (from: string, to: string): ChangeWords => ({ summary: null, from, to, notes });
  const noClub = change.entity === "staff" ? profileText.unemployed : profileText.freeAgent;
  const unknownObject = change.field === "nation" ? editText.unknownNation : editText.unknownCity;
  const shown = (stored: number) => (field ? shownValue(field, stored) : stored);

  if (change.substitutes) {
    const { from, to } = change.substitutes;
    const before = from ? substitutionRuleText(from) :
      change.old < 0 ? competitionsText.substitutesMixed : competitionsText.substitutesUnavailable;
    return sides(before, to ? substitutionRuleText(to) : competitionsText.substitutesUnavailable);
  }
  if (change.moved) {
    return sides(change.moved.from ?? noClub, change.moved.to ?? noClub);
  }
  if (change.captaincy) {
    return sides(change.captaincy.from ?? profileText.none, change.captaincy.to);
  }
  if (change.tie) {
    return sides(tieEnd(change.tie.from), tieEnd(change.tie.to));
  }
  if (change.clause) {
    return sides(clauseEnd(change.clause.from), clauseEnd(change.clause.to));
  }
  if (change.stadium) {
    return sides(change.stadium.from, change.stadium.to);
  }
  if (change.personName) {
    return sides(change.personName.from ?? profileText.none, change.personName.to ?? profileText.none);
  }
  if (change.prize) {
    // Logged in pounds, with the league it was set for, for every club in it.
    const league = leaguePrizesText.changedIn(change.prize.league, change.prize.settings);
    return { ...sides(formatMoney(change.old), formatMoney(change.new)), notes: [...notes, league] };
  }
  if (change.rule) {
    // Logged as counts of players, with what the rule limits and for whom.
    const { compare, condition, conditionCompetition, nation, shared, held } = change.rule;
    const about = [limitWord(compare)];
    if (held) {
      about.push(competitionsText.heldTag);
    }
    if (condition === "tfrd") {
      about.push(conditionCompetition ? competitionsText.teamsFrom(conditionCompetition) : competitionsText.teamsFromUnknown);
    } else if (condition !== null) {
      about.push(competitionsText.condition(condition));
    }
    if (nation !== null) {
      about.push(nation);
    }
    if (shared > 0) {
      about.push(competitionsText.alsoFor(shared));
    }
    return { ...sides(formatNumber(change.old), formatNumber(change.new)), notes: [...notes, about.join(" · ")] };
  }
  if (change.registration) {
    // Logged as 0 and 1: on a list or off it, and whose.
    const { club, competitions } = change.registration;
    const on = (value: number) => (value === 0 ? text.notRegistered : text.registered);
    return { ...sides(on(change.old), on(change.new)), notes: [...notes, [club, competitions.join(", ")].join(" · ")] };
  }
  if (change.window) {
    // Logged as the day it opens: its days say more, with which window it is and how long the days hold.
    const { freeAgents, from, to, later, nation } = change.window;
    const days = ({ opens, closes }: { opens: number | null; closes: number | null }) =>
      opens === null || closes === null
        ? competitionsText.windows.unknown
        : formatDateRange(dateFromNumber(opens), dateFromNumber(closes));
    const about = [
      competitionsText.windows.kinds[freeAgents ? "freeAgents" : "transfers"],
      nation,
      later ? competitionsText.windows.later : null,
    ].filter((part) => part !== null);
    return { ...sides(days(from), days(to)), notes: [...notes, about.join(" · ")] };
  }
  if (change.record) {
    return { ...recordSides(change.record), notes: [...notes, ...recordNotes(change.record)], summary: null };
  }
  if (change.person) {
    const about = personNotes(change.field, change.person);
    return { ...personSides(change, change.person), notes: [...notes, ...about], summary: null };
  }
  if (change.field.startsWith("tendency.")) {
    return sides(levelText(change.old), levelText(change.new));
  }
  if (change.objects) {
    return sides(change.objects.from ?? unknownObject, change.objects.to ?? unknownObject);
  }
  switch (change.field) {
    case "injuries":
      return { ...sides(formatNumber(change.old), formatNumber(change.new)), summary: text.healed(change.old) };
    case "bans":
      return { ...sides(formatNumber(change.old), formatNumber(change.new)), summary: text.lifted(change.old) };
    case "recurring_injuries":
      return { ...sides(formatNumber(change.old), formatNumber(change.new)), summary: text.recurringRemoved(change.old) };
    case "retirement": {
      const day = (value: number) => (value === 0 ? null : formatDate(dateFromNumber(value)));
      return {
        ...sides(day(change.old) ?? profileText.none, day(change.new) ?? profileText.none),
        summary: text.keptPlaying(day(change.old)),
      };
    }
    case "contract.job":
      return sides(jobLabel(change.old), jobLabel(change.new));
    case "international.retired": {
      const word = (value: number) => (value === 1 ? editText.yes : editText.no);
      return sides(word(change.old), word(change.new));
    }
    default:
      return sides(valueText(field, shown(change.old)), valueText(field, shown(change.new)));
  }
}

/** `change` as a row of the export of the log: the values as stored, and the texts as the list shows them. */
export function exportRow(change: LoggedChange, field: EditField | undefined): ChangeExportRow {
  const words = changeWords(change, field);
  return {
    time: formatIsoLocal(change.at),
    name: change.name,
    uid: change.uid,
    entity: change.entity,
    field: change.field,
    fieldLabel: fieldLabel(change.entity, change.field),
    old: change.old,
    new: change.new,
    oldShown: words.from,
    newShown: words.to,
    // The user's note first, then what the list says under the values.
    notes: [...(change.note ? [change.note] : []), ...words.notes].join(" | "),
    batch: change.batch,
    undoneAt: change.undoneAt === null ? null : formatIsoLocal(change.undoneAt),
    earlier: change.earlier,
    inGame: change.inGame,
  };
}

/** How long a change stays: in the save once the game saves, until the next season is set up, or while the app is open. */
export type Lasting = "save" | "season" | "open";

/**
 * How long `change` stays. Prize money, a competition's substitutions and a transfer window's days for this season alone
 * are the season's: the game sets the next season up from its own. A stadium's name and a squad rule the editor holds are put back by the game when it loads the save,
 * and written again by the app while it is connected. The rest is in the save once the game saves.
 */
export function lasting(change: LoggedChange): Lasting {
  if (change.field === "stadium.name" || change.rule?.held === true) {
    return "open";
  }
  if (change.prize || change.substitutes || change.window?.later === false) {
    return "season";
  }
  return "save";
}
