// The attributes a role asks for, marked among a player's own as the game's profile marks them: the line over his
// attributes that picks the role, and which of them the role has as key and which as preferable. His best role with the
// ball is picked by itself, as in the game; "No role" takes the marks out of every profile until a role is picked again.

import { useEffect, useMemo, useState } from "react";
import { profileTabsText, scoutingText } from "./labels";
import { RoleMarkSign, type RoleMark } from "./ProfileParts";
import { roleName } from "./ScoutParts";
import { roleFit, tacticRoles } from "./scoutApi";
import type { Phase, PlayerDetails, Role, RoleFit } from "./types";

export const PHASES: readonly Phase[] = ["inPossession", "outOfPossession"];

/** What the select holds while no role is picked. */
const NO_ROLE = "";

/** Set to "off" while the user wants no role marked. */
const STORAGE_KEY = "fmlibre.roleMarks";

/** The role picked in a player's profile, by his UID, as long as the app is open. */
const picked = new Map<number, string>();

/** A role as the select names it: the same key names a role in each phase. */
const idOf = ({ phase, key }: Pick<Role, "phase" | "key">) => `${phase}:${key}`;

/** Has the profile of the player `uid` open with this role marked, as if it had been picked there; null changes nothing. */
export function markRole(uid: number, phase: Phase, key: string | null): void {
  if (key !== null) {
    picked.set(uid, idOf({ phase, key }));
  }
}

function marksOff(): boolean {
  try {
    return window.localStorage.getItem(STORAGE_KEY) === "off";
  } catch {
    return false;
  }
}

function keepMarks(on: boolean): void {
  try {
    if (on) {
      window.localStorage.removeItem(STORAGE_KEY);
    } else {
      window.localStorage.setItem(STORAGE_KEY, "off");
    }
  } catch {
    // Not kept: the next profile marks its player's best role again, which is all that is lost.
  }
}

/** Every role of the game, asked for once; the app has them without the game. */
let allRoles: Promise<Role[]> | null = null;

const rolesOnce = (): Promise<Role[]> => {
  allRoles ??= tacticRoles().catch((e: unknown) => {
    allRoles = null;
    throw e;
  });
  return allRoles;
};

export interface RoleMarks {
  /** How well he fits each role of a line he can play; null until the app has said. */
  fits: RoleFit[] | null;
  /** The role whose attributes are marked; null for none, undefined until the app has said which is his best. */
  role: Role | null | undefined;
  /** The marked attributes by key. */
  marks: ReadonlyMap<string, RoleMark>;
  /** The roles of the lines he can play, his best first, then the others he could be made into. */
  own: readonly Role[];
  others: readonly Role[];
  /** Marks the role of this id; none for `NO_ROLE`. */
  pick: (id: string) => void;
}

const NO_MARKS: ReadonlyMap<string, RoleMark> = new Map();

/**
 * The role marked among the attributes of the player `details`, whose profile shows the goalkeeper's attributes for a
 * `goalkeeper` and the technical ones for anyone else: he is offered the roles those are asked of.
 */
export function useRoleMarks(details: PlayerDetails, goalkeeper: boolean): RoleMarks {
  const { uid } = details;
  const [answer, setAnswer] = useState<{ fits: RoleFit[] | null; roles: readonly Role[] } | null>(null);
  // The id picked, or his best role's as the profile was opened: null until that is known. A value written may make
  // another role his best, which must not move the marks from the attributes someone is at work on.
  const [id, setId] = useState<string | null>(() => (marksOff() ? NO_ROLE : (picked.get(uid) ?? null)));

  // Asked again whenever the profile is read again, after a change was written.
  useEffect(() => {
    let current = true;
    Promise.all([roleFit(uid).catch(() => null), rolesOnce().catch(() => [])]).then(([fits, roles]) => {
      if (current) {
        setAnswer({ fits, roles });
        const mine = (role: Pick<Role, "line">) => isKeepers(role) === goalkeeper;
        const best = bestFirst(fits ?? []).find((fit) => fit.phase === "inPossession" && mine(fit));
        // One picked before he became a goalkeeper, or was one, is not asked of him any more.
        const kept = (now: string) => now === NO_ROLE || roles.some((role) => idOf(role) === now && mine(role));
        setId((now) => (now !== null && kept(now) ? now : best ? idOf(best) : NO_ROLE));
      }
    });
    return () => {
      current = false;
    };
  }, [details, uid, goalkeeper]);

  return useMemo(() => {
    const { fits, roles } = answer ?? { fits: null, roles: [] };
    const offered = new Map(roles.filter((role) => isKeepers(role) === goalkeeper).map((role) => [idOf(role), role]));
    const own = bestFirst(fits ?? []).flatMap((fit) => offered.get(idOf(fit)) ?? []);
    const role = offered.get(id ?? NO_ROLE) ?? null;
    return {
      fits,
      role: answer === null && id !== NO_ROLE ? undefined : role,
      marks: role
        ? new Map<string, RoleMark>([
            ...role.otherAttributes.map((key) => [key, "preferable"] as const),
            ...role.keyAttributes.map((key) => [key, "key"] as const),
          ])
        : NO_MARKS,
      own,
      others: [...offered.values()].filter((other) => !own.includes(other)),
      pick: (next) => {
        setId(next);
        keepMarks(next !== NO_ROLE);
        if (next === NO_ROLE) {
          picked.clear();
        } else {
          picked.set(uid, next);
        }
      },
    };
  }, [answer, id, uid, goalkeeper]);
}

const isKeepers = ({ line }: Pick<Role, "line">) => line === "goalkeeper";

const bestFirst = (fits: readonly RoleFit[]) => [...fits].sort((a, b) => b.fit - a.fit);

export const phaseName = (phase: Phase) =>
  phase === "inPossession" ? scoutingText.brief.inPossession : scoutingText.brief.outOfPossession;

/**
 * The line over the attributes: the role, with whether it is the one with the ball or without it, and the two marks. The
 * moment the app takes to say his best role leaves the line as wide as it will be, so that nothing under it moves.
 */
export function RoleLine({ of: { role, own, others, pick } }: { of: RoleMarks }) {
  const text = profileTabsText.roleMarks;
  const groups = [
    ...PHASES.map((phase) => ({ label: phaseName(phase), roles: own.filter((r) => r.phase === phase) })),
    ...PHASES.map((phase) => ({
      label: text.others(phaseName(phase)),
      roles: others.filter((r) => r.phase === phase),
    })),
  ].filter((group) => group.roles.length > 0);
  return (
    <div className="role-line">
      <label>
        <span>{role === null ? scoutingText.columns.role : text.roleIn(phaseName(role?.phase ?? "inPossession"))}</span>
        <select
          name="role"
          value={role ? idOf(role) : NO_ROLE}
          disabled={groups.length === 0}
          onChange={(e) => pick(e.currentTarget.value)}
        >
          <option value={NO_ROLE}>{role === undefined ? "" : text.none}</option>
          {groups.map((group) => (
            <optgroup key={group.label} label={group.label}>
              {group.roles.map((r) => (
                <option key={idOf(r)} value={idOf(r)}>
                  {roleName(r.key)}
                </option>
              ))}
            </optgroup>
          ))}
        </select>
      </label>
      {role !== null && (
        <span className="role-legend" aria-hidden="true">
          <span>
            <RoleMarkSign mark="key" />
            {text.key}
          </span>
          <span>
            <RoleMarkSign mark="preferable" />
            {text.preferable}
          </span>
        </span>
      )}
    </div>
  );
}
