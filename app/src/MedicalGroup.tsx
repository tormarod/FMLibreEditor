// The Medical group of a player's profile: his energy, match sharpness and morale, the box that freezes his energy and
// sharpness, and his current injuries, his recurring ones and his bans, each with the button that takes them away.

import { useEffect, useRef, useState } from "react";
import { EditableValue } from "./EditControls";
import {
  freezeFitness,
  frozenFitness,
  healPlayer,
  liftBans,
  removeRecurringInjuries,
  wholePercent,
} from "./editing";
import { describeError, formatDate, formatDateRange, formatNumber, formatPercent } from "./format";
import { InfoTip } from "./InfoTip";
import { appText, fieldLabel, profileText } from "./labels";
import { Fact } from "./ProfileParts";
import type { Injury, PlayerDetails } from "./types";
import { useEditor, useEditSession } from "./useProfileEditing";

/** A stored percentage (0–10000) as the profile shows it: "87%". The squad table of a club shows them the same way. */
export const percentText = (stored: number) => formatPercent(wholePercent(stored));

/**
 * Energy and match sharpness as whole percentages, morale out of 20, which are inputs while the player
 * is edited, and under them his injuries, his recurring injuries and his bans.
 */
export function MedicalGroup({ details }: { details: PlayerDetails }) {
  const uid = details.uid;
  return (
    <section className="profile-group">
      <h3>{profileText.medical}</h3>
      <dl className="stats medical-values">
        <Fact label={fieldLabel("player", "condition")}>
          <EditableValue field="condition">{percentText(details.condition)}</EditableValue>
        </Fact>
        <Fact label={fieldLabel("player", "match_sharpness")}>
          <EditableValue field="match_sharpness">{percentText(details.matchSharpness)}</EditableValue>
        </Fact>
        <Fact label={fieldLabel("player", "jadedness")} title={profileText.jadednessTitle}>
          <EditableValue field="jadedness">{formatNumber(details.jadedness)}</EditableValue>
        </Fact>
        <Fact label={fieldLabel("player", "morale")} title={profileText.moraleTitle}>
          <EditableValue field="morale">{profileText.morale(details.morale)}</EditableValue>
        </Fact>
      </dl>
      <FitnessFreeze details={details} />
      <MedicalList
        title={fieldLabel("player", "injuries")}
        none={profileText.noInjuries}
        items={details.injuries}
        action={profileText.heal}
        actionTitle={profileText.healTitle}
        onAction={() => healPlayer(uid)}
        entry={(injury) => ({ name: injury.name ?? profileText.unknownInjury, dates: injuryDates(injury) })}
      />
      {details.recurringInjuries && (
        <MedicalList
          title={fieldLabel("player", "recurring_injuries")}
          none={profileText.noRecurringInjuries}
          items={details.recurringInjuries}
          action={profileText.removeRecurring}
          actionTitle={profileText.removeRecurringTitle}
          onAction={() => removeRecurringInjuries(uid)}
          entry={(injury) => ({ name: injury.name ?? profileText.unknownInjury })}
        />
      )}
      <MedicalList
        title={fieldLabel("player", "bans")}
        none={profileText.noBans}
        items={details.bans}
        action={profileText.liftBans}
        actionTitle={profileText.liftBansTitle}
        onAction={() => liftBans(uid)}
        entry={(ban) => ({
          name: profileText.banMatches(ban.matches),
          dates: ban.started && profileText.banStarted(formatDate(ban.started)),
        })}
      />
    </section>
  );
}

/**
 * The box that freezes a player's energy and match sharpness, with what freezing does while it is on. It waits while
 * the game cannot be written to, and says why. Not there while the player is edited: the inputs hold them then.
 */
function FitnessFreeze({ details }: { details: PlayerDetails }) {
  const uid = details.uid;
  const { editable, readOnlyNote, onEdited } = useEditor("fitness");
  const editing = useEditSession() !== null;
  // Whether they are frozen; null until the app has said.
  const [frozen, setFrozen] = useState<boolean | null>(null);
  const [error, setError] = useState<string | null>(null);

  // Asked again whenever the profile is read again: the squad tab of his club may have frozen him meanwhile.
  useEffect(() => {
    let current = true;
    frozenFitness()
      .then((players) => current && setFrozen(players.includes(uid)))
      .catch(() => current && setFrozen(false));
    return () => {
      current = false;
    };
  }, [uid, details]);

  if (editing || frozen === null) {
    return null;
  }

  const freeze = async (on: boolean) => {
    setError(null);
    try {
      setFrozen((await freezeFitness(uid, on)).includes(uid));
      // Nothing in the game has changed, but the squad tab of his club says who is frozen: it reads again.
      onEdited();
    } catch (e) {
      setError(describeError(e));
    }
  };

  return (
    <div className="fitness-freeze">
      <div className="freeze-line">
        <label className="freeze-toggle" data-tip={editable ? profileText.freezeFitnessNote : readOnlyNote}>
          <input
            type="checkbox"
            checked={frozen}
            disabled={!editable}
            onChange={(e) => void freeze(e.currentTarget.checked)}
          />
          <span>{profileText.freezeFitness}</span>
        </label>
        <InfoTip label={appText.freezeInfo.label} note={appText.freezeInfo.note} />
      </div>
      {frozen && <p className="note">{profileText.freezeFitnessNote}</p>}
      {error && (
        <p className="note error" role="alert">
          {error}
        </p>
      )}
    </div>
  );
}

/** When an injury began and when he is expected back, as one line; nothing for an injury the game gave no dates for. */
function injuryDates({ started, backSoonest, backLatest }: Injury): string {
  return [
    started && profileText.injuryStarted(formatDate(started)),
    (backSoonest || backLatest) && profileText.injuryBack(formatDateRange(backSoonest, backLatest)),
  ]
    .filter(Boolean)
    .join(" · ");
}

interface MedicalListProps<T> {
  title: string;
  /** What he has, a new list each time the profile has read the game. */
  items: T[];
  /** The button that takes all of it away. */
  action: string;
  actionTitle: string;
  onAction: () => Promise<unknown>;
  /** What the list says of an item, and under it the dates it has. */
  entry: (item: T) => { name: string; dates?: string | null };
}

/** What a player has of one kind, his injuries or his bans, or the line `none` that says he has nothing of it. */
function MedicalList<T>({ none, ...list }: MedicalListProps<T> & { none: string }) {
  const has = list.items.length > 0;
  const noneLine = useRef<HTMLParagraphElement>(null);
  const had = useRef(has);

  // The button, which had focus, goes away with the list it emptied: focus goes to the line that takes their place, so
  // that someone using the keyboard stays in the group.
  useEffect(() => {
    if (had.current && !has && document.activeElement === document.body) {
      noneLine.current?.focus();
    }
    had.current = has;
  }, [has]);

  if (has) {
    return <FilledList {...list} />;
  }
  return (
    <p ref={noneLine} tabIndex={-1} className="injuries-none">
      {none}
    </p>
  );
}

/**
 * The entries of a list and its button. The button asks no question: what it does is logged like any change, and undone
 * from the Changes view. Only there while the player has an entry, so the state of the button goes with the list it
 * emptied.
 */
function FilledList<T>({ title, items, action, actionTitle, onAction, entry }: MedicalListProps<T>) {
  const { editable, readOnlyNote, onEdited } = useEditor("fitness");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const alive = useRef(true);

  useEffect(() => {
    alive.current = true;
    return () => {
      alive.current = false;
    };
  }, []);

  // The button stays busy until the profile has read the game again, which gives a new list: pressed in between, it
  // would only take away what is gone already.
  useEffect(() => {
    setBusy(false);
  }, [items]);

  const act = async () => {
    // While it is under way the button is only dimmed (aria-disabled), not disabled: a disabled button loses focus.
    if (busy) {
      return;
    }
    setBusy(true);
    setError(null);
    try {
      await onAction();
      // The game has changed: the lists, the profile and the change log read it again.
      onEdited();
    } catch (e) {
      if (alive.current) {
        setError(describeError(e));
        setBusy(false);
      }
    }
  };

  return (
    <div className="injuries">
      <div className="injuries-head">
        <h4>{title}</h4>
        <button
          type="button"
          className="heal-toggle"
          disabled={!editable}
          aria-disabled={busy || undefined}
          aria-busy={busy || undefined}
          data-tip={editable ? actionTitle : readOnlyNote}
          onClick={() => void act()}
        >
          {action}
        </button>
      </div>
      {error !== null && (
        <p className="heal-error" role="alert">
          {error}
        </p>
      )}
      <ul className="injury-list">
        {items.map((item, index) => {
          const { name, dates } = entry(item);
          return (
            <li key={index}>
              <span className="injury-name">{name}</span>
              {dates && <span className="injury-dates">{dates}</span>}
            </li>
          );
        })}
      </ul>
    </div>
  );
}
