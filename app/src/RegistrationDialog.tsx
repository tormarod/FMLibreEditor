// Squad registration, from a squad's More actions menu and from a player's nationality and homegrown status: the lists a
// club's teams register their squads on, one at a time, with every player of the club who can be on it. A player is
// ticked onto a list or off it, whether or not the competition takes registrations today; the figures over them say how
// the squad stands with what the competition asks, and beside a player who is not on the list stands why the game would
// not take him; beside one without the work permit he needs, that he may not play either way. Save writes what was ticked as one change, which one undo takes back.

import { useContext, useEffect, useId, useMemo, useRef, useState } from "react";
import { createPortal } from "react-dom";
import { useHidden } from "./appearance";
import { Ability } from "./Ability";
import { registerPlayers, squadLists, undoBatch } from "./editing";
import { describeError, formatNumber } from "./format";
import { intlLocale } from "./i18n";
import { InfoTip } from "./InfoTip";
import { competitionsText, massEditText, positionLabel, profileText, registrationText as text, teamLabel } from "./labels";
import { Problems } from "./MassEditDialog";
import { NationFlag } from "./Picture";
import { agesNote, limitWord, ruleName, shortWho } from "./squadRules";
import type { LimitCount, MassReport, RegistrablePlayer, SquadList, SquadListsRead } from "./types";
import { useModal } from "./useModal";
import { EditorContext } from "./useProfileEditing";

interface RegistrationDialogProps {
  club: number;
  /** The player it was opened from: his row is marked and brought into view. */
  player?: number;
  onClose: () => void;
}

/** A limit on the whole squad, with the players of the club it counts. */
interface SquadLimitRow {
  who: string;
  /** How it counts ages, for one that does. */
  note: string | undefined;
  atMost: boolean;
  value: number;
  counts: ReadonlySet<number>;
  /** Whether a player's row says that he is one of those: not for what his position says already. */
  tagged: boolean;
  /** Whether it counts every foreign player, or those of an age: a row that says the second leaves out the first. */
  foreign: "all" | "aged" | null;
}

const limitRow = (limit: LimitCount): SquadLimitRow => ({
  who: shortWho(ruleName(limit.name, limit.kind).who),
  note: agesNote(limit),
  atMost: limit.atMost,
  value: limit.value,
  counts: new Set(limit.members),
  tagged: !/^(goalkeepers|outfield_players)_/.test(limit.name),
  foreign: /^all_foreign_players_/.test(limit.name) ? "all" : /^foreign_over_/.test(limit.name) ? "aged" : null,
});

/** The limits a player's row names him under. */
function tagsOf(uid: number, limits: readonly SquadLimitRow[]) {
  const his = limits.filter((limit) => limit.tagged && limit.counts.has(uid));
  return his.some(({ foreign }) => foreign === "aged") ? his.filter(({ foreign }) => foreign !== "all") : his;
}

/** What a limit asks, after a figure: "at most 14". */
const limitIn = ({ atMost, value }: SquadLimitRow) =>
  `${limitWord(atMost ? -1 : 1).toLocaleLowerCase(intlLocale)} ${formatNumber(value)}`;

/** The names of a list's competitions, the short ones where they have them: "Premier League". */
const competitionsOf = (list: SquadList) =>
  list.competitions.map((competition) => competition.shortName ?? competition.name).join(", ");

/** Whether two lists are the same one: a team registers its squad on one of each kind. */
const keyOf = (list: SquadList) => `${list.team}:${list.kind}`;

/** What is ticked on a list otherwise than the game has it, by UID. */
type Ticks = ReadonlyMap<number, boolean>;

const NO_TICKS: Ticks = new Map();

/** How a squad stands with a list's limits: how many are on it, and how many of them each limit counts. */
function standing(limits: readonly SquadLimitRow[], onList: ReadonlySet<number>) {
  const counted = limits.map((limit) => [...onList].filter((uid) => limit.counts.has(uid)).length);
  return { registered: onList.size, counted };
}

/**
 * Why the game would not take a player who is not on the list: it is full, a limit on players like him is, or the
 * places left are all needed for players he is not one of (home-grown ones, say).
 */
function reasons(uid: number, most: number | null, limits: readonly SquadLimitRow[], squad: ReturnType<typeof standing>) {
  const found: string[] = [];
  if (most !== null && squad.registered >= most) {
    found.push(text.full);
  }
  limits.forEach((limit, at) => {
    const now = squad.counted[at];
    if (limit.atMost) {
      if (limit.counts.has(uid) && now >= limit.value) {
        found.push(text.limitFull(limit.who));
      }
    } else if (most !== null && !limit.counts.has(uid) && squad.registered < most) {
      // The players the limit does not count can take what is left once its own have their places.
      const others = squad.registered - now;
      if (others >= most - limit.value) {
        found.push(text.placesFor(limit.who));
      }
    }
  });
  return found;
}

export function RegistrationDialog({ club, player, onClose }: RegistrationDialogProps) {
  const { onEdited } = useContext(EditorContext);
  const base = useId();
  const id = (part: string) => `${base}-${part}`;
  const dialog = useRef<HTMLDivElement>(null);
  const alive = useRef(true);
  const [read, setRead] = useState<SquadListsRead | null>(null);
  const [failure, setFailure] = useState<string | null>(null);
  const [picked, setPicked] = useState<string | null>(null);
  // What is ticked and not saved, by list: it is kept while another list is on show.
  const [unsaved, setUnsaved] = useState<ReadonlyMap<string, Ticks>>(new Map());
  const [busy, setBusy] = useState<"save" | "undo" | null>(null);
  const [done, setDone] = useState<{ report: MassReport; message: string } | null>(null);
  const [undone, setUndone] = useState<{ count: number; problems: string[] } | null>(null);
  useModal(dialog, busy === null, onClose);

  useEffect(() => {
    alive.current = true;
    dialog.current?.focus();
    squadLists(club).then(
      (found) => alive.current && setRead(found),
      (e) => alive.current && setFailure(describeError(e)),
    );
    return () => {
      alive.current = false;
    };
  }, [club]);

  const lists = useMemo(() => read?.lists ?? [], [read]);
  const list = lists.find((one) => keyOf(one) === picked) ?? lists[0];
  const ticksOf = (one: SquadList | undefined) => (one === undefined ? undefined : unsaved.get(keyOf(one))) ?? NO_TICKS;
  const ticked = ticksOf(list);
  const setTicked = (one: SquadList, ticks: Ticks) => setUnsaved((now) => new Map(now).set(keyOf(one), ticks));
  const limits = useMemo(
    () => (list?.limits ?? []).filter((limit) => limit.scope === "squad").map(limitRow),
    [list],
  );
  // The players in the order they are shown: those on the list first, then the best (by name where the current ability
  // is hidden). Ticking one leaves him in his place.
  const hidden = useHidden();
  const players = useMemo(() => {
    const registered = new Set(list?.registered);
    return [...(read?.players ?? [])].sort(
      (a, b) =>
        Number(registered.has(b.uid)) - Number(registered.has(a.uid)) ||
        (hidden.current ? a.name.localeCompare(b.name) : b.currentAbility - a.currentAbility) ||
        a.uid - b.uid,
    );
  }, [read, list, hidden]);

  // His row is brought into view, once the players are there.
  const found = useRef<HTMLTableRowElement>(null);
  useEffect(() => {
    found.current?.scrollIntoView({ block: "center" });
  }, [list]);

  const isOn = (uid: number) => ticked.get(uid) ?? list?.registered.includes(uid) ?? false;
  const onList = new Set(players.map(({ uid }) => uid).filter(isOn));
  const squad = standing(limits, onList);
  const most = list?.most ?? null;
  const overFull = most !== null && squad.registered > most;
  const brokenLimits = limits.map((limit, at) =>
    limit.atMost ? squad.counted[at] > limit.value : squad.counted[at] < limit.value,
  );
  // The game leaves places empty where a squad has too few of its home-grown players: that alone bars no one's matches.
  const over = overFull || limits.some((limit, at) => limit.atMost && brokenLimits[at]);

  const tick = (uid: number, on: boolean) => {
    if (list === undefined) {
      return;
    }
    setDone(null);
    setUndone(null);
    const next = new Map(ticked);
    if (list.registered.includes(uid) === on) {
      next.delete(uid);
    } else {
      next.set(uid, on);
    }
    setTicked(list, next);
  };
  const show = (one: SquadList) => {
    setPicked(keyOf(one));
    setDone(null);
    setUndone(null);
    setFailure(null);
  };

  /** Does `task` and reads the lists again; `then` is done with them. */
  const run = async (what: "save" | "undo", task: () => Promise<void>, then?: () => void) => {
    setBusy(what);
    setFailure(null);
    try {
      await task();
      onEdited();
      const now = await squadLists(club);
      if (alive.current) {
        setRead(now);
        then?.();
      }
    } catch (e) {
      if (alive.current) {
        setFailure(describeError(e));
      }
    }
    if (alive.current) {
      setBusy(null);
    }
  };
  const save = () =>
    list !== undefined &&
    void run(
      "save",
      async () => {
        const changes = [...ticked].map(([uid, registered]) => ({ uid, registered }));
        const report = await registerPlayers(club, list.team, list.kind, changes);
        const failed = new Set(report.failed.map(({ uid }) => uid));
        const wrote = (registered: boolean) =>
          changes.filter((change) => change.registered === registered && !failed.has(change.uid)).length;
        setUndone(null);
        setDone({ report, message: text.saved(wrote(true), wrote(false)) });
      },
      () => setTicked(list, NO_TICKS),
    );
  const undo = () =>
    done !== null &&
    void run("undo", async () => {
      const taken = await undoBatch(done.report.batch);
      setUndone({ count: taken.undone, problems: taken.failed.map((one) => describeError(one.error)) });
      setDone(null);
    });

  const teamOf = (index: number) => {
    const team = read?.teams.find((one) => one.index === index);
    return team === undefined ? null : teamLabel(team);
  };
  const chip = (one: SquadList) =>
    one.team === 0 ? competitionsOf(one) : `${teamOf(one.team) ?? ""} · ${competitionsOf(one)}`;

  const row = (one: RegistrablePlayer) => {
    const on = isOn(one.uid);
    const why = [...(one.lacksPermit ? [text.noPermit] : []), ...(on ? [] : reasons(one.uid, most, limits, squad))];
    return (
      <tr
        key={one.uid}
        ref={one.uid === player ? found : undefined}
        className={one.uid === player ? "selected" : undefined}
        data-uid={one.uid}
        data-registered={on}
        data-changed={ticked.has(one.uid) || undefined}
      >
        <td className="registration-tick">
          <input
            type="checkbox"
            checked={on}
            disabled={busy !== null}
            aria-label={text.pick(one.name)}
            onChange={(event) => tick(one.uid, event.currentTarget.checked)}
          />
        </td>
        <td>
          <span className="registration-name">
            <NationFlag uid={one.nationUid} />
            <span className="name-text">{one.name}</span>
            {one.team !== list?.team && <span className="tag">{teamOf(one.team)}</span>}
            {one.onLoan && <span className="tag loan">{text.onLoan}</span>}
          </span>
        </td>
        <td>{one.positions[0] === undefined ? profileText.none : positionLabel(one.positions[0])}</td>
        <td className="num">{one.age ?? profileText.none}</td>
        <td className="num">
          <Ability kind="current" value={one.currentAbility} />
        </td>
        <td className="registration-notes">
          {tagsOf(one.uid, limits).map((limit) => (
            <span key={`${limit.who}:${String(limit.atMost)}`} className="tag">
              {limit.who}
            </span>
          ))}
          {why.length > 0 && <span className="registration-why">{why.join(" · ")}</span>}
        </td>
      </tr>
    );
  };

  const unavailable = read?.unavailable ?? null;
  return createPortal(
    <div
      className="modal-backdrop"
      onMouseDown={(event) => {
        if (event.target === event.currentTarget) {
          event.preventDefault();
        }
      }}
    >
      <div
        ref={dialog}
        className="modal move-dialog registration-dialog"
        role="dialog"
        aria-modal="true"
        aria-labelledby={id("title")}
        aria-busy={busy !== null || undefined}
        tabIndex={-1}
      >
        <header className="modal-head">
          <h2 id={id("title")}>
            {text.title}
            <InfoTip label={text.infoLabel} note={text.info} />
          </h2>
          <p className="move-player">{read?.club ?? ""}</p>
        </header>

        <div className="modal-body">
          {read === null && failure === null && (
            <p className="note" role="status">
              {text.reading}
            </p>
          )}
          {unavailable !== null && (
            <p className="note">
              {unavailable === "build" ? competitionsText.unavailableBuild : competitionsText.unavailableUnreadable}
            </p>
          )}
          {read !== null && unavailable === null && list === undefined && <p className="note">{text.none}</p>}

          {list !== undefined && (
            <>
              <div className="squad-teams registration-lists" role="group" aria-label={text.lists}>
                {lists.map((one) => (
                  <button
                    key={keyOf(one)}
                    type="button"
                    data-list={keyOf(one)}
                    aria-pressed={one === list}
                    disabled={busy !== null}
                    onClick={() => show(one)}
                  >
                    {chip(one)}
                    {one !== list && ticksOf(one).size > 0 && (
                      <span className="tag" data-tip={text.saveCount(ticksOf(one).size)}>
                        {formatNumber(ticksOf(one).size)}
                      </span>
                    )}
                  </button>
                ))}
              </div>

              <dl className="registration-figures">
                <div data-bad={overFull || undefined}>
                  <dt>{text.registered}</dt>
                  <dd>{most === null ? formatNumber(squad.registered) : `${formatNumber(squad.registered)} / ${formatNumber(most)}`}</dd>
                </div>
                {limits.map((limit, at) => (
                  <div key={`${limit.who}:${String(limit.atMost)}`} data-bad={brokenLimits[at] || undefined}>
                    <dt data-tip={limit.note}>{limit.who}</dt>
                    <dd>
                      {formatNumber(squad.counted[at])}
                      <span className="muted">{` · ${limitIn(limit)}`}</span>
                    </dd>
                  </div>
                ))}
              </dl>

              <div className="mass-table-wrap" role="region" aria-label={chip(list)} tabIndex={0}>
                <table className="grid mass-grid registration-grid">
                  <thead>
                    <tr>
                      <th>
                        <span className="sr-only">{text.columns.registered}</span>
                      </th>
                      <th>{text.columns.player}</th>
                      <th>{text.columns.position}</th>
                      <th className="num">{text.columns.age}</th>
                      <th className="num">{text.columns.ability}</th>
                      <th>{text.columns.counts}</th>
                    </tr>
                  </thead>
                  <tbody>{players.map(row)}</tbody>
                </table>
              </div>
            </>
          )}
        </div>

        <div className="mass-result" role="status" aria-live="polite">
          {done !== null && (
            <>
              <p>{done.message}</p>
              <Problems lines={done.report.failed.map((one) => `${one.name}: ${describeError(one.error)}`)} />
            </>
          )}
          {undone !== null && (
            <>
              <p>{massEditText.undone(undone.count)}</p>
              <Problems lines={undone.problems} />
            </>
          )}
        </div>
        {failure !== null && (
          <div className="banner move-error" role="alert">
            {failure}
          </div>
        )}

        <footer className="modal-foot">
          <span className="move-foot-note" data-bad={over || undefined}>
            {over ? text.broken : ""}
          </span>
          {done !== null && done.report.applied > 0 && ticked.size === 0 && (
            <button type="button" className="registration-undo" disabled={busy !== null} onClick={undo}>
              {busy === "undo" ? massEditText.undoing : text.undo}
            </button>
          )}
          {list !== undefined && (
            <button
              type="button"
              className="primary registration-save"
              disabled={busy !== null || ticked.size === 0}
              onClick={save}
            >
              {busy === "save" ? text.saving : ticked.size > 0 ? text.saveCount(ticked.size) : text.save}
            </button>
          )}
          <button type="button" className="registration-close" disabled={busy !== null} onClick={onClose}>
            {massEditText.close}
          </button>
        </footer>
      </div>
    </div>,
    document.body,
  );
}
