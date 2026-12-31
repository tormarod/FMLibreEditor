// The figures of a player's season as the window names and writes them. Their keys are those of `STATS` in
// season_stats.rs: one that ends in "90" is counted per 90 minutes, and shares its name with the total it comes from.
// Also the bounds the player list's filter can put on them.

import type { AttributeChoices, AttributeRow } from "./AttributeFilters";
import { formatNumber, formatPercent } from "./format";
import { playerListText, seasonText as text } from "./labels";
import { isRecord } from "./restore";
import type { StatBound, StatGroup, StatKey } from "./types";

/** The parts of the pitch, from the back to the front. */
export const STAT_GROUPS: readonly StatGroup[] = [
  "goalkeeper",
  "centreBack",
  "fullBack",
  "midfielder",
  "attackingMidfielder",
  "striker",
];

/** The figures as the lists offer them: what he did all season, then what he does in a match, by what it is about. */
export const STAT_LISTS: readonly { label: string; keys: readonly StatKey[] }[] = [
  {
    label: text.lists.totals,
    keys: [
      "appearances", "minutes", "rating", "goals", "assists", "xg", "xa", "finishing", "playerOfTheMatch",
      "yellowCards", "redCards",
    ],
  },
  {
    label: text.lists.attack,
    keys: [
      "goals90", "xg90", "shots90", "shotAccuracy", "assists90", "xa90", "keyPasses90", "chances90", "dribbles90",
      "crosses90", "crossSuccess",
    ],
  },
  { label: text.lists.passing, keys: ["passes90", "passSuccess", "progressivePasses90", "possessionLost90"] },
  {
    label: text.lists.defence,
    keys: [
      "tacklesWon90", "tackleSuccess", "interceptions90", "possessionWon90", "headersWon90", "headerSuccess",
      "clearances90", "blocks90", "fouls90",
    ],
  },
  {
    label: text.lists.goalkeeping,
    keys: ["saveSuccess", "saves90", "goalsPrevented90", "conceded90", "cleanSheets"],
  },
];

export const STAT_KEYS: readonly StatKey[] = STAT_LISTS.flatMap(({ keys }) => keys);

/** What is written as a percentage, as a whole number, and with its sign; the rest has two decimals. */
const SHARES: ReadonlySet<StatKey> = new Set([
  "shotAccuracy", "crossSuccess", "passSuccess", "tackleSuccess", "headerSuccess", "cleanSheets", "saveSuccess",
]);
const COUNTS: ReadonlySet<StatKey> = new Set([
  "appearances", "minutes", "goals", "assists", "playerOfTheMatch", "yellowCards", "redCards",
]);
const SIGNED: ReadonlySet<StatKey> = new Set(["finishing", "goalsPrevented90"]);

const PER_90 = /90$/;

export const isPer90 = (key: StatKey) => PER_90.test(key);

/** The name of a figure where what surrounds it says that it is per 90 minutes: "Key passes". */
export const statName = (key: StatKey): string => text.stats[key.replace(PER_90, "") as keyof typeof text.stats];

/** Its name where nothing else says so: "Key passes /90". */
export const statLabel = (key: StatKey): string => (isPer90(key) ? `${statName(key)} /90` : statName(key));

/** The same as short as it goes, for the head of a column: "xG /90"; the whole name where none is shorter. */
export function statHead(key: StatKey): string {
  const short = (text.short as Partial<Record<string, string>>)[key.replace(PER_90, "")];
  return short === undefined ? statLabel(key) : isPer90(key) ? `${short} /90` : short;
}

const TWO_DECIMALS = { minimumFractionDigits: 2, maximumFractionDigits: 2 } as const;

/** A figure as the language writes it: "7.24", "84%", "+0.31". */
export function statFigure(key: StatKey, value: number): string {
  if (SHARES.has(key)) {
    return formatPercent(value);
  }
  if (COUNTS.has(key)) {
    return formatNumber(Math.round(value));
  }
  return formatNumber(value, SIGNED.has(key) ? { ...TWO_DECIMALS, signDisplay: "exceptZero" } : TWO_DECIMALS);
}

/** The figures a row of the filter offers; a share says that it is one, since its bounds are typed without a sign. */
export const PLAYER_STATS: AttributeChoices = {
  groups: STAT_LISTS,
  labels: Object.fromEntries(STAT_KEYS.map((key) => [key, SHARES.has(key) ? `${statLabel(key)} %` : statLabel(key)])),
};

/** What the rows of the filter say, and what their inputs take: any number, a goalkeeper's figures below zero too. */
export const STAT_WORDS = { ...playerListText.filters.attributes, ...text.filter };
export const STAT_SCALE = { step: "any" } as const;

/** The most rows a filter keeps, and the longest a bound is, however a stored value got there. */
const MAX_ROWS = 20;
const MAX_LENGTH = 8;

/** An end of a bound; nothing for an empty or unreadable input. */
function end(typed: string): number | undefined {
  const value = typed.trim() === "" ? NaN : Number(typed);
  return Number.isFinite(value) ? value : undefined;
}

/** The bounds the rows ask for: a row counts once it has a figure and at least one end. */
export function toStatBounds(rows: readonly AttributeRow[]): StatBound[] | undefined {
  const bounds = rows.flatMap((row): StatBound[] => {
    const min = end(row.min);
    const max = end(row.max);
    return row.key !== "" && (min !== undefined || max !== undefined) ? [{ key: row.key as StatKey, min, max }] : [];
  });
  return bounds.length > 0 ? bounds : undefined;
}

/** The rows in a stored value, as `readAttributeRows` reads those of the attributes. */
export function readStatRows(value: unknown): AttributeRow[] {
  if (!Array.isArray(value)) {
    return [];
  }
  const known = new Set<string>(STAT_KEYS);
  const number = (part: unknown) =>
    typeof part === "string" && part.length <= MAX_LENGTH && end(part) !== undefined ? part : "";
  return value
    .filter(isRecord)
    .slice(0, MAX_ROWS)
    .map((row) => ({
      key: typeof row.key === "string" && known.has(row.key) ? row.key : "",
      min: number(row.min),
      max: number(row.max),
    }));
}
