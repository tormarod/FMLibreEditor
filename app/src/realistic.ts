// The realistic career mode as the window goes by it (see realistic.rs). What it keeps from the user comes covered from
// the Rust side: an ability as 0 or as the lowest of its range, an attribute not at all. Here is what a covered one
// looks like, and which groups of changes are closed.

import { useSyncExternalStore } from "react";
import { call } from "./api";
import type {
  ChangeGroup,
  EditField,
  RealisticRules,
  RealisticView,
  TemplateListStep,
  TemplateStep,
} from "./types";

/** The groups of changes, in the order they are listed in. */
export const CHANGE_GROUPS: readonly ChangeGroup[] = [
  "abilities", "fitness", "contracts", "clubs", "competitions", "personal",
];

/** The rules while the mode is off: none holds. */
const OFF: RealisticRules = {
  on: false,
  hidePotential: false,
  hideHidden: false,
  ranges: false,
  scoutedOnly: false,
  closed: [],
};

let now = OFF;
const readers = new Set<() => void>();

/**
 * On the page while nobody's potential is shown, and while abilities are ranges: the tables then go without the one's
 * column (see `.col-potential`) and give the others more room.
 */
const NO_POTENTIAL = "data-no-potential";
const RANGES = "data-ability-ranges";

/**
 * Goes by `rules` from now on, as a connection, a reading of the game or a career opened brings them: called before the
 * lists are read again. Abilities are closed while only those of players the scouts know are shown, as on the Rust
 * side.
 */
export function goByRules(rules: RealisticRules): void {
  const closed = CHANGE_GROUPS.filter(
    (group) => rules.closed.includes(group) || (group === "abilities" && rules.scoutedOnly),
  );
  const next = rules.on ? { ...rules, closed } : OFF;
  if (JSON.stringify(next) !== JSON.stringify(now)) {
    now = next;
    document.documentElement.toggleAttribute(NO_POTENTIAL, now.hidePotential);
    document.documentElement.toggleAttribute(RANGES, now.ranges);
    readers.forEach((read) => read());
  }
}

function subscribe(read: () => void): () => void {
  readers.add(read);
  return () => readers.delete(read);
}

/** The rules that hold now: while the mode is off, none. The component is drawn again when they change. */
export function useRealistic(): RealisticRules {
  return useSyncExternalStore(subscribe, () => now);
}

/** Whether anything of players and staff is shown otherwise than the game has it. */
export const covers = () => now.hidePotential || now.hideHidden || now.ranges || now.scoutedOnly;

/** Whether a player's profile came without what only the scouts could tell: he has no attributes in it. */
export const isUnscouted = (details: { attributes: object }, { scoutedOnly }: RealisticRules) =>
  scoutedOnly && Object.keys(details.attributes).length === 0;

/** Whether what becomes of a player can be said: not while that would tell what is kept from the user. */
export const foretells = (rules: RealisticRules) => !rules.hidePotential && !rules.hideHidden && !rules.ranges;

/** How wide the range is that an ability is shown as, and the most an ability is (`ABILITY_BAND` in realistic.rs). */
const BAND = 20;
const MOST = 200;

/** Whether an ability of `value` is one the mode keeps from the user. */
export const isUnknown = (value: number) => value === 0 && covers();

/** What is shown of an ability: the number, the range it is in, or a question mark for one kept from the user. */
export function abilityText(value: number): string {
  if (isUnknown(value)) {
    return "?";
  }
  if (!now.ranges || value <= 0) {
    return String(value);
  }
  const low = Math.min(Math.floor(value / BAND), MOST / BAND - 1) * BAND;
  return `${Math.max(1, low)}–${low + BAND < MOST ? low + BAND - 1 : MOST}`;
}

/** The group of what a step on the game's own lists changes. */
export const STEP_GROUPS: Record<TemplateListStep, ChangeGroup> = { heal: "fitness", keepPlaying: "personal" };

/** Whether the user closed what `step` of a template changes, by the field table `fields` and the rules. */
export function isClosedStep(
  step: TemplateStep,
  fields: ReadonlyMap<string, EditField>,
  { closed }: RealisticRules,
): boolean {
  if ("do" in step) {
    return closed.includes(STEP_GROUPS[step.do]);
  }
  // A group is one of attributes.
  return "group" in step ? closed.includes("abilities") : fields.get(step.field)?.closed === true;
}

/** The career's realistic mode, and what was changed in the career. */
export const realisticCareer = () => call<RealisticView>("realistic_career");

/** Has the career go by `rules` from now on. The lists go by them once the game is read again. */
export const setRealistic = (rules: RealisticRules) => call<RealisticView>("set_realistic", { rules });
