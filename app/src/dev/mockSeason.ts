// Fixtures for what the players did this season, made up from each player's ability, so that the Statistics tab, the
// player list's columns and bounds, and "Value for money" can be tried without the game. A figure is drawn around the
// average of his part of the pitch; how far from it says how many of the others he does better than.

import type {
  ClubSummary,
  ComparedStat,
  LeagueChoice,
  MatchKind,
  Performer,
  PerformerRequest,
  Performers,
  PlayerSeason,
  PlayerSummary,
  SeasonRow,
  StatBound,
  StatGroup,
  StatKey,
} from "../types";
import { bestPositionOf, humanClub, type ScoutingFixtures, TRANSFER_BUDGET, WAGE_ROOM } from "./mockScouting";

/** What each group is judged by, as the core has it. */
const KEY_STATS: Record<StatGroup, StatKey[]> = {
  goalkeeper: ["saveSuccess", "goalsPrevented90", "conceded90", "cleanSheets", "passSuccess"],
  centreBack: [
    "passSuccess", "progressivePasses90", "possessionWon90", "interceptions90", "tacklesWon90", "headerSuccess",
    "clearances90", "blocks90",
  ],
  fullBack: [
    "passSuccess", "progressivePasses90", "keyPasses90", "crosses90", "dribbles90", "tacklesWon90", "interceptions90",
    "possessionWon90",
  ],
  midfielder: [
    "passSuccess", "progressivePasses90", "keyPasses90", "xa90", "xg90", "tacklesWon90", "interceptions90",
    "possessionWon90",
  ],
  attackingMidfielder: [
    "goals90", "xg90", "shots90", "assists90", "xa90", "keyPasses90", "dribbles90", "possessionWon90",
  ],
  striker: ["goals90", "xg90", "shots90", "shotAccuracy", "assists90", "xa90", "dribbles90", "headerSuccess"],
};

/** The league's average of a figure and how far players stand from it; `front` is how much more the forwards have. */
const SPREAD: Partial<Record<StatKey, [average: number, spread: number, front?: boolean]>> = {
  goals90: [0.12, 0.09, true],
  xg90: [0.13, 0.08, true],
  shots90: [1.1, 0.5, true],
  shotAccuracy: [38, 9],
  assists90: [0.11, 0.07],
  xa90: [0.12, 0.06],
  keyPasses90: [1.2, 0.5],
  chances90: [0.25, 0.12],
  dribbles90: [1.3, 0.8],
  crosses90: [0.6, 0.4],
  crossSuccess: [24, 7],
  passSuccess: [84, 4],
  passes90: [41, 11],
  progressivePasses90: [4.2, 1.6],
  possessionLost90: [9.1, 2.2],
  tacklesWon90: [1.6, 0.6],
  tackleSuccess: [72, 8],
  interceptions90: [1.9, 0.7],
  possessionWon90: [6.3, 1.7],
  headersWon90: [2.1, 1.1],
  headerSuccess: [51, 12],
  clearances90: [1.7, 1],
  blocks90: [0.4, 0.2],
  fouls90: [1.1, 0.4],
  cleanSheets: [27, 11],
  conceded90: [1.3, 0.35],
  saveSuccess: [69, 6],
  saves90: [2.9, 0.7],
  goalsPrevented90: [0.02, 0.18],
};

const LOWER_IS_BETTER = new Set<StatKey>(["possessionLost90", "fouls90", "conceded90"]);
const KEEPERS_ONLY = new Set<StatKey>(["cleanSheets", "conceded90", "saveSuccess", "saves90", "goalsPrevented90"]);
const NEVER_KEEPERS = new Set<StatKey>(["headersWon90", "headerSuccess", "crosses90", "crossSuccess"]);
const SHOWN = Object.keys(SPREAD) as StatKey[];

/** The league of the fixtures that the game counts only in part, and what it counts there (the core's `is_fine` rest). */
const PARTLY = "First Division";
const COUNTED_IN_PART = new Set<StatKey>([
  "goals90", "xg90", "shots90", "shotAccuracy", "assists90", "xa90", "passSuccess", "passes90", "tacklesWon90",
  "tackleSuccess", "fouls90", "cleanSheets", "conceded90",
]);

/** How many matches a season of the fixtures has, and the minutes a player needs to be compared. */
const MATCHES = 30;
const NEEDED = 675;

function groupOf(position: string): StatGroup {
  switch (position) {
    case "gk":
      return "goalkeeper";
    case "dc":
      return "centreBack";
    case "dl":
    case "dr":
    case "wbl":
    case "wbr":
      return "fullBack";
    case "dm":
    case "mc":
      return "midfielder";
    case "st":
      return "striker";
    default:
      return "attackingMidfielder";
  }
}

/** A number from 0 to 1 that is always the same for the same words. */
function drawn(...words: (string | number)[]): number {
  let hash = 2166136261;
  for (const letter of words.join(":")) {
    hash = Math.imul(hash ^ letter.charCodeAt(0), 16777619);
  }
  // Mixed once more, so that neighbouring UIDs do not get neighbouring numbers.
  hash = Math.imul(hash ^ (hash >>> 15), 2246822507);
  return ((hash ^ (hash >>> 13)) >>> 0) / 4294967296;
}

/** The same around zero, most of them within one of it. */
const around = (...words: (string | number)[]) =>
  (drawn("a", ...words) + drawn("b", ...words) + drawn("c", ...words) - 1.5) * 2;

/** Of a hundred, how many are below a value this many spreads from the average. */
const below = (spreads: number) => Math.max(0, Math.min(100, Math.round(100 / (1 + Math.exp(-1.7 * spreads)))));

const rounded = (value: number, digits: number) => Number(value.toFixed(digits));

interface Season {
  group: StatGroup;
  league: ClubSummary;
  starts: number;
  substitute: number;
  minutes: number;
  rating: number;
  figures: ComparedStat[];
  performance: number;
  price: number | null;
  pay: number | null;
  wage: number | null;
}

export interface SeasonFixtures extends ScoutingFixtures {
  wageOf: (player: PlayerSummary) => number | null;
}

const seasons = new Map<number, Season | null>();

function seasonOf(f: SeasonFixtures, player: PlayerSummary): Season | null {
  const known = seasons.get(player.uid);
  if (known !== undefined) {
    return known;
  }
  const club = f.clubs.find((one) => one.uid === player.clubUid);
  const season =
    club === undefined || club.leagueUid === null || drawn(player.uid, "plays") < 0.08 ? null : made(f, player, club);
  seasons.set(player.uid, season);
  return season;
}

function made(f: SeasonFixtures, player: PlayerSummary, league: ClubSummary): Season {
  const group = groupOf(bestPositionOf(f, player.uid));
  const keeper = group === "goalkeeper";
  const skill = (player.currentAbility - 115) / 32;
  const often = Math.min(1, Math.max(0.03, 0.55 + skill * 0.2 + around(player.uid, "often") * 0.35));
  const starts = Math.round(often * MATCHES * 0.85);
  const substitute = keeper ? 0 : Math.round(drawn(player.uid, "bench") * Math.min(9, MATCHES - starts));
  const front = group === "striker" ? 2.6 : group === "attackingMidfielder" ? 1.7 : 1;
  const figures = SHOWN.filter((key) => (keeper ? !NEVER_KEEPERS.has(key) : !KEEPERS_ONLY.has(key)))
    .filter((key) => league.league !== PARTLY || COUNTED_IN_PART.has(key))
    .map((key): ComparedStat => {
      const [mean, spread, more] = SPREAD[key]!;
      const scale = keeper && more ? 0 : more ? front : 1;
      const away = skill * 0.45 + around(player.uid, key) * 0.95;
      const value = (mean + away * spread * (LOWER_IS_BETTER.has(key) ? -1 : 1)) * scale;
      const share = mean > 10;
      return {
        key,
        value: rounded(key === "goalsPrevented90" ? value : Math.max(0, share ? Math.min(100, value) : value), share ? 1 : 2),
        average: rounded(mean * scale, share ? 1 : 2),
        percentile: scale === 0 ? null : below(away),
        main: KEY_STATS[group].includes(key),
      };
    })
    .sort((a, b) => Number(b.main) - Number(a.main) || (a.main ? KEY_STATS[group].indexOf(a.key) - KEY_STATS[group].indexOf(b.key) : 0));
  const form = skill * 0.5 + around(player.uid, "form") * 0.8;
  const main = figures.filter((figure) => figure.main && figure.percentile !== null);
  const mean = main.reduce((sum, figure) => sum + figure.percentile!, 0) / Math.max(1, main.length);
  const wage = f.wageOf(player);
  return {
    group,
    league,
    starts,
    substitute,
    minutes: starts * 84 + substitute * 17,
    rating: rounded(6.85 + form * 0.24, 2),
    figures,
    performance: below((0.4 * below(form) + 0.6 * mean - 50) / 15),
    price: player.value === null ? null : below(skill * 0.9 + around(player.uid, "price") * 0.5),
    pay: wage === null ? null : below(skill * 0.8 + around(player.uid, "pay") * 0.6),
    wage,
  };
}

const enough = (season: Season) => season.minutes >= NEEDED;
const figure = (season: Season, key: StatKey) => season.figures.find((one) => one.key === key)?.value ?? null;

/** A kind of match with a share of his season's figures in it. */
function rowOf(kind: MatchKind, season: Season, share: number, uid: number): SeasonRow {
  const minutes = Math.round(season.minutes * share);
  const per = (key: StatKey) => ((figure(season, key) ?? 0) * minutes) / 90;
  const starts = Math.max(1, Math.round(season.starts * share));
  const goals = Math.round(per("goals90"));
  const penaltiesTaken = goals > 5 ? 1 + (uid % 3) : 0;
  return {
    kind,
    starts,
    substitute: Math.round(season.substitute * share),
    minutes,
    rating: rounded(season.rating + (kind === "league" ? 0 : around(uid, kind) * 0.15), 2),
    goals,
    assists: Math.round(per("assists90")),
    xg: rounded(per("xg90"), 2),
    xa: rounded(per("xa90"), 2),
    conceded: Math.round(per("conceded90")),
    cleanSheets: Math.round(((figure(season, "cleanSheets") ?? 0) * starts) / 100),
    playerOfTheMatch: Math.round(Math.max(0, season.rating - 6.9) * 6 * share),
    yellowCards: Math.round(drawn(uid, kind, "yellow") * 7 * share),
    redCards: drawn(uid, kind, "red") > 0.94 ? 1 : 0,
    penaltiesTaken,
    penaltiesScored: Math.max(0, penaltiesTaken - (uid % 2)),
  };
}

/** The rows of the competitions added up, as the game's own total of them is: the rating by the minutes played. */
function addedUp(rows: readonly SeasonRow[]): SeasonRow {
  const total = (count: (row: SeasonRow) => number) => rows.reduce((sum, row) => sum + count(row), 0);
  const minutes = total((row) => row.minutes);
  return {
    kind: "club",
    starts: total((row) => row.starts),
    substitute: total((row) => row.substitute),
    minutes,
    rating: rounded(total((row) => (row.rating ?? 0) * row.minutes) / Math.max(1, minutes), 2),
    goals: total((row) => row.goals),
    assists: total((row) => row.assists),
    xg: rounded(total((row) => row.xg ?? 0), 2),
    xa: rounded(total((row) => row.xa ?? 0), 2),
    conceded: total((row) => row.conceded),
    cleanSheets: total((row) => row.cleanSheets),
    playerOfTheMatch: total((row) => row.playerOfTheMatch),
    yellowCards: total((row) => row.yellowCards),
    redCards: total((row) => row.redCards),
    penaltiesTaken: total((row) => row.penaltiesTaken),
    penaltiesScored: total((row) => row.penaltiesScored),
  };
}

export function playerSeason(f: SeasonFixtures, player: PlayerSummary): PlayerSeason {
  const season = seasonOf(f, player);
  if (season === null) {
    return { rows: [], league: null };
  }
  const parts: [MatchKind, number][] = [
    ["league", 1],
    ["cup", 0.12],
    ...(player.uid % 3 === 0 ? ([["continental", 0.22]] as [MatchKind, number][]) : []),
  ];
  const rows = parts.map(([kind, share]) => rowOf(kind, season, share, player.uid));
  const placed = enough(season);
  return {
    rows: [...rows, addedUp(rows), rowOf("friendly", season, 0.15, player.uid)],
    league: {
      uid: season.league.leagueUid!,
      name: season.league.league!,
      nationUid: season.league.nationUid,
      detailed: season.league.league !== PARTLY,
      needed: NEEDED,
      enough: placed,
      group: season.group,
      peers: 24 + (season.league.leagueUid! % 17),
      performance: placed ? season.performance : null,
      price: placed ? season.price : null,
      wage: placed ? season.pay : null,
      figures: placed ? season.figures : season.figures.map((one) => ({ ...one, percentile: null })),
    },
  };
}

/** A column of the player list: hundredths of the figure, and how he plays as his place among a hundred. */
export function seasonValue(f: SeasonFixtures, player: PlayerSummary, key: string): number | null {
  const season = seasonOf(f, player);
  if (season === null) {
    return null;
  }
  if (key === "performance") {
    return enough(season) ? season.performance : null;
  }
  const value = shownValue(season, key as StatKey, player.uid);
  return value === null ? null : Math.round(value * 100);
}

function shownValue(season: Season, key: StatKey, uid: number): number | null {
  const row = rowOf("league", season, 1, uid);
  switch (key) {
    case "appearances":
      return row.starts + row.substitute;
    case "minutes":
      return row.minutes;
    case "goals":
      return row.goals;
    case "assists":
      return row.assists;
    case "xg":
      return row.xg;
    case "xa":
      return row.xa;
    case "playerOfTheMatch":
      return row.playerOfTheMatch;
    case "yellowCards":
      return row.yellowCards;
    case "redCards":
      return row.redCards;
    case "finishing":
      return row.xg === null ? null : row.goals - row.xg;
    case "rating":
      return enough(season) ? season.rating : null;
    default:
      return enough(season) ? figure(season, key) : null;
  }
}

/** Whether a player's season keeps every bound; one without the figure keeps none. */
export function inSeasonBounds(f: SeasonFixtures, player: PlayerSummary, bounds: readonly StatBound[]): boolean {
  return bounds.every(({ key, min, max }) => {
    const hundredths = seasonValue(f, player, key);
    return (
      hundredths !== null &&
      (min === undefined || hundredths / 100 >= min) &&
      (max === undefined || hundredths / 100 <= max)
    );
  });
}

export function performers(f: SeasonFixtures, request: PerformerRequest): Performers {
  const club = humanClub(f);
  const placed = f.players
    .filter((player) => !f.women.has(player.uid) && player.clubUid !== club.uid)
    .flatMap((player) => {
      const season = seasonOf(f, player);
      return season !== null && enough(season) ? [{ player, season }] : [];
    });
  const leagues = new Map<number, LeagueChoice>();
  for (const { season } of placed) {
    const { leagueUid, league, leagueNation, nationUid } = season.league;
    const known = leagues.get(leagueUid!);
    leagues.set(leagueUid!, {
      uid: leagueUid!,
      name: league!,
      nation: leagueNation,
      nationUid,
      players: (known?.players ?? 0) + 1,
    });
  }
  const cost = (season: Season) => (request.order === "wage" ? season.pay : season.price);
  const score = (season: Season) =>
    request.order === "performance" ? season.performance : season.performance - (cost(season) ?? 100);
  const found = placed
    .filter(({ season }) => request.group === null || season.group === request.group)
    .filter(({ season }) => request.league === null || season.league.leagueUid === request.league)
    .filter(({ season }) => !request.ownLevel || season.league.league !== PARTLY)
    .filter(({ player }) => request.maxAge === null || (player.age !== null && player.age <= request.maxAge))
    .filter(({ player }) => request.maxValue === null || (player.value !== null && player.value <= request.maxValue))
    .filter(
      ({ player, season }) =>
        !request.withinBudget ||
        (player.value !== null && player.value <= TRANSFER_BUDGET && (season.wage ?? 0) <= WAGE_ROOM),
    )
    .filter(({ season }) => request.order === "performance" || cost(season) !== null)
    .sort((a, b) => score(b.season) - score(a.season) || b.season.performance - a.season.performance);
  return {
    clubUid: club.uid,
    found: found.length,
    leagues: [...leagues.values()].sort(
      (a, b) => (a.nation ?? "\uffff").localeCompare(b.nation ?? "\uffff") || a.name.localeCompare(b.name),
    ),
    ownLeague: club.leagueUid,
    players: found.slice(0, request.limit).map(({ player, season }): Performer => {
      const row = rowOf("league", season, 1, player.uid);
      return {
        player,
        group: season.group,
        leagueUid: season.league.leagueUid!,
        league: season.league.league!,
        appearances: row.starts + row.substitute,
        minutes: row.minutes,
        rating: season.rating,
        goals: row.goals,
        assists: row.assists,
        performance: season.performance,
        peers: 24 + (season.league.leagueUid! % 17),
        value: player.value,
        price: season.price,
        wage: season.wage,
        pay: season.pay,
        strengths: season.figures
          .filter((one) => one.main && (one.percentile ?? 0) >= 60)
          .sort((a, b) => b.percentile! - a.percentile!)
          .slice(0, 3)
          .map(({ key, percentile, value }) => ({ key, percentile: percentile!, value: value! })),
      };
    }),
  };
}
