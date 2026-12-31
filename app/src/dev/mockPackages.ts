// The scenarios and packages of the fixture game: the scenarios as the core orders them (scenarios.rs), two packages of
// the user's, and the plan and the write of one over the fixtures' own templates and squad rules. `?leagues=many` adds
// as many leagues to pick from as a real save has, and `?packages=none` starts without any of the user's.

import type {
  ClubSummary,
  CompetitionRules,
  EditEntity,
  EditField,
  ExportReport,
  Failure,
  FieldValues,
  LimitedCompetition,
  LoggedChange,
  MadePackage,
  MassReport,
  NamedThing,
  NationalTeamSummary,
  Package,
  PackageGroupPart,
  PackagePart,
  PackagePartPreview,
  PackagePlaces,
  PackagePreview,
  PackageRulePart,
  PlannedChange,
  PlannedRule,
  PlayerSummary,
  RuleInput,
  RuleSeason,
  ScenarioAsks,
  ScenarioOrder,
  SkippedField,
  SquadRule,
  StaffSummary,
  Template,
  Whom,
} from "../types";

const params = new URLSearchParams(window.location.search);

/** What a template comes to for one (see `workOut` in mock.ts). */
interface WorkedOut {
  unmet: unknown[];
  rows: PlannedChange[];
  skipped: SkippedField[];
  heals: number | null;
  keepsPlaying: { retires: PlayerSummary["contractExpires"] } | null;
}

/** What the packages are worked out over, and written with. */
export interface PackageFixtures {
  players: readonly PlayerSummary[];
  staff: readonly StaffSummary[];
  clubs: readonly ClubSummary[];
  nationals: readonly NationalTeamSummary[];
  competitions: readonly CompetitionRules[];
  humanClubs: ReadonlySet<number>;
  women: ReadonlySet<number>;
  changes: Omit<LoggedChange, "redoable">[];
  fieldTable: (entity: EditEntity) => EditField[];
  currentValues: (entity: EditEntity, uid: number) => FieldValues;
  workOut: (template: Template, uid: number, name: string) => WorkedOut;
  checkTemplate: (template: Template) => void;
  /** Writes one value and logs it; why not, where the game holds another by now. */
  write: (entity: EditEntity, change: PlannedChange, batch: number) => Failure | null;
  heal: (uid: number, batch: number) => void;
  keepPlaying: (uid: number, batch: number) => void;
  setRules: (competition: number, inputs: RuleInput[]) => { changes: { id: number }[] };
  nextBatch: () => number;
  failure: (code: string, message: string, params?: Record<string, string | number>) => Failure;
}

const SCENARIOS: ScenarioAsks[] = [
  { scenario: "openLeague", place: "competition", amount: null },
  {
    scenario: "healthyClubs",
    place: "nationOrLeague",
    amount: { kind: "money", least: 1_000_000, most: 1_000_000_000, usual: 25_000_000 },
  },
  {
    scenario: "equalBudgets",
    place: "anyClubs",
    amount: { kind: "money", least: 0, most: 1_000_000_000, usual: 25_000_000 },
  },
  { scenario: "youngStars", place: null, amount: { kind: "ability", least: 120, most: 200, usual: 170 } },
  { scenario: "lowerLeagueYouth", place: "nation", amount: { kind: "level", least: 2, most: 20, usual: 14 } },
  { scenario: "goldenGeneration", place: "nation", amount: { kind: "ability", least: 5, most: 60, usual: 20 } },
];

const FOREIGNERS = "foreigners";
const NO_LIMIT = 99;
const PREVIEW_ROWS = 200;
const PACKAGE_LIMIT = 50;

const TURKIYE: NamedThing = { uid: 1000, name: "Türkiye" };

const packageList: Package[] =
  params.get("packages") === "none"
    ? []
    : [
        {
          name: "Süper Lig, wide open",
          about: "No foreign limits, more money and better academies.",
          parts: [
            { competition: { uid: 130286, name: "Trendyol Süper Lig" }, rule: FOREIGNERS, atMost: NO_LIMIT },
            {
              among: { nations: [TURKIYE], division: "top" },
              entity: "club",
              steps: [
                { field: "finance.balance", atLeast: 50_000_000 },
                { field: "finance.transfer_budget", atLeast: 10_000_000 },
              ],
            },
            {
              among: { nations: [TURKIYE], division: "lower" },
              entity: "club",
              steps: [{ field: "facilities.youth_facilities", atLeast: 14 }],
            },
            {
              entity: "player",
              each: [
                { uid: 1_000_037, name: "Noah Novák", values: { potential_ability: 190, "personality.ambition": 18 } },
                { uid: 1_000_074, name: "Noah Çelik", values: { potential_ability: 185 } },
                { uid: 2_000_000_001, name: "Somebody Else", values: { potential_ability: 190 } },
              ],
            },
          ],
        },
        {
          name: "Academy boost",
          parts: [
            {
              among: {},
              entity: "player",
              only: [{ field: "age", atMost: 18 }],
              steps: [{ field: "potential_ability", add: 10 }],
            },
          ],
        },
      ];

const isRule = (part: PackagePart): part is PackageRulePart => "competition" in part;

/** The leagues of the fixture clubs, and more of them with `?leagues=many`. */
function leaguesOf(f: PackageFixtures): PackagePlaces["leagues"] {
  const leagues = new Map<number, PackagePlaces["leagues"][number]>();
  for (const club of f.clubs) {
    if (club.leagueUid !== null && club.league !== null) {
      leagues.set(club.leagueUid, { uid: club.leagueUid, name: club.league, nation: club.leagueNation });
    }
  }
  if (params.get("leagues") === "many") {
    for (let nation = 0; nation < 200; nation++) {
      for (let level = 0; level < 11; level++) {
        const uid = 50_000 + nation * 20 + level;
        leagues.set(uid, { uid, name: `Division ${level + 1}`, nation: `Nation ${String(nation + 1).padStart(3, "0")}` });
      }
    }
  }
  return [...leagues.values()].sort(
    (a, b) => (a.nation ?? "").localeCompare(b.nation ?? "") || a.name.localeCompare(b.name),
  );
}

function placesOf(f: PackageFixtures): PackagePlaces {
  const nations = new Map(f.clubs.flatMap(({ nation, nationUid }) => (nation && nationUid ? [[nationUid, nation]] : [])));
  const own = f.clubs.find(({ uid }) => f.humanClubs.has(uid));
  return {
    nations: [...nations].map(([uid, name]) => ({ uid, name })).sort((a, b) => a.name.localeCompare(b.name)),
    leagues: leaguesOf(f),
    nation: own?.nationUid ?? null,
    league: own?.leagueUid ?? null,
  };
}

const limitsForeigners = (rule: SquadRule) =>
  rule.compare < 0 && rule.name !== null && /foreign|^non_e(ec|u)_|international_players/.test(rule.name);

const listOf = (competition: CompetitionRules, season: RuleSeason) =>
  (season === "current" ? competition.current : competition.next) ?? [];

function limited(f: PackageFixtures): LimitedCompetition[] {
  return f.competitions
    .filter((one) => [...one.current, ...(one.next ?? [])].some((rule) => limitsForeigners(rule) && rule.source))
    .map(({ uid, name, nation }) => ({ uid, name, nation }));
}

/** The package `order` is, as `order_scenario` makes it. */
function ordered(f: PackageFixtures, order: ScenarioOrder): Package {
  const { place } = order;
  const amount = order.amount ?? SCENARIOS.find((one) => one.scenario === order.scenario)?.amount?.usual ?? 0;
  const noPlace = f.failure("package.noPlace", "The scenario needs a place it is for.");
  const picked = typeof place === "object" ? place : null;
  const among: Whom | null =
    place === "topDivisions"
      ? { division: "top" }
      : picked && "nation" in picked
        ? { nations: [picked.nation] }
        : picked && "league" in picked
          ? { leagues: [picked.league] }
          : null;
  const clubs = (whom: Whom, steps: Template["steps"]): PackageGroupPart => ({ among: whom, entity: "club", steps });
  const healthy = (whom: Whom, balance: number) =>
    clubs(whom, [
      { field: "finance.balance", atLeast: balance },
      { field: "finance.transfer_budget", atLeast: balance / 5 },
      { field: "finance.total_wage_budget", percent: 120 },
    ]);
  const parts = ((): PackagePart[] => {
    if (order.scenario === "openLeague") {
      if (picked === null || !("competition" in picked)) {
        throw noPlace;
      }
      return [{ competition: picked.competition, rule: FOREIGNERS, atMost: NO_LIMIT }];
    }
    if (order.scenario === "youngStars") {
      return [
        {
          among: {},
          entity: "player",
          only: [
            { field: "current_ability", atLeast: amount },
            { field: "age", atLeast: 19 },
          ],
          steps: [{ field: "date_of_birth", yearsOld: 18 }],
        },
      ];
    }
    if (among === null) {
      throw noPlace;
    }
    switch (order.scenario) {
      case "healthyClubs":
        return among.nations
          ? [
              healthy({ ...among, division: "top" }, amount),
              healthy({ ...among, division: "lower" }, Math.floor(amount / 5)),
            ]
          : [healthy(among, amount)];
      case "equalBudgets":
        return [
          clubs(among, [
            { field: "finance.balance", set: amount },
            { field: "finance.transfer_budget", set: amount },
          ]),
        ];
      case "lowerLeagueYouth":
        return [
          clubs(
            { ...among, division: "lower" },
            ["youth_facilities", "youth_coaching", "youth_recruitment"].map((key) => ({
              field: `facilities.${key}`,
              atLeast: amount,
            })),
          ),
        ];
      default:
        return [
          {
            among,
            entity: "player",
            only: [{ field: "age", atMost: 21 }],
            steps: [{ field: "potential_ability", add: amount }],
          },
          { among, entity: "nationalTeam", steps: [{ field: "youth_rating", add: amount }] },
        ];
    }
  })();
  return { name: "", parts };
}

/** Everyone of `entity` a group is for, as `Places::includes` tells them. */
export function included(f: PackageFixtures, entity: EditEntity, whom: Whom): { uid: number; name: string }[] {
  const among = (list: NamedThing[] | undefined, uid: number | null) =>
    !list?.length || list.some((one) => one.uid === uid);
  // The fixture's leagues with a lower number are the higher ones.
  const top = new Map<string, number>();
  for (const { leagueUid, leagueNation, women } of f.clubs) {
    const key = `${leagueNation}:${women}`;
    if (leagueUid !== null) {
      top.set(key, Math.min(top.get(key) ?? Infinity, leagueUid));
    }
  }
  const holds = (women: boolean, nation: number | null, clubUid: number | null) => {
    const club = f.clubs.find(({ uid }) => uid === clubUid);
    const isTop = club !== undefined && top.get(`${club.leagueNation}:${club.women}`) === club.leagueUid;
    return (
      (whom.women === undefined || whom.women === women) &&
      among(whom.nations, nation) &&
      among(whom.clubs, clubUid) &&
      (!whom.myClubs || (clubUid !== null && f.humanClubs.has(clubUid))) &&
      among(whom.leagues, club?.leagueUid ?? null) &&
      (whom.division === undefined || (club?.leagueUid != null && isTop === (whom.division === "top")))
    );
  };
  switch (entity) {
    case "player":
      return f.players.filter((p) => holds(f.women.has(p.uid), p.nationUid, p.clubUid));
    case "staff":
      return f.staff.filter((s) => holds(false, s.nationUid, s.clubUid));
    case "club":
      return f.clubs.filter((c) => holds(c.women, c.nationUid, c.uid));
    default:
      return f.nationals.filter((team) => holds(team.women, team.nationUid, null));
  }
}

interface Planned {
  preview: PackagePartPreview;
  entity: EditEntity;
  rows: PlannedChange[];
}

let pending: { id: number; name: string; parts: Planned[] } | null = null;
let nextId = 1;

function planPart(f: PackageFixtures, part: PackagePart): Planned {
  const preview: PackagePartPreview = {
    found: 0,
    without: 0,
    changes: 0,
    rows: [],
    rules: [],
    heals: [],
    keepsPlaying: [],
    missingCount: 0,
    missing: [],
    skippedCount: 0,
    skipped: [],
    closed: [],
    left: [],
  };
  const rows: PlannedChange[] = [];
  if (isRule(part)) {
    const competition = f.competitions.find(({ uid }) => uid === part.competition.uid);
    if (competition === undefined) {
      preview.missing.push({ entity: "competition", uid: part.competition.uid, name: part.competition.name ?? "" });
    } else {
      preview.found = 1;
      for (const season of part.season ? [part.season] : (["current", "next"] as const)) {
        listOf(competition, season).forEach((rule, at) => {
          const asked = part.rule === FOREIGNERS ? limitsForeigners(rule) : (rule.name ?? `kind${rule.kind}`) === part.rule;
          const value = part.atMost ?? part.atLeast ?? 0;
          if (asked && rule.source !== null && rule.value !== value) {
            const planned: PlannedRule = {
              competition: competition.uid,
              name: competition.name,
              season,
              rule: at,
              kind: rule.kind,
              kindName: rule.name,
              compare: rule.compare,
              teamsFrom: f.competitions.find(({ uid }) => uid === rule.conditionCompetition)?.name ?? null,
              old: rule.value,
              new: value,
            };
            preview.rules.push(planned);
          }
        });
      }
    }
  } else if ("each" in part) {
    const list = part.entity === "staff" ? f.staff : part.entity === "club" ? f.clubs : f.players;
    for (const { uid, name, values } of part.each) {
      const one = list.find((known) => known.uid === uid);
      if (one === undefined) {
        preview.missing.push({ entity: part.entity, uid, name: name ?? "" });
        continue;
      }
      preview.found++;
      const now = f.currentValues(part.entity, uid);
      for (const [field, value] of Object.entries(values)) {
        if (now[field] !== undefined && now[field] !== value) {
          rows.push({ uid, name: one.name, field, old: now[field], new: value });
        }
      }
    }
  } else {
    const { among, ...template } = part;
    for (const { uid, name } of included(f, part.entity, among ?? {})) {
      const one = f.workOut({ name: "", ...template }, uid, name);
      if (one.unmet.length > 0) {
        continue;
      }
      if (one.rows.length === 0 && one.skipped.length > 0 && one.skipped.every(({ code }) => code === "edit.noRecord")) {
        preview.without++;
        continue;
      }
      preview.found++;
      rows.push(...one.rows);
      preview.skipped.push(...one.skipped);
      if (one.heals !== null) {
        preview.heals.push({ uid, name, injuries: one.heals });
      }
      if (one.keepsPlaying !== null) {
        preview.keepsPlaying.push({ uid, name, retires: one.keepsPlaying.retires });
      }
    }
  }
  preview.missingCount = preview.missing.length;
  preview.skippedCount = preview.skipped.length;
  preview.skipped = preview.skipped.slice(0, PREVIEW_ROWS);
  preview.rows = rows.slice(0, PREVIEW_ROWS);
  preview.changes = rows.length + preview.rules.length + preview.heals.length + preview.keepsPlaying.length;
  const entity = isRule(part) ? "competition" : part.entity;
  return { preview, entity, rows };
}

/** Works a package out; the answer's number is what `applyPlan` writes. */
export function planOf(f: PackageFixtures, asked: Package): PackagePreview {
  check(f, asked);
  const parts = asked.parts.map((part) => planPart(f, part));
  const uids: Partial<Record<EditEntity, Set<number>>> = {};
  for (const { entity, rows, preview } of parts) {
    const set = (uids[entity] ??= new Set());
    rows.forEach(({ uid }) => set.add(uid));
    [...preview.heals, ...preview.keepsPlaying].forEach(({ uid }) => set.add(uid));
    preview.rules.forEach(({ competition }) => set.add(competition));
  }
  pending = { id: nextId++, name: asked.name, parts };
  return {
    id: pending.id,
    changes: parts.reduce((sum, { preview }) => sum + preview.changes, 0),
    affected: Object.fromEntries(Object.entries(uids).map(([entity, set]) => [entity, set.size])),
    parts: parts.map(({ preview }) => preview),
  };
}

export function applyPlan(f: PackageFixtures, id: number): MassReport {
  if (pending?.id !== id) {
    throw f.failure("package.outOfDate", "This preview is out of date. Open the package again.");
  }
  const { name, parts } = pending;
  pending = null;
  const batch = f.nextBatch();
  const before = f.changes.length;
  const report: MassReport = { batch, applied: 0, failed: [] };
  for (const { entity, rows, preview } of parts) {
    preview.heals.forEach(({ uid }) => f.heal(uid, batch));
    preview.keepsPlaying.forEach(({ uid }) => f.keepPlaying(uid, batch));
    for (const { competition, season, rule, kind, old, new: value } of preview.rules) {
      f.setRules(competition, [{ season, rule, kind, from: old, value }]);
    }
    for (const change of rows) {
      const error = f.write(entity, change, batch);
      if (error !== null) {
        report.failed.push({ uid: change.uid, name: change.name, field: change.field, error });
      }
    }
  }
  for (const logged of f.changes.slice(before)) {
    logged.batch = batch;
    logged.origin = { kind: "package", name };
    report.applied++;
  }
  return report;
}

function check(f: PackageFixtures, asked: Package): void {
  if (!asked.parts?.length) {
    throw f.failure("package.empty", "The package has nothing in it.");
  }
  asked.parts.forEach((part, at) => {
    if (!isRule(part) && !("each" in part)) {
      if (!Array.isArray(part.steps)) {
        throw f.failure("package.part", "A part of the package cannot be read.", { number: at + 1 });
      }
      const { among: _, ...template } = part;
      f.checkTemplate({ name: "", ...template });
    }
  });
}

/** `package_of_changes`: the newest value each of the changes `ids` wrote, and the squad rules. */
function ofChanges(f: PackageFixtures, ids: readonly number[]): MadePackage {
  const rules: PackageRulePart[] = [];
  const each = new Map<EditEntity, Map<number, { uid: number; name: string; values: Record<string, number> }>>();
  let left = 0;
  for (const change of f.changes.filter(({ id }) => ids.includes(id))) {
    if (change.rule) {
      const { season, kindName, kind, compare } = change.rule;
      rules.push({
        competition: { uid: change.uid, name: change.name },
        rule: kindName ?? `kind${kind}`,
        ...(compare < 0 ? { atMost: change.new } : { atLeast: change.new }),
        season,
      });
      continue;
    }
    // A value that is another of the game's objects, a squad number, a move: only this save knows what it means.
    const kind = f.fieldTable(change.entity).find((field) => field.key === change.field)?.kind;
    if (kind === undefined || kind === "pointer" || change.field === "contract.squad_number") {
      left++;
      continue;
    }
    const people = each.get(change.entity) ?? new Map();
    each.set(change.entity, people);
    const one = people.get(change.uid) ?? { uid: change.uid, name: change.name, values: {} };
    people.set(change.uid, one);
    one.values[change.field] = change.new;
  }
  const parts: PackagePart[] = [
    ...rules,
    ...[...each].map(([entity, people]) => ({ entity, each: [...people.values()] })),
  ];
  if (parts.length === 0) {
    throw f.failure("package.nothing", "None of these changes can be in a package: it holds values and squad rules.");
  }
  const made = new Set(f.players.filter((player) => player.uid >= 2_000_000_000).map(({ uid }) => uid));
  const newgens = [...(each.get("player")?.keys() ?? [])].filter((uid) => made.has(uid)).length;
  return { package: { name: "", parts }, left, newgens };
}

const cleanName = (name: string) => name.trim().slice(0, 50);
const same = (a: string, b: string) => a.toLowerCase() === b.toLowerCase();

function find(f: PackageFixtures, name: string): Package {
  const found = packageList.find((one) => one.name === name);
  if (found === undefined) {
    throw f.failure("package.none", `No package called ${name}.`, { name });
  }
  return found;
}

function keep(f: PackageFixtures, kept: Package, insteadOf?: string): Package[] {
  const name = cleanName(kept.name);
  if (name === "") {
    throw f.failure("package.name", "A package needs a name.");
  }
  check(f, kept);
  const at = insteadOf === undefined ? -1 : packageList.findIndex((one) => same(one.name, insteadOf));
  if (packageList.some((one, i) => i !== at && same(one.name, name))) {
    throw f.failure("package.taken", `There is a package called ${name} already.`, { name });
  }
  if (at < 0 && packageList.length >= PACKAGE_LIMIT) {
    throw f.failure("package.full", "No more packages can be kept: delete one first.");
  }
  packageList.splice(at < 0 ? packageList.length : at, at < 0 ? 0 : 1, { ...kept, name });
  return structuredClone(packageList);
}

function read(f: PackageFixtures, text: string): Package {
  let found: Partial<Package> & { fmlibrePackage?: unknown };
  try {
    found = JSON.parse(text.trim()) ?? {};
  } catch {
    found = {};
  }
  if (found.fmlibrePackage === undefined) {
    throw f.failure("package.notOne", "This is not a package of FMLibreEditor.");
  }
  const { fmlibrePackage: _, ...rest } = found;
  const whole = { parts: [], ...rest, name: cleanName(String(rest.name ?? "")) } as Package;
  check(f, whole);
  return whole;
}

const textOf = (one: Package) => JSON.stringify({ fmlibrePackage: 1, ...one }, null, 2);

function exported(one: Package): ExportReport {
  const folder = "C:\\Users\\you\\Documents\\FMLibreEditor\\Exports";
  const file = `package-${one.name.replace(/[^\p{L}\p{N}]+/gu, "-")}.json`;
  return { path: `${folder}\\${file}`, file, folder, count: one.parts.length, skipped: 0 };
}

/** The answer to one of the packages' commands; undefined for any other command. */
export function packageCommand(f: PackageFixtures, command: string, args?: Record<string, unknown>): unknown {
  switch (command) {
    case "packages":
      return structuredClone(packageList);
    case "keep_package":
      return keep(f, args?.package as Package, args?.insteadOf as string | undefined);
    case "delete_package": {
      const at = packageList.findIndex((one) => one.name === args?.name);
      if (at >= 0) {
        packageList.splice(at, 1);
      }
      return structuredClone(packageList);
    }
    case "package_text":
      return textOf(find(f, String(args?.name)));
    case "export_package":
      return exported(find(f, String(args?.name)));
    case "read_package":
      return read(f, String(args?.text ?? ""));
    case "package_of_changes":
      return ofChanges(f, (args?.ids ?? []) as number[]);
    case "package_places":
      return placesOf(f);
    case "limited_competitions":
      return limited(f);
    case "scenarios":
      return structuredClone(SCENARIOS);
    case "order_scenario":
      return ordered(f, args?.order as ScenarioOrder);
    case "plan_package":
      return planOf(f, args?.package as Package);
    case "apply_package":
      return applyPlan(f, Number(args?.id));
    default:
      return undefined;
  }
}
