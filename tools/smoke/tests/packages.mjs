// Scenarios and packages of changes made to be shared (packages.rs and scenarios.rs in the core): each scenario made to
// order and worked out for the save, the window that shows one, texts that are no package refused, and one kept, exported
// and deleted. That much writes nothing to the game. With --writes, a package with a part of every kind (a league's
// limits on foreign players, one club's budget, a step for its players) is applied from the window and undone there; and
// the same changes, made into a package from the log, are written again from its text, as another career would get them.
// The probe reads the game each time.
import { existsSync, readFileSync } from "node:fs";
import { sleep } from "../lib/app.mjs";
import { clubPlayers, clubsWithMoney } from "../lib/witness.mjs";
import { probeRules } from "./rules.mjs";

export const name = "packages";
export const writes = false;

const SCENARIOS = ["openLeague", "healthyClubs", "equalBudgets", "youngStars", "lowerLeagueYouth", "goldenGeneration"];
/** The longest a scenario may take to work out, the first with the squad rules' read in it, in milliseconds. */
const LONGEST = 20000;
/** A limit no squad comes to. */
const NO_LIMIT = 99;
const NAME = "Smoke package";
const COPY = "Smoke package again";
const BUDGET = "finance.transfer_budget";
const CROSSING = "attribute.crossing";

const DIALOG = `document.querySelector(".packages-dialog")`;
const inDialog = (selector) => `${DIALOG}?.querySelector(${JSON.stringify(selector)})`;
const isForeign = (rule) => /foreign|^non_ee?[cu]_|international_players/.test(rule ?? "");

export async function run({ app, report, probe, connection, writes: mayWrite }) {
  const kept = await app.must("packages");
  report.check("no package of this test is kept yet", !kept.some((one) => [NAME, COPY].includes(one.name)));
  const limited = await app.must("limited_competitions");
  await scenarios(app, report, probe, limited);
  await inWindow(app, report);
  await refused(app, report);
  await keeping(app, report);
  const log = await app.must("change_log");
  report.check("nothing was written so far", !log.some((change) => change.origin), `${log.length} changes`);

  if (!mayWrite) {
    report.skip("applying a package", "writes to the game: run with --writes, on a save you can lose");
  } else if (!connection.editable) {
    report.skip("applying a package", "the game cannot be written to");
  } else {
    try {
      await applied(app, report, probe, limited);
    } finally {
      for (const one of [NAME, COPY]) await app.invoke("delete_package", { name: one });
    }
  }
  const after = await app.must("packages");
  report.check("the packages kept before are the ones kept now", JSON.stringify(after) === JSON.stringify(kept));
}

const plan = async (app, made) => {
  const start = Date.now();
  const preview = await app.must("plan_package", { package: made });
  return { preview, took: Date.now() - start };
};

/** Every scenario with its usual number, for the nation the user's club is in: what it plans is what it says. */
async function scenarios(app, report, probe, limited) {
  const asks = await app.must("scenarios");
  report.check("the scenarios there are", asks.map((one) => one.scenario).join() === SCENARIOS.join(), asks.length);
  const places = await app.must("package_places");
  const nation = places.nations.find((one) => one.uid === places.nation) ?? places.nations[0];
  report.check("the nations and leagues to choose from hold the user's own",
    places.nations.length > 50 && places.leagues.length > 100 &&
      (places.league === null || places.leagues.some((one) => one.uid === places.league)),
    `${places.nations.length} nations, ${places.leagues.length} leagues; ${nation.name}`);

  /** What each change of a scenario's values must be, given the number it was ordered with. */
  const right = {
    healthyClubs: (row) => row.field.startsWith("finance.") && row.new > row.old,
    equalBudgets: (row, amount) => row.field.startsWith("finance.") && row.new === amount && row.old !== amount,
    youngStars: (row) => row.field === "date_of_birth" && row.new > row.old,
    lowerLeagueYouth: (row, amount) => row.field.startsWith("facilities.youth") && row.new === amount && row.old < amount,
    goldenGeneration: (row) => row.new > row.old,
  };
  for (const ask of asks) {
    const order = { scenario: ask.scenario };
    if (ask.place === "competition") {
      if (limited.length === 0) {
        report.skip(ask.scenario, "no competition here has a limit on foreign players the editor changes");
        continue;
      }
      order.place = { competition: { uid: limited[0].uid, name: limited[0].name } };
    } else if (ask.place !== null) {
      order.place = { nation };
    }
    const amount = ask.amount?.usual;
    if (amount !== undefined) order.amount = amount;
    const made = await app.must("order_scenario", { order });
    const { preview, took } = await plan(app, { ...made, name: ask.scenario });
    const rows = preview.parts.flatMap((part, at) => part.rows.map((row) => ({ ...row, entity: made.parts[at].entity })));
    const rules = preview.parts.flatMap((part) => part.rules);
    const fine = ask.scenario === "openLeague"
      ? rules.every((rule) => isForeign(rule.kindName) && rule.new === NO_LIMIT && rule.old < NO_LIMIT) && rows.length === 0
      : rules.length === 0 && rows.every((row) => right[ask.scenario](row, amount));
    report.check(`${ask.scenario} changes what it says and nothing else`,
      fine && preview.changes === preview.parts.reduce((sum, part) => sum + part.changes, 0) && took <= LONGEST,
      `${preview.changes} changes, ${JSON.stringify(preview.affected)}, ${took} ms`);
    // The plan starts from the values the game holds.
    const [first] = rows;
    if (first && first.entity !== "nationalTeam") {
      const held = probe.get(first.entity, first.uid, [first.field])[first.field];
      report.check(`its first change starts from what the game holds`, held === first.old, `${first.name} ${first.field} ${held}`);
    }
  }

  const refusals = [
    ["a scenario without its place", "order_scenario", { order: { scenario: "openLeague" } }, "package.noPlace"],
    ["a number out of its range", "order_scenario", { order: { scenario: "youngStars", amount: 500 } }, "package.amount"],
    ["an outdated preview", "apply_package", { id: 0 }, "package.outOfDate"],
  ];
  for (const [what, command, args, code] of refusals) {
    const answer = await app.invoke(command, args);
    report.check(`${what} is refused`, !answer.ok && answer.error?.code === code, JSON.stringify(answer.error?.code ?? answer.value));
  }
}

/** Opens the dialog from the command palette. */
async function open(app) {
  await app.chord("k");
  await app.waitFor(`document.querySelector(".palette input")`, "the palette");
  await app.setInput(`document.querySelector(".palette input")`, "packages");
  const option = `[...document.querySelectorAll(".palette-option")].find((o) => o.textContent.includes("Scenarios and packages…"))`;
  await app.waitFor(option, "Scenarios and packages in the palette");
  await app.click(option, "Scenarios and packages in the palette");
  await app.waitFor(inDialog(".package-list li[data-scenario]"), "the scenarios");
}

const summary = (app) =>
  app.waitFor(`(() => { const s = ${inDialog(".mass-summary")}?.textContent; return s && !s.includes("Working") ? s : null; })()`,
    "what it comes to", LONGEST);

/** One scenario in the window: its changes, its number and what another number comes to; Escape goes back, then closes. */
async function inWindow(app, report) {
  await open(app);
  const listed = await app.js(`[...${DIALOG}.querySelectorAll("li[data-scenario]")].map((li) => li.dataset.scenario)`);
  report.check("the window lists the scenarios and a template for many", listed.join() === [...SCENARIOS, "template"].join(), listed.join());
  await app.shot("packages-list");
  await app.click(inDialog(`li[data-scenario="youngStars"] .package-open`), "Stars at 18");
  const many = await summary(app);
  await app.shot("packages-scenario");
  await app.setInput(inDialog("input[name=amount]"), 200);
  await sleep(600);
  const few = await summary(app);
  report.check("another number is worked out anew", many !== few, `${many}; then ${few}`);
  await app.setInput(inDialog("input[name=amount]"), 900);
  await app.waitFor(inDialog(".note.error"), "the note on the number");
  report.check("a number out of range cannot be applied", await app.js(`${inDialog(".package-apply")}.disabled`));
  await app.press("Escape");
  await app.waitFor(`${DIALOG}?.dataset.face === "list"`, "the list again");
  await app.press("Escape");
  await app.waitFor(`!${DIALOG}`, "the dialog closed");
}

/** Texts that are no package, or say what this version does not know. */
async function refused(app, report) {
  const part = { entity: "player", steps: [{ field: CROSSING, add: 1 }] };
  const cases = [
    ["a text that is no package", `{ "name": "x" }`, "package.notOne"],
    ["a package of a later version", JSON.stringify({ fmlibrePackage: 2, name: "x", parts: [part] }), "package.unknownPart"],
    ["a part there is not", JSON.stringify({ fmlibrePackage: 1, name: "x", parts: [{ ...part, planet: "Mars" }] }), null],
    ["a field there is not", JSON.stringify({ fmlibrePackage: 1, name: "x", parts: [{ ...part, steps: [{ field: "nothing", add: 1 }] }] }), null],
    ["a package with nothing in it", JSON.stringify({ fmlibrePackage: 1, name: "x", parts: [] }), "package.empty"],
  ];
  for (const [what, text, code] of cases) {
    const answer = await app.invoke("read_package", { text });
    report.check(`${what} is refused`, !answer.ok && (code === null || answer.error?.code === code), JSON.stringify(answer.error ?? answer.value));
  }
}

/** One kept, exported, and deleted. */
async function keeping(app, report) {
  const made = { name: NAME, about: "For a test.", parts: [{ entity: "player", among: { myClubs: true }, steps: [{ field: CROSSING, add: 1 }] }] };
  const kept = await app.must("keep_package", { package: made });
  report.check("a package is kept as it was made",
    JSON.stringify(kept.find((one) => one.name === NAME)?.parts[0].steps) === JSON.stringify(made.parts[0].steps), JSON.stringify(kept.at(-1)));
  const again = await app.invoke("keep_package", { package: made });
  report.check("its name is taken then", !again.ok && again.error?.code === "package.taken", JSON.stringify(again.error?.code));
  const text = await app.must("package_text", { name: NAME });
  const written = await app.must("export_package", { name: NAME });
  report.check("Export writes the text it is shared as to a file",
    existsSync(written.path) && readFileSync(written.path, "utf8").trim() === text.trim() && JSON.parse(text).fmlibrePackage === 1, written.file);
  const read = await app.must("read_package", { text });
  report.check("and that text reads back as the package", read.name === NAME && read.about === made.about && read.parts.length === 1);
  const left = await app.must("delete_package", { name: NAME });
  report.check("it is deleted", !left.some((one) => one.name === NAME));
}

/**
 * A package of three parts for a club no human manages and a league with limits on foreign players: applied and undone
 * in the window, then once more from a text made of the logged changes.
 */
async function applied(app, report, probe, limited) {
  const [, , club] = await clubsWithMoney(app, 3);
  const squad = await clubPlayers(app, club, 100);
  // A league whose limits the save keeps, so that the probe reads both the list and the nation's rules.
  const { competitions } = await app.must("competition_rules", { again: false });
  const league = limited.map(({ uid }) => competitions.find((one) => one.uid === uid))
    .find((one) => one?.current.some((rule) => isForeign(rule.name) && rule.compare < 0 && rule.source !== null && rule.value < NO_LIMIT));
  const budget = probe.get("club", club.uid, [BUDGET])[BUDGET];
  const sample = squad.slice(0, 4);
  const read = () => ({
    rules: league ? probeRules(probe, league.uid) : null,
    budget: probe.get("club", club.uid, [BUDGET])[BUDGET],
    crossing: sample.map(({ uid }) => probe.get("player", uid, [CROSSING])[CROSSING]),
  });
  const before = read();
  report.note(`${club.name}, a budget of ${budget}; ${league ? `${league.name}'s limits on foreign players` : "no league with limits the save keeps"}`);

  const made = {
    name: NAME,
    about: "For a test.",
    parts: [
      ...(league ? [{ competition: { uid: league.uid, name: league.name }, rule: "foreigners", atMost: NO_LIMIT }] : []),
      { entity: "club", each: [{ uid: club.uid, name: club.name, values: { [BUDGET]: budget + 1_000_000 } }] },
      { entity: "player", among: { clubs: [{ uid: club.uid, name: club.name }] }, steps: [{ field: CROSSING, add: 1 }] },
    ],
  };
  await app.must("keep_package", { package: made });

  /** Whether what the probe reads is what the package gives. */
  const given = (now) =>
    now.budget === budget + 1_000_000 &&
    now.crossing.every((value, i) => value === Math.min(100, before.crossing[i] + 5)) &&
    (league === undefined || ["current", "next"].every((season) => (now.rules[season] ?? []).every((rule, i) => {
      const was = before.rules[season][i];
      const [limit, , kind] = was.key.split("|");
      const lifted = limit === "at most" && isForeign(kind) && !/wage|^squad_size/.test(kind) && was.saved !== null;
      return rule.value === (lifted ? NO_LIMIT : was.value) && rule.saved === (lifted ? NO_LIMIT : was.saved);
    })));
  const said = (now) => `budget ${now.budget}, crossing ${now.crossing.join(", ")}` +
    (now.rules ? `, limits ${now.rules.current.map((rule) => rule.key).filter((key) => isForeign(key.split("|")[2])).join(" ")}` : "");

  await open(app);
  await app.click(inDialog(`li[data-name="${NAME}"] .package-open`), "the package");
  const line = await summary(app);
  const rows = await app.js(`${DIALOG}.querySelectorAll(".package-part").length`);
  report.check("the window shows each part of it", rows === made.parts.length, line);
  await app.shot("packages-parts");
  await app.click(inDialog(".package-apply"), "Apply");
  await app.waitFor(inDialog(".package-undo"), "the package applied", 60000);
  const outcome = await app.js(`${inDialog(".mass-result")}.textContent`);
  let now = read();
  report.check("applied, the probe reads what it gives", given(now), `${outcome}: ${said(now)}`);

  const logged = (await app.must("change_log")).filter((change) => change.origin?.name === NAME);
  const batches = new Set(logged.map((change) => change.batch));
  report.check("its changes are logged as one, under its name",
    logged.length > 2 && batches.size === 1 && logged.every((change) => change.origin.kind === "package"), `${logged.length} changes`);
  const again = await app.must("package_of_changes", { ids: logged.map((change) => change.id) });
  // A league may limit foreign players by several rules, each a part of its own.
  const limits = again.package.parts.filter((part) => part.competition).length;
  report.check("a package made of them has them all",
    again.left === 0 && again.package.parts.length === limits + 2 && limits > 0 === (league !== undefined),
    `${again.package.parts.length} parts, ${limits} of them limits, ${again.left} left out, ${again.newgens} newgens`);

  await app.click(inDialog(".package-undo"), "Undo this package");
  await app.waitFor(`${inDialog(".mass-result")}?.textContent.includes("Undid")`, "the undo", 60000);
  now = read();
  report.check("undone in the window, the probe reads the old values again", JSON.stringify(now) === JSON.stringify(before), said(now));
  await app.shot("packages-undone");
  await app.click(inDialog(".package-back"), "Back");
  await app.waitFor(`${DIALOG}?.dataset.face === "list"`, "the list");
  await app.click(inDialog(".mass-close"), "Close");
  await app.waitFor(`!${DIALOG}`, "the dialog closed");

  // As another career would get it: through the text, by the UIDs and the dates of birth in it.
  await app.must("keep_package", { package: { ...again.package, name: COPY } });
  const copy = await app.must("read_package", { text: await app.must("package_text", { name: COPY }) });
  const { preview } = await plan(app, copy);
  report.check("its text comes to the same changes", preview.changes === logged.length && preview.parts.every((part) => part.missingCount === 0),
    `${preview.changes} of ${logged.length}`);
  const done = await app.must("apply_package", { id: preview.id });
  now = read();
  report.check("and gives the same values", done.failed.length === 0 && done.applied === logged.length && given(now), said(now));
  const undone = await app.must("undo_batch", { batch: done.batch });
  now = read();
  report.check("undone, the probe reads the old values again",
    undone.failed.length === 0 && JSON.stringify(now) === JSON.stringify(before), said(now));

  // Someone else of the same UID, as a newgen is in another career, is not who is meant.
  const people = copy.parts.find((part) => part.entity === "player");
  const [first] = people.each;
  const { preview: other } = await plan(app, { name: COPY, parts: [{ ...people, each: [{ ...first, born: first.born - 10000 }] }] });
  report.check("a player of that UID born on another day is not changed", other.changes === 0 && other.parts[0].missingCount === 1,
    JSON.stringify(other.parts[0].missing));
}
