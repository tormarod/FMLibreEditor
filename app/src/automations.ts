// The career's automations, as the app last answered them (see `automations`): kept in this module, so that the dialog
// and what is told at the foot of the window are of the same. The app runs them by itself as the game's days go by; the
// window asks every few seconds whether they changed.

import { useEffect, useSyncExternalStore } from "react";
import { call } from "./api";
import type { Automation, AutomationDraft, AutomationPlan, AutomationRun, AutomationView } from "./types";

/** None: before the app has asked, and without a connection. */
const NONE: AutomationView = {
  automations: [],
  today: null,
  revision: 0,
  kept: false,
  club: false,
  fileKnown: true,
};

/** How often the app is asked whether they changed. */
const POLL_MS = 5_000;

/** A run, and whose it is. */
export interface Ran {
  automation: Automation;
  run: AutomationRun;
}

/** Hears of the runs there are since the last answer: those the app made by itself, or the one the user asked for. */
export type Tell = (ran: Ran[], byHand: boolean) => void;

const NOBODY: Tell = () => undefined;

let view: AutomationView = NONE;
/** When the app first answered since it connected: a run from before is history, be it of a career opened later. */
let since = 0;
let tell: Tell = NOBODY;
const listeners = new Set<() => void>();

const runsOf = ({ automations }: AutomationView): Ran[] =>
  automations.flatMap((automation) => automation.runs.map((run) => ({ automation, run })));

/** Takes what the app answered, whatever was asked, and tells of the runs that are new in it. */
function keep(next: AutomationView, byHand = false): AutomationView {
  if (view === NONE) {
    since = Date.now();
  }
  const known = new Set(runsOf(view).map(({ run }) => run.at));
  const ran = runsOf(next).filter(({ run }) => run.at > since && !known.has(run.at));
  view = next;
  listeners.forEach((listener) => listener());
  if (ran.length > 0) {
    tell(ran, byHand);
  }
  return next;
}

function subscribe(listener: () => void): () => void {
  listeners.add(listener);
  return () => listeners.delete(listener);
}

/** The automations as the app last answered them. */
export function useAutomations(): AutomationView {
  return useSyncExternalStore(subscribe, () => view);
}

/** Asks for them again. Fails as the command does. */
export async function readAutomations(): Promise<void> {
  keep(await call<AutomationView>("automations"));
}

/**
 * Keeps them up to date while `connected`: read when the game was read (`version`), and again whenever the app has
 * changed them by itself. `onRan` hears of the runs there are meanwhile.
 */
export function useAutomationNews(connected: boolean, version: number, onRan: Tell): void {
  useEffect(() => {
    tell = onRan;
    return () => {
      tell = NOBODY;
    };
  }, [onRan]);
  useEffect(() => {
    if (!connected) {
      keep(NONE);
      return;
    }
    let current = true;
    // Without an answer the next question may get one.
    const ignore = () => undefined;
    readAutomations().catch(ignore);
    const look = async () => {
      const revision = await call<number>("automation_news");
      if (current && revision !== view.revision) {
        await readAutomations();
      }
    };
    const timer = window.setInterval(() => void look().catch(ignore), POLL_MS);
    return () => {
      current = false;
      window.clearInterval(timer);
    };
  }, [connected, version]);
}

/** Runs a command that changes them and shows what it answered. Fails as the command does. */
const change = async (command: string, args?: Record<string, unknown>) =>
  keep(await call<AutomationView>(command, args));

/** Keeps a new one, which is on, or an edit of the one with the draft's number. */
export const keepAutomation = (draft: AutomationDraft) => change("keep_automation", { draft });

export const switchAutomation = (id: number, on: boolean) => change("switch_automation", { id, on });

/** Switches every one off. */
export const stopAutomations = () => change("stop_automations");

/** Deletes one with its history. */
export const deleteAutomation = (id: number) => change("delete_automation", { id });

/** Runs one now, whatever its day and whether it is on. */
export async function runAutomation(id: number): Promise<AutomationRun> {
  const { run, view: next } = await call<{ run: AutomationRun; view: AutomationView }>("run_automation", { id });
  keep(next, true);
  return run;
}

/** What one would do if it ran now, and when it first does. Nothing is written. */
export const planAutomation = (draft: AutomationDraft) => call<AutomationPlan>("plan_automation", { draft });
