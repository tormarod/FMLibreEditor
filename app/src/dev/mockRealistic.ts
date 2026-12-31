// The realistic career mode in the fixture game: the rules, the reports of the scouts, and the report of what was
// changed. An answer is covered as it leaves the mock, so that the fixtures themselves stay whole.
//
// `?realistic=on` starts with the mode on, as it is switched on the first time; `?realistic=potential`, `hidden`,
// `ranges` and `scouts` pick some of its rules (`?realistic=potential,ranges`), and beside them `open` closes no change
// and `shut` closes them all.
// `?realistic=nomanager` is a save with no manager, and `?noscouts` a game whose scouts' reports are not read.

import type {
  ChangeGroup,
  FmDate,
  LoggedChange,
  Moment,
  PlayerProgress,
  PlayerSummary,
  RealisticGroup,
  RealisticRules,
  RealisticView,
  ScoutsBound,
  ScoutsView,
  WatchNotice,
} from "../types";

const asked = new URLSearchParams(window.location.search);
const picked = (asked.get("realistic") ?? "").split(",").filter(Boolean);
const readsReports = !asked.has("noscouts");
const hasManager = !picked.includes("nomanager");

const HIDDEN = ["consistency", "dirtiness", "important_matches", "injury_proneness", "versatility"];
const GROUPS: readonly ChangeGroup[] = ["abilities", "fitness", "contracts", "clubs", "competitions", "personal"];
const BAND = 20;

function startRules(): RealisticRules {
  const all = !picked.some((name) => ["potential", "hidden", "ranges", "scouts"].includes(name));
  const rule = (name: string) => all || picked.includes(name);
  return {
    on: picked.length > 0 && hasManager,
    hidePotential: rule("potential"),
    hideHidden: rule("hidden"),
    ranges: rule("ranges"),
    scoutedOnly: rule("scouts"),
    closed: picked.includes("open") ? [] : picked.includes("shut") ? [...GROUPS] : ["abilities"],
  };
}

let rules = startRules();
let since: Moment | null = null;
let loosened = 0;
let lastLoosened: Moment | null = null;

/** The rules as the lists go by them: what only the scouts can tell is not asked where their reports are not read. */
export const rulesNow = (): RealisticRules => ({ ...rules, scoutedOnly: rules.scoutedOnly && readsReports });

export const readsScouts = readsReports;

const closes = (group: ChangeGroup) => {
  const now = rulesNow();
  return now.on && (now.closed.includes(group) || (group === "abilities" && now.scoutedOnly));
};

/** The fields of each group, by their first part (`ChangeGroup::of` in realistic.rs). */
const PARTS: Partial<Record<ChangeGroup, string>> = {
  abilities:
    "current_ability potential_ability attribute personality position trait tendency style formation set_piece manager " +
    "coaching_focus coaching_licence preferred_job knowledge",
  fitness: "condition match_sharpness jadedness morale injuries bans cohesion tactics captain vice_captain promise",
  contracts: "contract loan asking_price clause club registration permit unsackable job_interest",
  competitions: "rule substitutes window",
};

/** The group a change of `field` is of. */
export function groupOf(entity: string, field: string): ChangeGroup {
  if (/^contract\.(happiness|playing_time_happiness|unhappiness)$/.test(field)) {
    return "fitness";
  }
  const part = field.split(".")[0];
  const of = GROUPS.find((group) => PARTS[group]?.split(" ").includes(part));
  return of ?? (entity === "club" || entity === "nationalTeam" ? "clubs" : "personal");
}

/** Whether the user can change `field`: not one of a closed group, nor a hidden one. */
export function isShut(entity: string, field: string): boolean {
  const now = rulesNow();
  return (
    closes(groupOf(entity, field)) ||
    (now.on &&
      ((field === "potential_ability" && (now.hidePotential || now.ranges)) ||
        (field === "current_ability" && now.ranges) ||
        (now.hideHidden && (field.startsWith("personality.") || HIDDEN.includes(field.replace("attribute.", ""))))))
  );
}

// What the scouts say ----------------------------------------------------------------------------------------------

/** The scouts' reports, made up from what the players are: about half of those of other clubs have one. */
export function giveReports(players: PlayerSummary[], ownClubs: ReadonlySet<number>, today: FmDate): void {
  if (!readsReports) {
    return;
  }
  for (const player of players) {
    const draw = (player.uid * 2_654_435_761) % 97;
    if ((player.clubUid !== null && ownClubs.has(player.clubUid)) || draw % 2 === 0) {
      continue;
    }
    const knowledge = [35, 48, 65, 91, 100][draw % 5];
    const level = [2, 3, 4, 5, 5][draw % 5];
    const stars = (ability: number) => Math.max(1, Math.min(20, Math.round((ability - 75) / 5)));
    const about = (is: number, wide: number): [number, number] => [Math.max(1, is - wide), Math.min(20, is + wide)];
    const best = Math.max(player.currentAbility, player.potentialAbility);
    const recommendation = Math.max(12, Math.min(97, Math.round(best * 0.4 + (draw % 37) - 6)));
    player.scouted = {
      knowledge,
      level,
      recommendation,
      ability: about(stars(player.currentAbility), Math.max(0, 5 - level)),
      potential: about(stars(best), Math.max(0, 5 - level)),
      date: { ...today, day: 1 + (draw % Math.max(1, today.day)) },
    } satisfies ScoutsView;
  }
}

const isWellKnown = (player: PlayerSummary) => (player.scouted?.level ?? 0) >= 4;

/** The value of a column of the scouts': the least stars times 100 and the most, or their knowledge in percent. */
export function scoutsValue({ scouted }: PlayerSummary, id: string): number | null {
  if (scouted === undefined) {
    return null;
  }
  const stars = ([least, most]: [number, number]) => least * 100 + most;
  switch (id) {
    case "ability":
      return stars(scouted.ability);
    case "potential":
      return stars(scouted.potential);
    case "recommendation":
      return scouted.recommendation;
    case "knowledge":
      return scouted.knowledge;
    default:
      return null;
  }
}

/** Whether what the scouts say of a player keeps to `bound`: of one they say nothing of, nothing does. */
export const inScoutsBound = ({ scouted }: PlayerSummary, bound: ScoutsBound) =>
  scouted !== undefined &&
  scouted.recommendation >= (bound.recommendation ?? 0) &&
  scouted.ability[0] >= (bound.ability ?? 0) &&
  scouted.potential[0] >= (bound.potential ?? 0);

// What is shown ----------------------------------------------------------------------------------------------------

/** What the report counts of a change. */
type LoggedOne = Pick<LoggedChange, "entity" | "uid" | "field" | "at" | "undoneAt">;

/** What the rules need to know of the fixtures. */
export interface RealisticFixtures {
  players: PlayerSummary[];
  ownClubs: ReadonlySet<number>;
  today: FmDate | null;
  changes: readonly LoggedOne[];
  /** How often automations changed something, and how much is frozen now. */
  runs: number;
  held: number;
}

const knows = (f: RealisticFixtures, uid: number) => {
  const player = f.players.find((one) => one.uid === uid);
  return player === undefined || (player.clubUid !== null && f.ownClubs.has(player.clubUid)) || isWellKnown(player);
};

/** The players whose attributes the user is shown. */
export function shownPlayers(f: RealisticFixtures): PlayerSummary[] {
  const { on, scoutedOnly } = rulesNow();
  return on && scoutedOnly ? f.players.filter(({ uid }) => knows(f, uid)) : f.players;
}

/** Whether the user is shown the attribute `key` of the player `uid`. */
export function showsAttribute(f: RealisticFixtures, uid: number, key: string): boolean {
  const { on, scoutedOnly, hideHidden } = rulesNow();
  return !on || ((!scoutedOnly || knows(f, uid)) && !(hideHidden && HIDDEN.includes(key)));
}

const banded = (ability: number) =>
  ability <= 0 ? 0 : Math.max(1, Math.floor(Math.min(199, ability) / BAND) * BAND);

type Row = Record<string, unknown>;

/** Covers one player or member of staff, his row or his whole profile. */
function coverPerson(f: RealisticFixtures, row: Row): void {
  const now = rulesNow();
  const isPlayer = "positions" in row || f.players.some(({ uid }) => uid === row.uid);
  const known = !now.scoutedOnly || !isPlayer || knows(f, Number(row.uid));
  const show = (value: unknown) => (typeof value !== "number" || !known ? 0 : now.ranges ? banded(value) : value);
  row.currentAbility = show(row.currentAbility);
  if ("potentialAbility" in row) {
    row.potentialAbility = now.hidePotential ? 0 : show(row.potentialAbility);
  }
  if (isPlayer && typeof row.attributes === "object" && row.attributes !== null) {
    const shown = Object.entries(row.attributes).filter(([key]) => known && !(now.hideHidden && HIDDEN.includes(key)));
    row.attributes = Object.fromEntries(shown);
    row.traits = known ? row.traits : [];
  }
  if ("personality" in row && (now.hideHidden || !known)) {
    row.personality = {};
  }
}

/** The notices the user is told, with the potentials of new players covered. */
function coverNotices(notices: WatchNotice[]): WatchNotice[] {
  const { hidePotential, ranges, scoutedOnly } = rulesNow();
  const isTold = ({ kind }: WatchNotice) =>
    kind === "newgens" ? !hidePotential && !scoutedOnly : kind !== "grew" || !ranges;
  const seen = (potential: number) => (hidePotential ? 0 : ranges ? banded(potential) : potential);
  return notices.filter(isTold).map((notice) =>
    notice.kind === "youth" || notice.kind === "newgens"
      ? { ...notice, players: notice.players.map((player) => ({ ...player, amount: seen(player.amount) })) }
      : notice,
  );
}

function coverAll(f: RealisticFixtures, value: unknown): void {
  if (Array.isArray(value)) {
    value.forEach((one) => coverAll(f, one));
  } else if (typeof value === "object" && value !== null) {
    const row = value as Row;
    if (typeof row.uid === "number" && typeof row.currentAbility === "number") {
      coverPerson(f, row);
    }
    // What one in a watch list gained since: of one whose ability is not shown as it is, nothing.
    if ("gainedLately" in row && shownOf(f, [Number(row.uid)]).length === 0) {
      Object.assign(row, { gained: null, gainedLately: null });
    }
    if (Array.isArray(row.notices)) {
      row.notices = coverNotices(row.notices as WatchNotice[]);
      row.unread = (row.notices as WatchNotice[]).filter(({ read }) => !read).length;
    }
    Object.values(row).forEach((one) => coverAll(f, one));
  }
}

/** The players of `uids` whose ability the user is shown as it is. */
export const shownOf = (f: RealisticFixtures, uids: number[]) => {
  const now = rulesNow();
  return !now.on ? uids : now.ranges ? [] : uids.filter((uid) => !now.scoutedOnly || knows(f, uid));
};

const covers = () => {
  const now = rulesNow();
  return now.on && (now.hidePotential || now.hideHidden || now.ranges || now.scoutedOnly);
};

/** `answer` as the user sees it: every player and member of staff in it covered as the rules say. */
export function covered<T>(f: RealisticFixtures, answer: T): T {
  if (!covers() || typeof answer !== "object" || answer === null) {
    return answer;
  }
  const seen = structuredClone(answer);
  coverAll(f, seen);
  return seen;
}

/** How a player developed, without what is not shown of him now. */
export function coveredProgress(f: RealisticFixtures, uid: number, progress: PlayerProgress): PlayerProgress {
  if (!covers()) {
    return progress;
  }
  const now = rulesNow();
  const shows = (field: string) => {
    if (field === "value") {
      return true;
    }
    if (now.scoutedOnly && !knows(f, uid)) {
      return false;
    }
    if (/ability|development/.test(field)) {
      return !now.ranges && !(now.hidePotential && field === "potential_ability");
    }
    return !(now.hideHidden && HIDDEN.includes(field));
  };
  return { ...progress, series: Object.fromEntries(Object.entries(progress.series).filter(([field]) => shows(field))) };
}

// The commands -----------------------------------------------------------------------------------------------------

/** What foretells how players develop, which the mode does not say while it hides what that is worked out from. */
const FORECASTS = ["wonderkids", "prospects", "player_future", "youth_quality"];

const failure = (code: string, params: Record<string, string>, message: string) => ({ code, params, message });

function counted(changes: readonly LoggedOne[]): RealisticGroup[] {
  return GROUPS.flatMap((group) => {
    const of = changes.filter((change) => groupOf(change.entity, change.field) === group);
    const held = of.filter(({ undoneAt }) => undoneAt === null);
    const last = held.reduce<number | null>((latest, { at }) => Math.max(latest ?? 0, at), null);
    const subjects = new Set(held.map(({ entity, uid }) => `${entity}:${uid}`)).size;
    const count = { changes: held.length, undone: of.length - held.length, subjects, last, cleared: 0 };
    return of.length === 0 ? [] : [{ group, ...count }];
  });
}

/** What `command` answers, where it is one of the mode's, or one the mode refuses; otherwise nothing. */
export function realisticCommand(
  f: RealisticFixtures,
  command: string,
  args?: Record<string, unknown>,
): RealisticView | undefined {
  const now = rulesNow();
  const moment: Moment = { at: Date.now(), day: f.today };
  if (FORECASTS.includes(command) && now.on && (now.hidePotential || now.hideHidden || now.ranges)) {
    throw failure("realistic.noForecast", {}, "The realistic career hides what a forecast is made from.");
  }
  if (command === "set_realistic") {
    if (!hasManager) {
      throw failure("career.none", {}, "This save has no human manager.");
    }
    const next = args?.rules as RealisticRules;
    const shown = (["hidePotential", "hideHidden", "ranges", "scoutedOnly"] as const).some(
      (one) => rules[one] && !next[one],
    );
    const opened = rules.closed.some((group) => !next.closed.includes(group));
    if (rules.on && (!next.on || opened || shown)) {
      loosened += 1;
      lastLoosened = moment;
    }
    rules = structuredClone(next);
  } else if (command !== "realistic_career") {
    return undefined;
  }
  since ??= rules.on ? moment : null;
  return {
    rules: structuredClone(rules),
    kept: hasManager,
    scouts: readsReports ? f.players.filter(isWellKnown).length : null,
    since,
    loosened,
    lastLoosened,
    groups: counted(f.changes),
    runs: f.runs,
    held: f.held,
  };
}
