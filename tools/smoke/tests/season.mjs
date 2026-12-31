// What the players did this season (season_stats.rs in the core): the list's columns, order and bounds over it, one
// player's Statistics tab beside the league's others, and "Value for money" in the Scouting tab. What the window shows
// is what the commands answer, and those add up; the figures of one player are read by the probe too, in its own pass
// over the game's memory. Writes nothing to the game.
import { sleep, VIS } from "../lib/app.mjs";
import { openSection } from "../lib/scouting.mjs";
import { clubPlayers, humanClubs } from "../lib/witness.mjs";

export const name = "season";
export const writes = false;

/** The longest the first read of everyone's season may take with the answer, and an ask after it, in milliseconds. */
const FIRST = 4000;
const SOON = 700;
/** Where the players' list keeps the layout of its columns (see columns.tsx in the app). */
const PLAYER_LAYOUT = "fmlibre.table.players";

const COMPETITIONS = ["league", "cup", "continental"];
/** The counts the row of all competitions adds up. */
const COUNTS = [
  "starts", "substitute", "minutes", "goals", "assists", "conceded", "cleanSheets", "playerOfTheMatch", "yellowCards",
  "redCards", "penaltiesTaken", "penaltiesScored",
];

const timed = async (work) => {
  const start = Date.now();
  const answer = await work();
  return { answer, took: Date.now() - start };
};

export async function run({ app, report, probe, connection }) {
  if (!connection.readsSeasons) {
    report.check("the players' seasons can be read on a known build", connection.profile == null, "readsSeasons is false");
    report.skip("the season", "the game's records of it are not known on this build");
    return;
  }
  const best = await list(app, report);
  await profile(app, report, probe, best);
  await valueForMoney(app, report);
  const log = await app.must("change_log");
  report.check("nothing was written", log.length === 0, `${log.length} changes`);
}

/** The list by performance, its columns and its bounds; answers the players it had, the best first. */
async function list(app, report) {
  const columns = ["season.performance", "season.appearances", "season.minutes", "season.goals", "season.rating"];
  const ask = (filter = {}, by = "season.performance") => app.must("search_players", {
    query: "", limit: 50, filter, order: { by, ascending: false }, columns,
  });
  const { answer: best, took } = await timed(() => ask());
  report.check(`everyone's season is read and the list ordered by it within ${FIRST} ms`, took <= FIRST, `${took} ms`);
  const performance = best.extra.map((row) => row[0]);
  report.check("the list by performance has the highest first", performance.length === 50 &&
    performance.every((value, i) => value > 0 && value <= 100 && (i === 0 || value <= performance[i - 1])),
    `${performance[0]} to ${performance.at(-1)}`);
  report.check("each of them played", best.extra.every((row) => row[1] > 0 && row[2] >= 90 && row[4] > 500 && row[4] <= 1000),
    best.rows.slice(0, 3).map((p, i) => `${p.name} ${best.extra[i].join("/")}`).join(", "));

  const bounds = [{ key: "goals90", min: 0.5 }, { key: "minutes", min: 900 }];
  const { answer: scorers, took: again } = await timed(() => app.must("search_players", {
    query: "", limit: 200, filter: { stats: bounds }, order: { by: "season.goals90", ascending: false },
    columns: ["season.goals90", "season.minutes", "season.goals"],
  }));
  report.check(`an ask after it comes within ${SOON} ms`, again <= SOON, `${again} ms`);
  report.check("bounds on two figures keep to the players within both", scorers.rows.length > 0 &&
    scorers.extra.every(([goals90, minutes, goals], i) =>
      goals90 >= 50 && minutes >= 900 && Math.abs(goals * 90 / minutes - goals90 / 100) < 0.011 &&
      (i === 0 || goals90 <= scorers.extra[i - 1][0])),
    scorers.rows.slice(0, 4).map((p, i) => `${p.name} ${scorers.extra[i][2]} in ${scorers.extra[i][1]}'`).join(", "));

  // The ready layout: its heads, and the rows in the order the command gives.
  await app.openTab("Players");
  const kept = await app.js(`localStorage.getItem(${JSON.stringify(PLAYER_LAYOUT)})`);
  const head = `${VIS}("table.grid thead")`;
  const menu = `document.querySelector(".column-menu")`;
  const choose = async (value) => {
    await app.click(`${head}.querySelector(".column-menu-button")`, "the columns button");
    await app.waitFor(`${menu}?.querySelector(".column-layout select")`, "the Layout select");
    await app.setInput(`${menu}.querySelector(".column-layout select")`, value);
    await app.press("Escape");
    await app.waitFor(`!${menu}`, "the columns menu to close");
  };
  const rows = `[...document.querySelectorAll("table.grid tbody tr")].filter((e) => e.getClientRects().length > 0 &&
    getComputedStyle(e).visibility !== "hidden").map((tr) => tr.querySelector(".col-name .name")?.textContent).filter(Boolean)`;
  try {
    await choose("ready:season");
    const performed = `${head}.querySelector('th[data-column="season.performance"]')`;
    await app.waitFor(`${performed}?.getAttribute("aria-sort") === "descending"`, "the list by performance", 15000);
    const wanted = JSON.stringify(best.rows.slice(0, 10).map((p) => p.name).join("|"));
    await app.waitFor(`${rows}.slice(0, 10).join("|") === ${wanted}`, "the rows by performance", 15000).catch(() => {});
    const heads = await app.js(`[...${head}.querySelectorAll("th[data-column]")].map((th) => th.dataset.column)`);
    report.check("the This season layout shows its figures, the best performance first",
      (await app.js(`${rows}.slice(0, 10).join("|")`)) === best.rows.slice(0, 10).map((p) => p.name).join("|") &&
        ["season.rating", "season.appearances", "season.goals", "season.assists", "season.xg", "season.xa"]
          .every((id) => heads.includes(id)),
      heads.join(", "));
    const cut = await app.js(`[...${head}.querySelectorAll("th[data-column] button.sort")]
      .filter((e) => e.scrollWidth > e.clientWidth + 1).map((e) => e.textContent)`);
    report.check("no head of it is cut short", cut.length === 0, cut.join(", "));
    await app.shot("season-layout");
  } finally {
    await choose("own");
    await app.js(`(${kept === null ? `localStorage.removeItem(${JSON.stringify(PLAYER_LAYOUT)})`
      : `localStorage.setItem(${JSON.stringify(PLAYER_LAYOUT)}, ${JSON.stringify(kept)})`}, true)`);
  }
  return best.rows;
}

/** One player's season: the rows add up, the probe reads the same, and the tab shows both. */
async function profile(app, report, probe, best) {
  const seasons = [];
  for (const player of best.slice(0, 20)) {
    seasons.push({ player, season: await app.must("player_season", { uid: player.uid }) });
  }
  const row = (season, kind) => season.rows.find((one) => one.kind === kind);
  const apart = seasons.filter(({ season }) => {
    const parts = COMPETITIONS.map((kind) => row(season, kind)).filter(Boolean);
    return COUNTS.some((count) => parts.reduce((sum, part) => sum + part[count], 0) !== row(season, "club")?.[count]);
  });
  report.check("each player's competitions add up to all of them", apart.length === 0,
    apart.length ? apart.map(({ player }) => player.name).join(", ") : `${seasons.length} players`);
  report.check("the best performers are placed in a league, with figures better than most",
    seasons.every(({ season: { league } }) => league?.enough && league.performance >= 90 && league.peers >= 5 &&
      league.figures.every((one) => one.percentile === null || (one.percentile >= 0 && one.percentile <= 100))),
    seasons.slice(0, 3).map(({ player, season }) => `${player.name} ${season.league?.performance} of ${season.league?.peers}`).join(", "));

  // One whose league the game counts in full, if any is among them.
  const { player, season } = seasons.find((one) => one.season.league?.detailed) ?? seasons[0];
  const { league } = season;
  const said = probe.run(["season", player.uid]);
  const theirs = new Map([...said.matchAll(/^\s+[* ] (\w+)\s+(-?[\d.]+|-)\s+average\s+(-?[\d.]+|-)\s+better than (\d+|-)/gm)]
    .map(([, key, value, average, percentile]) => [key, [value, average, percentile]]));
  const two = (value) => (value === null ? "-" : value.toFixed(2));
  // A match of the game's own may have been played between the two reads: no figure is held to that.
  const differ = league.figures.filter(({ key, value, average, percentile }) => {
    const probed = theirs.get(key);
    const ours = [two(value), two(average), percentile === null ? "-" : String(percentile)];
    return !probed || ours.some((one, i) => one !== probed[i] && Math.abs(Number(one) - Number(probed[i])) > 0.011);
  });
  report.check("the probe reads the same figures", theirs.size === league.figures.length && differ.length === 0,
    `${player.name}: ${theirs.size} of ${league.figures.length}` + (differ.length ? `; ${differ.map((d) => d.key).join(", ")}` : ""));

  // His profile: the tab, its table, its radar and the figures the button adds.
  await app.openTab("Players");
  await app.setInput(`${VIS}(".search input")`, String(player.uid));
  const line = `[...document.querySelectorAll("table.grid tbody tr")].find((tr) => tr.getClientRects().length > 0 &&
    tr.querySelector(".col-name .name")?.textContent === ${JSON.stringify(player.name)})`;
  await app.waitFor(line, "his row");
  await sleep(500);
  await app.click(line, "his row");
  await app.profileTab("Statistics");
  const panel = `${VIS}(".profile .season-standing")`;
  await app.waitFor(panel, "his place in the league", 15000);
  const shown = await app.js(`(() => {
    const at = ${panel};
    const matches = document.querySelector(".profile .season-table");
    return {
      kinds: [...matches.querySelectorAll("tbody tr")].map((tr) => tr.dataset.kind),
      figures: at.querySelectorAll(".season-figures tbody tr").length,
      spokes: at.querySelectorAll(".season-radar .radar-spoke").length,
      places: [...at.querySelectorAll(".season-places dd")].map((dd) => dd.textContent.trim()),
      overflow: matches.scrollWidth - matches.parentElement.clientWidth,
    };
  })()`);
  const main = league.figures.filter((one) => one.main);
  const competitions = season.rows.filter((one) => COMPETITIONS.includes(one.kind)).length;
  report.check("the Statistics tab lists his matches by kind",
    shown.kinds.join() === season.rows.map((one) => one.kind).filter((kind) => kind !== "club" || competitions > 1).join(),
    shown.kinds.join(", "));
  report.check("and his key figures, each a corner of the radar", shown.figures === main.length &&
    shown.spokes === main.filter((one) => one.percentile !== null).length, `${shown.figures} figures, ${shown.spokes} corners`);
  report.check("and how he plays beside what he costs",
    shown.places[0]?.includes(String(league.performance)), shown.places.join(" / "));
  report.check("the table of matches fits the panel", shown.overflow <= 0, `${shown.overflow}px over`);
  await app.shot("season-profile");
  await app.click(`${panel}.querySelector(".role-fit-more")`, "Show all");
  await app.waitFor(`${panel}.querySelectorAll(".season-figures tbody tr").length === ${league.figures.length}`, "every figure", 5000)
    .catch(() => {});
  report.check("Show all lists every figure",
    (await app.js(`${panel}.querySelectorAll(".season-figures tbody tr").length`)) === league.figures.length,
    `${league.figures.length}`);
  // The next profile opens on the tab left here, and its table would count among the rows of the list beside it.
  await app.profileTab("Overview");
  await app.setInput(`${VIS}(".search input")`, "");
}

/** Who plays best for what he costs: the command's order and conditions, and the section showing its answer. */
async function valueForMoney(app, report) {
  const [own] = await humanClubs(app);
  if (own === undefined) {
    const none = await app.invoke("performers", { request: {} });
    report.check("without a club of the user's there is nobody to buy for", !none.ok, JSON.stringify(none.error ?? null));
    return;
  }
  const request = {
    group: null, league: null, ownLevel: true, maxAge: null, maxValue: null, withinBudget: false, order: "price", limit: 50,
  };
  const { answer, took } = await timed(() => app.must("performers", { request }));
  report.check(`the players who play best for their value come within ${SOON} ms`, took <= SOON,
    `${answer.found} found in ${took} ms, ${answer.leagues.length} leagues`);
  const gap = (one) => one.performance - one.price;
  report.check("the widest gap between how one plays and what he costs is first", answer.players.length > 0 &&
    answer.players.every((one, i) => one.price !== null && (i === 0 || gap(one) <= gap(answer.players[i - 1]))),
    answer.players.slice(0, 4).map((one) => `${one.player.name} ${one.performance}/${one.price}`).join(", "));
  const ours = new Set((await clubPlayers(app, { uid: own }, 1000)).map((p) => p.uid));
  report.check("nobody of the user's own club", answer.players.every((one) => !ours.has(one.player.uid)));

  const by = async (change) => (await app.must("performers", { request: { ...request, ...change } })).players;
  const paid = await by({ order: "wage" });
  report.check("by the wage, the widest gap to what one earns is first",
    paid.every((one, i) => one.pay !== null &&
      (i === 0 || one.performance - one.pay <= paid[i - 1].performance - paid[i - 1].pay)),
    paid.slice(0, 3).map((one) => `${one.player.name} ${one.performance}/${one.pay}`).join(", "));
  const [oldest, dearest] = [23, 2_000_000];
  const young = await by({ group: "striker", maxAge: oldest, maxValue: dearest });
  report.check("the conditions hold: strikers of 23 or younger worth 2 million at most",
    young.every((one) => one.group === "striker" && one.player.age <= oldest && one.value <= dearest),
    `${young.length} players`);
  const [first] = answer.players;
  const there = await by({ league: first.leagueUid });
  report.check("a league picked shows its players alone", there.length > 0 && there.every((one) => one.leagueUid === first.leagueUid),
    `${there.length} of ${first.league}`);

  await openSection(app, "performers");
  const rows = `[...document.querySelectorAll(".performer-grid tbody tr[data-uid]")]`;
  await app.waitFor(`${rows}.length > 0`, "the players", 30000);
  const listed = await app.js(`${rows}.map((tr) => Number(tr.dataset.uid))`);
  report.check("the section lists who the command finds, in its order",
    listed.length === answer.players.length && listed.every((uid, i) => uid === answer.players[i].player.uid),
    `${listed.length} rows`);
  const over = await app.js(`(() => { const t = document.querySelector(".performer-grid"); return t.scrollWidth - t.parentElement.clientWidth; })()`);
  report.check("its table fits the window", over <= 0, `${over}px over`);
  await app.shot("season-value-for-money");
}
