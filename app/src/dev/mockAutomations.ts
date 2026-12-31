// The career's automations in the fixture game: three the user made, one of them off, with a history. They are kept,
// switched, run and worked out as the app does it, but none runs by itself as the game's days do not go by.
//
// `?automations=none` starts without any, `?automations=off` is a save with no manager of the user's,
// `?automations=file` one whose file is not known, and `?automations=news` runs one by itself a few seconds after
// connecting.

import type {
  Automation,
  AutomationDraft,
  AutomationJob,
  AutomationPlan,
  AutomationRun,
  AutomationStep,
  AutomationView,
  AutomationWhen,
  EndingContract,
  FmDate,
  Package,
  PackageGroupPart,
} from "../types";
import { applyPlan, included, planOf, type PackageFixtures } from "./mockPackages";

const asked = new URLSearchParams(window.location.search).get("automations");

/** What the automations are worked out over, and run with. */
export interface AutomationFixtures extends PackageFixtures {
  /** The game's day; null where it cannot be read. */
  today: FmDate | null;
  /** The next day the first team plays on. */
  nextMatch: FmDate | null;
  teamSize: number;
  frozen: number;
  /** Does `steps` for the first team under `batch`; answers with how much it changed. */
  forTeam: (steps: readonly AutomationStep[], batch: number) => number;
}

type Held = Omit<Automation, "next" | "over" | "written">;

/** The day of a run where the game's cannot be read. */
const NO_DAY: FmDate = { year: 2026, month: 7, day: 18 };
const DAY_MS = 86_400_000;
const LIMIT = 30;
const NAMED = 20;

let held: Held[] | null = null;
let revision = 1;
/** How often the window asked for news. */
let polls = 0;

const stamp = ({ year, month, day }: FmDate) => Date.UTC(year, month - 1, day);
const dateOf = (time: number): FmDate => {
  const date = new Date(time);
  return { year: date.getUTCFullYear(), month: date.getUTCMonth() + 1, day: date.getUTCDate() };
};
const after = (date: FmDate, days: number) => dateOf(stamp(date) + days * DAY_MS);
const number = ({ year, month, day }: FmDate) => year * 10_000 + month * 100 + day;
/** 0 for Monday to 6 for Sunday. */
const weekday = (date: FmDate) => (new Date(stamp(date)).getUTCDay() + 6) % 7;

function start(today: FmDate): Held[] {
  if (asked === "none" || asked === "off") {
    return [];
  }
  const run = (days: number, what: Partial<AutomationRun>): AutomationRun => ({
    date: after(today, -days),
    at: Date.now() - days * 600_000,
    changed: 0,
    failed: 0,
    count: 0,
    ...what,
  });
  return [
    {
      id: 1,
      name: "Fresh every Monday",
      on: asked !== "file",
      when: { on: "weekday", day: 0 },
      job: { do: "team", steps: ["refresh", "inspire"] },
      runs: [run(5, { changed: 71 }), run(12, { changed: 68 }), run(19, { changed: 74 })],
    },
    {
      id: 2,
      name: "Professional youngsters",
      on: asked !== "file",
      when: { on: "day" },
      job: { do: "keep", field: "personality.professionalism", limit: "atLeast", value: 12, toAge: 17 },
      whom: { myClubs: true },
      runs: [run(3, { changed: 1 })],
    },
    {
      id: 3,
      name: "Season budget",
      on: false,
      when: { on: "season" },
      job: { do: "money", field: "finance.transfer_budget", amount: 10_000_000 },
      whom: { myClubs: true },
      runs: [],
    },
  ];
}

/** How often an automation changed something. */
export const changedRuns = (today: FmDate) =>
  (held ?? start(today)).flatMap(({ runs }) => runs).filter(({ changed }) => changed > 0).length;

const isOver = ({ when, runs }: Pick<Held, "when" | "runs">) =>
  when.on === "date" && runs.some(({ date, gone }) => !gone && number(date) >= number(when.date));

/** The next day `when` is on: `today`, unless it has run on it. */
function nextDay(f: AutomationFixtures, when: AutomationWhen, ranToday: boolean): FmDate | undefined {
  if (f.today === null) {
    return undefined;
  }
  const from = after(f.today, ranToday ? 1 : 0);
  switch (when.on) {
    case "day":
      return from;
    case "weekday":
      return after(from, (when.day - weekday(from) + 7) % 7);
    case "season": {
      const first = { year: from.year, month: 7, day: 1 };
      return number(first) >= number(from) ? first : { ...first, year: from.year + 1 };
    }
    case "match":
      return f.nextMatch ?? undefined;
    case "date":
      return number(when.date) >= number(from) ? when.date : undefined;
  }
}

const ranOn = (f: AutomationFixtures, runs: readonly AutomationRun[]) =>
  f.today !== null && runs.some(({ date, gone }) => !gone && number(date) === number(f.today!));

function view(f: AutomationFixtures): AutomationView {
  held ??= start(f.today ?? NO_DAY);
  const automations = held.map((one): Automation => {
    const over = isOver(one);
    const written = one.runs.flatMap((run) => {
      const changes = f.changes.filter(({ origin }) => origin?.kind === "automation" && origin.run === run.at);
      const standing = changes.filter(({ undoneAt }) => undoneAt === null);
      const batch = changes[0]?.batch;
      return batch == null ? [] : [{ run: run.at, batch, standing: standing.length, undoable: standing.length }];
    });
    const next = one.on && !over ? nextDay(f, one.when, ranOn(f, one.runs)) : undefined;
    return { ...structuredClone(one), over, written, ...(next && { next }) };
  });
  return {
    automations,
    today: f.today,
    revision,
    kept: asked !== "off",
    club: f.humanClubs.size > 0,
    fileKnown: asked !== "file",
  };
}

/** What a job that is about values does, as a package. */
function packageOf({ name, job, whom }: Pick<AutomationDraft, "name" | "job" | "whom">): Package | null {
  const among = whom ?? {};
  const one = (part: Omit<PackageGroupPart, "among">): Package => ({ name, parts: [{ among, ...part }] });
  switch (job.do) {
    case "keep":
      return one({
        entity: "player",
        ...(job.toAge !== undefined && { only: [{ field: "age", atMost: job.toAge }] }),
        steps: [{ field: job.field, ...(job.limit === "atLeast" ? { atLeast: job.value } : { atMost: job.value }) }],
      });
    case "money":
      return one({ entity: "club", steps: [{ field: job.field, add: job.amount }] });
    case "template": {
      const { name: _, ...template } = job.template;
      return one(template);
    }
    default:
      return null;
  }
}

function ending(f: AutomationFixtures, job: AutomationJob, whom: AutomationDraft["whom"]): EndingContract[] {
  if (job.do !== "contracts" || f.today === null) {
    return [];
  }
  const uids = new Set(included(f, "player", whom ?? {}).map(({ uid }) => uid));
  const last = new Date(stamp(f.today));
  last.setUTCMonth(last.getUTCMonth() + job.months);
  return f.players
    .filter(({ uid, contractExpires }) => uids.has(uid) && contractExpires !== null && stamp(contractExpires) <= +last)
    .map(({ uid, name, contractExpires, club }) => ({
      uid,
      name,
      amount: number(contractExpires!),
      ...(club !== null && { club }),
    }))
    .sort((a, b) => a.amount - b.amount);
}

/** Refuses a draft as the core does (`AutomationDraft::check`). */
function check(f: AutomationFixtures, draft: AutomationDraft): void {
  if (draft.name.trim() === "") {
    throw f.failure("automation.noName", "Give the automation a name.");
  }
  if (draft.when.on === "date" && f.today !== null && number(draft.when.date) < number(f.today)) {
    throw f.failure("automation.past", "That day is over in the game.");
  }
  const { job } = draft;
  if (job.do === "team" && !job.steps.some((step) => step !== "boost" || draft.when.on === "match")) {
    throw f.failure("automation.noSteps", "Pick what the automation does.");
  }
}

function find(f: AutomationFixtures, id: number): Held {
  const found = held?.find((one) => one.id === id);
  if (found === undefined) {
    throw f.failure("automation.none", "There is no such automation.");
  }
  return found;
}

function keep(f: AutomationFixtures, draft: AutomationDraft): AutomationView {
  check(f, draft);
  const all = (held ??= []);
  if (draft.id !== undefined) {
    const { id, ...rest } = draft;
    Object.assign(find(f, id), { whom: undefined }, rest);
  } else {
    if (all.length >= LIMIT) {
      throw f.failure("automation.full", "Delete one first.", { limit: LIMIT });
    }
    all.push({ ...draft, id: Math.max(0, ...all.map(({ id }) => id)) + 1, on: true, runs: [] });
  }
  revision++;
  return view(f);
}

function plan(f: AutomationFixtures, draft: AutomationDraft): AutomationPlan {
  check(f, draft);
  const runs = held?.find(({ id }) => id === draft.id)?.runs ?? [];
  const next = nextDay(f, draft.when, ranOn(f, runs));
  const whole = packageOf(draft);
  const told = ending(f, draft.job, draft.whom);
  const counts: Partial<Record<AutomationJob["do"], number>> = {
    team: f.teamSize,
    contracts: told.length,
    unfreeze: f.frozen,
  };
  const count = counts[draft.job.do];
  return {
    ...(next && { next }),
    ...(whole && { changes: planOf(f, whole) }),
    ...(count !== undefined && { count }),
    players: told.slice(0, NAMED),
  };
}

function run(f: AutomationFixtures, id: number): AutomationRun {
  const automation = find(f, id);
  const { name, job, whom, runs } = automation;
  const at = Math.max(Date.now(), ...runs.map((one) => one.at + 1));
  const made: AutomationRun = { date: f.today ?? NO_DAY, at, changed: 0, failed: 0, count: 0 };
  const before = f.changes.length;
  const whole = packageOf(automation);
  if (whole !== null) {
    const report = applyPlan(f, planOf(f, whole).id);
    made.changed = report.applied;
    made.failed = report.failed.length;
  } else if (job.do === "team") {
    made.changed = f.forTeam(job.steps, f.nextBatch());
  } else if (job.do === "contracts") {
    const told = ending(f, job, whom);
    made.count = told.length;
    made.players = told.slice(0, NAMED);
  }
  for (const logged of f.changes.slice(before)) {
    logged.origin = { kind: "automation", name, run: at };
  }
  if (made.changed + made.count > 0 || automation.when.on === "date") {
    runs.unshift(made);
  }
  revision++;
  return made;
}

/** The answer to one of the automations' commands; undefined for any other command. */
export function automationCommand(f: AutomationFixtures, command: string, args?: Record<string, unknown>): unknown {
  switch (command) {
    case "automations":
      return view(f);
    case "automation_news": {
      view(f);
      if (asked === "news" && ++polls === 1) {
        run(f, 2);
      }
      return revision;
    }
    case "keep_automation":
      return keep(f, args?.draft as AutomationDraft);
    case "switch_automation":
      find(f, Number(args?.id)).on = Boolean(args?.on);
      revision++;
      return view(f);
    case "stop_automations":
      held?.forEach((one) => (one.on = false));
      revision++;
      return view(f);
    case "delete_automation":
      held = (held ?? []).filter(({ id }) => id !== Number(args?.id));
      revision++;
      return view(f);
    case "run_automation": {
      const made = run(f, Number(args?.id));
      return { run: made, view: view(f) };
    }
    case "plan_automation":
      return plan(f, args?.draft as AutomationDraft);
    default:
      return undefined;
  }
}
