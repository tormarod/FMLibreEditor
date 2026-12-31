// What the form of an automation holds and what it stands for, the ready-made ones to start from, and the words of an
// automation (see `AutomationsDialog`). No React here: the form only draws it.

import { currency, toShown } from "./currency";
import { dateFromNumber, isoFromNumber, numberFromDate, numberFromIso, plusDays, shownValue } from "./editing";
import { describeError, formatDate } from "./format";
import { automationText as text, editText, packageText, squadText } from "./labels";
import { AGE_RANGE, judgeRow } from "./massDraft";
import { firstOf, partTitle } from "./packageWords";
import { recipeName, templateLine } from "./templateWords";
import type {
  Automation,
  AutomationDraft,
  AutomationJob,
  AutomationRun,
  AutomationStep,
  AutomationWhen,
  EditEntity,
  EditField,
  FmDate,
  PackageGroupPart,
  PackagePlaces,
  Template,
  Whom,
} from "./types";
import { placeOfWhom, whomOf, type Place } from "./WhomPicker";

export type JobKind = AutomationJob["do"];

/** The jobs the form offers, in order. */
export const JOBS: readonly JobKind[] = ["team", "keep", "money", "template", "contracts", "unfreeze"];

/** What can be done for the team, in order; a boost on match days alone. */
export const STEPS: readonly AutomationStep[] = [
  "refresh",
  "heal",
  "liftBans",
  "inspire",
  "maxCohesion",
  "maxTactics",
  "boost",
];

/** The amounts of a club that money goes to. */
export const MONEY_FIELDS = ["finance.balance", "finance.transfer_budget", "finance.total_wage_budget"] as const;

/** The months ahead it can look at contracts: `MOST_MONTHS` in automations.rs. */
export const MONTHS_RANGE = { min: 1, max: 24 };

/** The most a name holds. */
export const NAME_LENGTH = 50;

/** What the select of the days holds: a day of the week is "weekday0" for Monday to "weekday6". */
export type WhenKey = "day" | "season" | "match" | "date" | `weekday${number}`;
export const WEEKDAYS: readonly WhenKey[] = [0, 1, 2, 3, 4, 5, 6].map((day): WhenKey => `weekday${day}`);

/** A template or a recipe that is picked: its key in the select, and what it does. */
export interface PickedTemplate {
  key: string;
  template: Template;
}

/** What the form holds, as typed. What another job asks for stays, for when that is picked again. */
export interface AutomationForm {
  /** The number of the automation that is changed; none for a new one. */
  id?: number;
  /** Empty while it goes by what it does (see `suggestedName`). */
  name: string;
  when: WhenKey;
  /** The one day, as a date input holds it. */
  date: string;
  job: JobKind;
  steps: readonly AutomationStep[];
  field: string;
  limit: "atLeast" | "atMost";
  value: string;
  /** Empty for any age. */
  toAge: string;
  moneyField: string;
  amount: string;
  template: PickedTemplate | null;
  months: string;
  place: Place;
}

type Fields = ReadonlyMap<string, EditField>;
export type Tables = ReadonlyMap<EditEntity, Fields>;
const NO_FIELDS: Fields = new Map();

/** Whether whom it is for is the user's to pick: the team is the user's own, and what is frozen is the career's. */
export const picksWhom = (job: JobKind) => job !== "team" && job !== "unfreeze";

const MY_CLUB: Place = { kind: "myClubs", uid: null };

/** A form with everything at what a new automation starts from; `today` is the game's day. */
export function blankForm(today: FmDate | null): AutomationForm {
  return {
    name: "",
    when: "weekday0",
    date: today ? isoFromNumber(numberFromDate(plusDays(today, 30))) : "",
    job: "team",
    steps: ["refresh"],
    field: "personality.professionalism",
    limit: "atLeast",
    value: "12",
    toAge: "",
    moneyField: "finance.transfer_budget",
    // Ten million, in round numbers of the currency on show.
    amount: String(currency === "GBP" ? 10_000_000 : roundAmount(toShown(10_000_000))),
    template: null,
    months: "6",
    place: MY_CLUB,
  };
}

/** `amount` with its first digit alone. */
function roundAmount(amount: number): number {
  const size = 10 ** Math.floor(Math.log10(Math.max(1, amount)));
  return Math.round(amount / size) * size;
}

/** The ready-made ones, in the order they are listed. */
export const STARTERS = ["mondays", "season", "professional", "match", "contracts", "unfreeze"] as const;
export type Starter = (typeof STARTERS)[number];

export function starterForm(starter: Starter, today: FmDate | null): AutomationForm {
  const form = { ...blankForm(today), name: text.starterNames[starter] };
  switch (starter) {
    case "mondays":
      return form;
    case "season":
      return { ...form, when: "season", job: "money" };
    case "professional":
      return { ...form, when: "day", job: "keep", toAge: "17" };
    case "match":
      return { ...form, when: "match", steps: ["refresh", "inspire"] };
    case "contracts":
      return { ...form, when: "day", job: "contracts" };
    case "unfreeze":
      return { ...form, when: "date", job: "unfreeze" };
  }
}

/** The form filled with `automation`, to change it. */
export function formOf(automation: Automation, tables: Tables, today: FmDate | null): AutomationForm {
  const { id, name, when, job, whom } = automation;
  const form: AutomationForm = {
    ...blankForm(today),
    id,
    name,
    when: when.on === "weekday" ? `weekday${when.day}` : when.on,
    job: job.do,
    // One that asks for no place starts from the user's club, should it be made another kind.
    place: picksWhom(job.do) ? placeOfWhom(whom ?? {}) : MY_CLUB,
  };
  if (when.on === "date") {
    form.date = isoFromNumber(numberFromDate(when.date));
  }
  switch (job.do) {
    case "team":
      return { ...form, steps: job.steps };
    case "keep": {
      const { field, limit, value, toAge } = job;
      const known = tables.get("player")?.get(field);
      // Money is kept in pounds, and typed in the currency on show.
      const shown = known?.kind === "i32" || known?.kind === "pence" ? shownValue(known, value) : value;
      return { ...form, field, limit, value: String(shown), toAge: toAge === undefined ? "" : String(toAge) };
    }
    case "money":
      return { ...form, moneyField: job.field, amount: String(toShown(job.amount)) };
    case "template": {
      const key = job.recipe === undefined ? `t:${job.template.name}` : `r:${job.recipe}`;
      return { ...form, template: { key, template: job.template } };
    }
    case "contracts":
      return { ...form, months: String(job.months) };
    case "unfreeze":
      return form;
  }
}

/** The boxes a number is typed in. */
export type Box = "value" | "toAge" | "amount" | "months";

/** Why a form cannot be kept yet, null where something is still to be filled in, and the box that is wrong. */
interface Unready {
  message: string | null;
  at?: Box;
}

/** What a form stands for. */
export type Judged = { draft: AutomationDraft } | Unready;

/** The whole number that is typed in the box `at`, from `min` to `max`. */
function judgeNumber(typed: string, at: Box, { min, max }: { min: number; max: number }): number | Unready {
  const value = Number(typed);
  if (typed.trim() === "") {
    return { message: null };
  }
  return Number.isInteger(value) && value >= min && value <= max ? value : { message: editText.invalid(min, max), at };
}

function judgeWhen({ when, date }: AutomationForm): AutomationWhen | null {
  if (when === "date") {
    const day = dateFromNumber(numberFromIso(date) ?? 0);
    return day && { on: "date", date: day };
  }
  return when === "day" || when === "season" || when === "match"
    ? { on: when }
    : { on: "weekday", day: Number(when.slice("weekday".length)) };
}

/** The steps the form has for the days it runs on: a boost only on match days. */
export const stepsOf = ({ steps, when }: Pick<AutomationForm, "steps" | "when">): AutomationStep[] =>
  STEPS.filter((step) => steps.includes(step) && (step !== "boost" || when === "match"));

function judgeJob(form: AutomationForm, tables: Tables): AutomationJob | Unready {
  switch (form.job) {
    case "team": {
      const steps = stepsOf(form);
      return steps.length > 0 ? { do: "team", steps } : { message: null };
    }
    case "keep": {
      const field = tables.get("player")?.get(form.field);
      const judged = field && judgeRow(field, form.limit, form.value);
      if (!judged?.ok) {
        return { message: judged?.message ?? null, at: "value" };
      }
      const age = form.toAge.trim() === "" ? undefined : judgeNumber(form.toAge, "toAge", AGE_RANGE);
      if (typeof age === "object") {
        return age;
      }
      const value = "atLeast" in judged.change ? judged.change.atLeast : (judged.change as { atMost: number }).atMost;
      return { do: "keep", field: form.field, limit: form.limit, value, ...(age !== undefined && { toAge: age }) };
    }
    case "money": {
      const field = tables.get("club")?.get(form.moneyField);
      const judged = field && judgeRow(field, "add", form.amount);
      if (!judged?.ok) {
        return { message: judged?.message ?? null, at: "amount" };
      }
      const { add: amount } = judged.change as { add: number };
      return amount > 0
        ? { do: "money", field: form.moneyField, amount }
        : { message: text.moreThanNothing, at: "amount" };
    }
    case "template": {
      if (form.template === null) {
        return { message: null };
      }
      const { key, template } = form.template;
      return { do: "template", template, ...(key.startsWith("r:") && { recipe: key.slice(2) }) };
    }
    case "contracts": {
      const months = judgeNumber(form.months, "months", MONTHS_RANGE);
      return typeof months === "object" ? months : { do: "contracts", months };
    }
    case "unfreeze":
      return { do: "unfreeze" };
  }
}

/** The automation the form stands for, under the name typed or the one it suggests; `places` once they are read. */
export function judgeForm(form: AutomationForm, tables: Tables, places: PackagePlaces | null): Judged {
  const when = judgeWhen(form);
  const job = judgeJob(form, tables);
  if (!("do" in job)) {
    return job;
  }
  const whom = picksWhom(form.job) ? whomOf(form.place, places) : {};
  if (when === null || whom === null) {
    return { message: null };
  }
  const said = { when, job, ...(Object.keys(whom).length > 0 && { whom }) };
  const name = form.name.trim() || suggestedName(said, tables);
  return { draft: { ...(form.id !== undefined && { id: form.id }), name, ...said } };
}

// Words ---------------------------------------------------------------------------------------------------------------

/** What a step for the team is called: as the button of a squad that does it. */
export function stepName(step: AutomationStep): string {
  switch (step) {
    case "refresh":
      return squadText.refreshAll;
    case "heal":
      return squadText.healAll(0);
    case "liftBans":
      return squadText.liftAll(0);
    case "inspire":
      return squadText.inspireAll;
    case "maxCohesion":
      return squadText.maxCohesion;
    case "maxTactics":
      return squadText.maxTactics;
    case "boost":
      return squadText.boost;
  }
}

/** What it does, for the hover of its box. */
export function stepTitle(step: AutomationStep): string {
  switch (step) {
    case "refresh":
      return squadText.refreshAllTitle;
    case "heal":
      return squadText.healAllTitle;
    case "liftBans":
      return squadText.liftAllTitle;
    case "inspire":
      return squadText.inspireAllTitle;
    case "maxCohesion":
      return squadText.maxCohesionTitle;
    case "maxTactics":
      return squadText.maxTacticsTitle;
    case "boost":
      return squadText.boostTitle;
  }
}

export function whenText(when: AutomationWhen): string {
  switch (when.on) {
    case "weekday":
      return text.weekdays[when.day] ?? "";
    case "date":
      return text.onDate(formatDate(when.date));
    default:
      return text.whens[when.on];
  }
}

/** The changes a job makes of values, as a part of a package; null for one that is not about values. */
export function partOf({ job, whom }: Pick<AutomationDraft, "job" | "whom">): PackageGroupPart | null {
  const among: Whom = whom ?? {};
  switch (job.do) {
    case "keep":
      return {
        among,
        entity: "player",
        ...(job.toAge !== undefined && { only: [{ field: "age", atMost: job.toAge }] }),
        steps: [{ field: job.field, ...(job.limit === "atLeast" ? { atLeast: job.value } : { atMost: job.value }) }],
      };
    case "money":
      return { among, entity: "club", steps: [{ field: job.field, add: job.amount }] };
    case "template":
      return { ...job.template, among };
    default:
      return null;
  }
}

/** What an automation is, but for its name. */
type Said = Pick<AutomationDraft, "when" | "job" | "whom">;

/** What an automation does, in a few words. */
function jobText(draft: Pick<Said, "job" | "whom">, tables: Tables): string {
  const { job } = draft;
  switch (job.do) {
    case "team":
      return job.steps.map(stepName).join(", ");
    case "template":
      return job.recipe === undefined ? job.template.name : recipeName(job.recipe);
    case "contracts":
      return text.endingWithin(job.months);
    case "unfreeze":
      return text.jobs.unfreeze;
    default: {
      const part = partOf(draft);
      return part === null ? "" : templateLine(part, tables.get(part.entity) ?? NO_FIELDS);
    }
  }
}

/** Whom it is for: "Players · my club", "First team"; nothing for what is about no one. */
function whomText(draft: Pick<Said, "job" | "whom">): string | null {
  switch (draft.job.do) {
    case "team":
      return squadText.teams.first;
    case "unfreeze":
      return null;
    default:
      return partTitle(partOf(draft) ?? { among: draft.whom, entity: "player", steps: [] });
  }
}

/** "Every Monday · Refresh all · First team". */
export const automationLine = (draft: Said, tables: Tables): string =>
  [whenText(draft.when), jobText(draft, tables), whomText(draft)].filter(Boolean).join(" · ");

/** The name one gets unless another is typed: what it does, and when. */
export const suggestedName = (draft: Said, tables: Tables): string =>
  `${jobText(draft, tables)} · ${whenText(draft.when)}`.slice(0, NAME_LENGTH);

/** When one that is on runs next. */
export function nextText({ next, over, when }: Pick<Automation, "next" | "over" | "when">): string {
  if (over) {
    return text.over;
  }
  if (next !== undefined) {
    return formatDate(next);
  }
  // Its day went by while it was off, or the game has not said when its next one is.
  return when.on === "date" ? describeError({ code: "automation.past", params: {}, message: "" }) : text.unknown;
}

/** What a run came to: "54 changes", "3 contracts running out"; why it did nothing, or that there was nothing to do. */
export function runText({ changed, count, failed, refusal }: AutomationRun): string {
  const parts = [
    changed > 0 && packageText.changes(changed),
    count > 0 && text.told(count),
    failed > 0 && text.failed(failed),
  ].filter((part) => part !== false);
  if (changed === 0 && refusal !== undefined) {
    parts.push(describeError(refusal));
  }
  return parts.length > 0 ? parts.join(" · ") : text.nothingToDo;
}

/** The first few whose contracts a run told of, with the day each ends: "Ali Kaya (30 Jun 2034) and 4 more". */
export function endingText({ players, count }: Pick<AutomationRun, "players" | "count">): string {
  const names = (players ?? []).map(({ name, amount }) => `${name} (${formatDate(dateFromNumber(amount))})`);
  // The list has only the first of them.
  return firstOf([...names, ...Array<string>(Math.max(0, count - names.length)).fill("")]);
}
