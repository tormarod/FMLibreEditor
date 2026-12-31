// The career's automations (automations.rs in the core and in the app), on copies of the app with a data folder of their
// own: what cannot be kept refused, the next day of each kind, one that tells of contracts running by itself once the
// game stands still, and only once; the window that makes one, starts and stops it and deletes it; and what a restart
// finds. That much writes nothing to the game. With --writes, one that gives a club money and one that looks after the
// user's own first team run and are undone, and one ends the freezes on its day. The probe reads the game each time.
import { rmSync } from "node:fs";
import { join } from "node:path";
import { App, sleep } from "../lib/app.mjs";
import { clubPlayers, clubsWithMoney, humanClubs, topClubs } from "../lib/witness.mjs";

export const name = "automations";
export const writes = false;

/** The longest until one that is due has run, in milliseconds: the game may have to be on the same day for a while. */
const SOON = 120000;
/** Long enough for the app to have looked several times whether one is due. */
const LOOKS = 9000;
const STARTERS = 6;
const BUDGET = "finance.transfer_budget";
const GIFT = 1_000_000;
const CONDITION = "condition";

const DIALOG = `document.querySelector(".automations-dialog")`;
const inDialog = (selector) => `${DIALOG}?.querySelector(${JSON.stringify(selector)})`;

const number = ({ year, month, day }) => year * 10000 + month * 100 + day;
const plus = ({ year, month, day }, days) => {
  const date = new Date(Date.UTC(year, month - 1, day + days));
  return { year: date.getUTCFullYear(), month: date.getUTCMonth() + 1, day: date.getUTCDate() };
};
/** 0 for Monday to 6 for Sunday. */
const weekday = ({ year, month, day }) => (new Date(Date.UTC(year, month - 1, day)).getUTCDay() + 6) % 7;

const REFRESH = { do: "team", steps: ["refresh"] };
/** A year: most contracts end with the season, and one of them is wanted whatever the day. */
const CONTRACTS = { do: "contracts", months: 12 };
/** Fewer days than those months ever have. */
const WITHIN = 360;
const DAILY = { on: "day" };

export async function run({ app, report, probe, connection, writes: mayWrite }) {
  const today = connection.gameDate;
  const [mine] = await humanClubs(app);
  if (mine === undefined || today == null) {
    report.skip("automations", "the user manages no club in this save, or it has no date");
    return;
  }
  const data = join(app.folder, "automations-data");
  rmSync(data, { recursive: true, force: true });
  const start = (port, folder) =>
    App.start({ exe: app.exe, port: app.port + port, folder: join(app.folder, folder), env: { FMLIBRE_DATA: data } });
  let copy;
  try {
    copy = await start(2, "automations-first");
    await copy.connect();
    const empty = await copy.must("automations");
    report.check("a career starts with none", empty.kept && empty.club && empty.automations.length === 0 && number(empty.today) === number(today),
      JSON.stringify(empty));
    await refused(copy, report, today);
    await nextDays(copy, report, today, mine);
    await contracts(copy, report, today, mine);
    await inWindow(copy, report);
    if (!mayWrite) {
      report.skip("automations that change the game", "writes to the game: run with --writes, on a save you can lose");
    } else if (!connection.editable) {
      report.skip("automations that change the game", "the game cannot be written to");
    } else {
      await money(copy, report, probe);
      await team(copy, report, probe, mine);
      await unfreezing(copy, report, today);
    }
    const kept = await copy.must("automations");
    report.check("no errors in the first copy's console", copy.consoleProblems.length === 0, copy.consoleProblems.slice(0, 3).join(" || "));
    copy.close();
    copy = null;

    copy = await start(4, "automations-second");
    await copy.connect();
    const again = await copy.must("automations");
    if (kept.automations.length === 0) {
      report.skip("a restart finds them", "none was kept");
    } else {
      const same = ({ automations }) => JSON.stringify(automations.map(({ id, name, when, job, runs }) => ({ id, name, when, job, runs })));
      report.check("a restart finds them, with their history", same(again) === same(kept),
        again.automations.map((one) => `${one.name}: ${one.runs.length} runs`).join(", "));
      report.check("on where the save's file is known, and off where it is not",
        again.automations.every((one) => one.on === (again.fileKnown && kept.automations.find(({ id }) => id === one.id).on)), `file known: ${again.fileKnown}`);
    }
    for (const { id } of again.automations) await copy.must("delete_automation", { id });
    report.check("they are deleted", (await copy.must("automations")).automations.length === 0);
    report.check("no errors in the second copy's console", copy.consoleProblems.length === 0, copy.consoleProblems.slice(0, 3).join(" || "));
  } finally {
    copy?.close();
  }
}

/** Those that cannot be kept, each refused by its reason, and none kept. */
async function refused(app, report, today) {
  const keep = (field, value) => ({ do: "keep", field, limit: "atLeast", value });
  const cases = [
    ["one without a name", { name: " ", when: DAILY, job: REFRESH }, "automation.noName"],
    ["one with nothing to do", { name: "x", when: DAILY, job: { do: "team", steps: [] } }, "automation.noSteps"],
    ["a boost on a day without a match", { name: "x", when: DAILY, job: { do: "team", steps: ["boost"] } }, "automation.noSteps"],
    ["one on a day that is over", { name: "x", when: { on: "date", date: plus(today, -1) }, job: REFRESH }, "automation.past"],
    ["contracts too far ahead", { name: "x", when: DAILY, job: { do: "contracts", months: 99 } }, "automation.number"],
    ["no money", { name: "x", when: DAILY, job: { do: "money", field: BUDGET, amount: 0 } }, "automation.number"],
    ["a value there is not", { name: "x", when: DAILY, job: keep("nothing", 1) }, null],
    ["a value out of its range", { name: "x", when: DAILY, job: keep("personality.professionalism", 99) }, null],
    ["an edit of one there is not", { id: 99, name: "x", when: DAILY, job: REFRESH }, "automation.none"],
  ];
  for (const [what, draft, code] of cases) {
    const answer = await app.invoke("keep_automation", { draft });
    report.check(`${what} is refused`, !answer.ok && (code === null || answer.error?.code === code), JSON.stringify(answer.error?.code ?? answer.value));
  }
  report.check("none of them is kept", (await app.must("automations")).automations.length === 0);
}

/** The next day of one of each kind of day, and what each kind of job would come to. */
async function nextDays(app, report, today, mine) {
  const plan = async (when, job, whom = {}) => app.must("plan_automation", { draft: { name: "x", when, job, whom } });
  const said = (date) => (date ? number(date) : "none");
  const day = weekday(today);
  const tomorrow = (day + 1) % 7;
  const next = await app.must("next_match", { club: mine, team: 0 });
  const { today: plays } = await app.must("match_day", { club: mine, team: 0 });
  const later = plus(today, 40);
  const cases = [
    ["every day", DAILY, today],
    ["on today's day of the week", { on: "weekday", day }, today],
    ["on tomorrow's", { on: "weekday", day: tomorrow }, plus(today, 1)],
    ["on one day", { on: "date", date: later }, later],
    ["on match days", { on: "match" }, plays ? today : next?.day],
  ];
  for (const [what, when, wanted] of cases) {
    const { next: found, count } = await plan(when, REFRESH);
    report.check(`one ${what} runs next when it should`, said(found) === said(wanted) && count > 10, `${said(found)}, ${count} players`);
  }
  const season = await plan({ on: "season" }, REFRESH);
  const inDays = (Date.UTC(season.next.year, season.next.month - 1, season.next.day) - Date.UTC(today.year, today.month - 1, today.day)) / 864e5;
  report.check("one at the start of every season runs within a year, on a day of the season's", inDays >= 0 && inDays <= 366, said(season.next));

  const [club] = await clubsWithMoney(app, 1);
  const whom = { clubs: [{ uid: club.uid, name: club.name }] };
  const gift = await plan(DAILY, { do: "money", field: BUDGET, amount: GIFT }, whom);
  const [row] = gift.changes.parts[0].rows;
  report.check("one that gives money says how much there is, and will be", gift.changes.changes === 1 && row.uid === club.uid && row.new === row.old + GIFT,
    `${club.name}: ${row?.old} → ${row?.new}`);
  const young = await plan(DAILY, { do: "keep", field: "personality.professionalism", limit: "atLeast", value: 12, toAge: 17 }, whom);
  const part = young.changes.parts[0];
  const squad = new Map((await clubPlayers(app, club, 500)).map((player) => [player.uid, player]));
  report.check("one that keeps a value has those of the age and below it alone",
    part.rows.every((change) => change.new === 12 && change.old < 12 && (squad.get(change.uid)?.age ?? 0) <= 17), `${young.changes.changes} of ${part.found}`);
}

/** Waits until the automation `id` has more than `runs` runs. */
async function untilRun(app, id, runs = 0) {
  const end = Date.now() + SOON;
  while (Date.now() < end) {
    const found = (await app.must("automations")).automations.find((one) => one.id === id);
    if (found.runs.length > runs) return found;
    await sleep(500);
  }
  throw new Error("the automation did not run by itself");
}

/** One that tells of contracts: it runs by itself, tells of those that end in time and of each once. */
async function contracts(app, report, today, mine) {
  // The user's club may have no contract that runs out: the best known club that has one tells more.
  const limit = number(plus(today, WITHIN));
  let found = null;
  for (const club of await topClubs(app, 40)) {
    const ending = (await clubPlayers(app, club, 500)).filter(({ contractExpires: ends }) => ends && number(ends) >= number(today) && number(ends) < limit);
    if (ending.length > 0) {
      found = { club, ending };
      break;
    }
  }
  if (!found) {
    report.skip("contracts running out", "none of the best known clubs has one within a year");
    return;
  }
  const { club, ending } = found;
  const news = await app.must("automation_news");
  const draft = { name: "Smoke contracts", when: DAILY, job: CONTRACTS, whom: { clubs: [{ uid: club.uid, name: club.name }] } };
  const { automations: [made] } = await app.must("keep_automation", { draft });
  const began = Date.now();
  const ran = await untilRun(app, made.id);
  const [run] = ran.runs;
  report.check("one that is due runs by itself once the game stands still", run.count > 0 && number(run.date) === number(today),
    `after ${Math.round((Date.now() - began) / 1000)} s: ${run.count} contracts`);
  const told = new Set(run.players.map((player) => player.uid));
  report.check("it tells of the contracts of its club that end in time",
    ending.every((player) => told.has(player.uid) || run.count > told.size) &&
      run.players.every((player) => player.club === club.name && player.amount >= number(today)),
    `${club.name}: ${run.players.map((player) => `${player.name} ${player.amount}`).slice(0, 4).join(", ")}`);
  const { notices } = await app.must("watch_lists");
  report.check("as a notice under its name", notices.some((notice) => notice.by === draft.name && notice.kind === "contracts" && notice.count === run.count),
    notices.map((notice) => `${notice.by ?? notice.list}: ${notice.count}`).join(", "));
  report.check("the window is told that there is news", (await app.must("automation_news")) !== news);
  await sleep(LOOKS);
  const still = (await app.must("automations")).automations.find((one) => one.id === made.id);
  report.check("it does not run again that day, and next tomorrow", still.runs.length === 1 && number(still.next) === number(plus(today, 1)),
    `${still.runs.length} runs, next ${number(still.next)}`);
  const { run: byHand } = await app.must("run_automation", { id: made.id });
  report.check("run once more by hand, it has nothing new to tell", byHand.count === 0 && byHand.changed === 0, JSON.stringify(byHand));
}

/** Opens the window from the command palette. */
async function open(app) {
  await app.chord("k");
  await app.waitFor(`document.querySelector(".palette input")`, "the palette");
  await app.setInput(`document.querySelector(".palette input")`, "automations");
  const option = `[...document.querySelectorAll(".palette-option")].find((o) => o.textContent.includes("Automations…"))`;
  await app.waitFor(option, "Automations in the palette");
  await app.click(option, "Automations in the palette");
  await app.waitFor(inDialog(".package-open:not([disabled])"), "the window");
}

const rows = (app) =>
  app.js(`[...${DIALOG}.querySelectorAll(".automation-list li")].map((li) => ({ id: Number(li.dataset.automation), on: li.querySelector("input").checked, text: li.textContent }))`);

/** The window: one made from a ready-made one, on a day to come, started and stopped with one click, and deleted. */
async function inWindow(app, report) {
  const before = (await app.must("automations")).automations.length;
  await open(app);
  const ready = await app.js(`${DIALOG}.querySelectorAll("li[data-starter]").length`);
  report.check("the window lists the ready-made ones and the career's", ready === STARTERS && (await rows(app)).length === before, `${ready}, ${before}`);
  await app.shot("automations-list");
  await app.click(inDialog(`li[data-starter="unfreeze"] .package-open`), "Unfreeze on a day");
  await app.waitFor(`${inDialog(".automation-plan")}?.textContent.length > 20 && !${inDialog(".automation-plan.stale")}`, "what it comes to");
  await app.shot("automations-form");
  await app.click(inDialog(".automation-save:not([disabled])"), "Save");
  await app.waitFor(`${DIALOG}?.dataset.face === "list" && ${DIALOG}.querySelectorAll(".automation-list li").length === ${before + 1}`, "it in the list");
  const made = (await rows(app)).at(-1);
  report.check("one made in the window is on", made.on, made.text);

  const line = `li[data-automation="${made.id}"]`;
  await app.click(inDialog(`${line} input`), "its switch");
  await app.waitFor(`${inDialog(`${line} input`)}?.checked === false && !${DIALOG}.getAttribute("aria-busy")`, "it off");
  report.check("one click stops it", (await app.must("automations")).automations.find((one) => one.id === made.id).on === false);
  await app.click(inDialog(`${line} input`), "its switch");
  await app.waitFor(`${inDialog(`${line} input`)}?.checked === true && !${DIALOG}.getAttribute("aria-busy")`, "it on");
  await app.click(inDialog(".automation-stop"), "Stop all");
  await app.waitFor(`!${inDialog(".automation-stop")}`, "all off");
  report.check("one click stops them all", (await app.must("automations")).automations.every((one) => !one.on));

  await app.click(inDialog(`${line} .automation-open`), "the one made");
  await app.click(inDialog(".automation-delete"), "Delete");
  await app.waitFor(inDialog(".template-confirm"), "the question");
  await app.click(inDialog(".template-confirm"), "Delete, yes");
  await app.waitFor(`${DIALOG}?.dataset.face === "list"`, "the list");
  report.check("it is deleted after a question", (await rows(app)).length === before, `${(await rows(app)).length} left`);
  await app.press("Escape");
  await app.waitFor(`!${DIALOG}`, "the window closed");
}

/** One that gives a club money: run by itself, logged under its name, undone in the window. */
async function money(app, report, probe) {
  const [, , club] = await clubsWithMoney(app, 3);
  const budget = () => probe.get("club", club.uid, [BUDGET])[BUDGET];
  const before = budget();
  const draft = { name: "Smoke money", when: DAILY, job: { do: "money", field: BUDGET, amount: GIFT }, whom: { clubs: [{ uid: club.uid, name: club.name }] } };
  const { id } = (await app.must("keep_automation", { draft })).automations.at(-1);
  const { runs: [run], written } = await untilRun(app, id);
  report.check("one that gives a club money does so by itself, once", run.changed === 1 && budget() === before + GIFT, `${club.name}: ${before} → ${budget()}`);
  const logged = (await app.must("change_log")).filter((change) => change.origin?.kind === "automation" && change.origin.run === run.at);
  report.check("its change is logged under its name", logged.length === 1 && logged[0].origin.name === draft.name && logged[0].batch === written[0]?.batch,
    JSON.stringify(logged[0]?.origin));
  await app.waitFor(`document.querySelector(".watch-toast")?.textContent.includes(${JSON.stringify(draft.name)})`, "the word of it at the foot of the window", 15000);
  await sleep(LOOKS);
  report.check("it does not run again that day", budget() === before + GIFT, String(budget()));

  await open(app);
  await app.click(inDialog(`li[data-automation="${id}"] .automation-open`), "it in the list");
  await app.waitFor(inDialog(".automation-undo"), "Undo in its history");
  await app.shot("automations-history");
  await app.click(inDialog(".automation-undo"), "Undo");
  await app.waitFor(`!${inDialog(".automation-undo")} && ${inDialog(".mass-result")}?.textContent.length > 0`, "the undo", 30000);
  report.check("undone in the window, the probe reads the old value", budget() === before, String(budget()));
  await app.press("Escape");
  await app.press("Escape");
  await app.waitFor(`!${DIALOG}`, "the window closed");
  await sleep(LOOKS);
  report.check("and it does not run again for that", budget() === before, String(budget()));
  await app.must("delete_automation", { id });
}

/** One that refreshes the user's own first team, run by hand, and undone. */
async function team(app, report, probe, mine) {
  const [first] = await app.must("club_squads", { uid: mine });
  const tired = first.players.filter((player) => player.condition != null).sort((a, b) => a.condition - b.condition).slice(0, 4);
  const read = () => tired.map(({ uid }) => probe.get("player", uid, [CONDITION])[CONDITION]);
  const before = read();
  // Off its day, so that it does not run by itself in the meantime.
  const day = (weekday((await app.must("automations")).today) + 3) % 7;
  const draft = { name: "Smoke team", when: { on: "weekday", day }, job: REFRESH };
  const { id } = (await app.must("keep_automation", { draft })).automations.at(-1);
  const { run, view } = await app.must("run_automation", { id });
  const after = read();
  report.check("one that refreshes the first team does so", after.every((value, i) => value >= before[i]) && after.every((value) => value >= 9500),
    `${run.changed} changes; ${before.join(", ")} → ${after.join(", ")}`);
  const written = view.automations.find((one) => one.id === id).written[0];
  report.check("the run is in its history, with its undo", (run.changed === 0) === (written === undefined), JSON.stringify(written));
  if (written) {
    const { undone, failed } = await app.must("undo_batch", { batch: written.batch });
    report.check("undone, the probe reads the old values", JSON.stringify(read()) === JSON.stringify(before) && failed.length === 0, `${undone} undone; ${read().join(", ")}`);
  }
  await app.must("delete_automation", { id });
}

/** One of a single day, today: it ends the freezes there are, and is over. */
async function unfreezing(app, report, today) {
  const [, , , club] = await topClubs(app, 4);
  const [player] = await clubPlayers(app, club, 1);
  await app.must("freeze_attributes", { uid: player.uid, frozen: true });
  const held = async () => (await app.must("freezes")).length;
  const before = await held();
  const draft = { name: "Smoke unfreeze", when: { on: "date", date: today }, job: { do: "unfreeze" } };
  const { id } = (await app.must("keep_automation", { draft })).automations.at(-1);
  const ran = await untilRun(app, id);
  report.check("one of a single day ends the freezes on it", before > 0 && (await held()) === 0, `${before} → ${await held()}; ${ran.runs[0].changed} changes`);
  report.check("and is over then", ran.over && ran.next === undefined, JSON.stringify({ over: ran.over, next: ran.next }));
  await app.must("delete_automation", { id });
}
