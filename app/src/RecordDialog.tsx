// What the lists a club keeps of its own have in common in its profile: the group with a row each, and the small dialog
// a row's value opens, which changes that one thing or takes it away. The group's button opens the same dialog for
// something new. A change is written at once, logged like any change and undone from the Changes view.

import { Children, useContext, useEffect, useId, useRef, useState, type ReactNode } from "react";
import { createPortal } from "react-dom";
import { toPounds, toShown } from "./currency";
import { isoFromNumber, numberFromDate, numberFromIso } from "./editing";
import { currencySymbol, describeError } from "./format";
import { clubRecordText as text, profileTabsText } from "./labels";
import { inputClass, type Verdict } from "./moveTerms";
import { GroupTitle } from "./ProfileParts";
import { useModal } from "./useModal";
import { EditorContext, useEditor } from "./useProfileEditing";

/** The day the game is on, as a number like 20290630; 0 where it cannot be read. */
export function useToday(): number {
  const { gameDate } = useContext(EditorContext);
  return gameDate === null ? 0 : numberFromDate(gameDate);
}

/** The latest day a date input takes. */
const LAST_DAY = 20991231;

/** What a list's dialog is open for: one thing of the list, null for a new one, undefined while it is closed. */
export const useOpenRecord = <T,>() => useState<T | null | undefined>(undefined);

/** The club a list is of. */
export interface ClubRef {
  uid: number;
  name: string;
  women: boolean;
}

interface RecordRowProps {
  /** What it is: a name, a club. */
  name: ReactNode;
  /** What it comes to: while the game can be written to, the button that opens its dialog. */
  value: ReactNode;
  /** The rest of it, in small print. */
  detail?: ReactNode;
  /** One that is over: set back. */
  over?: boolean;
  onOpen: () => void;
}

/** One thing of a list. */
export function RecordRow({ name, value, detail, over = false, onOpen }: RecordRowProps) {
  const { editable } = useEditor("clubs");
  const id = useId();
  return (
    <li className={over ? "record-row over" : "record-row"}>
      <div className="record-line">
        <span id={`${id}-name`} className="record-name">
          {name}
        </span>
        {editable ? (
          <button
            id={id}
            type="button"
            className="record-value"
            aria-haspopup="dialog"
            aria-labelledby={`${id}-name ${id}`}
            data-tip={text.changeTitle}
            onClick={onOpen}
          >
            {value}
          </button>
        ) : (
          <span className="record-value">{value}</span>
        )}
      </div>
      {detail ? <p className="record-detail">{detail}</p> : null}
    </li>
  );
}

/** `rows`, no more than `limit` of them until all are asked for, and the button that asks. */
export function useFolded(limit: number): {
  cut: <T>(rows: readonly T[]) => readonly T[];
  more: (count: number) => ReactNode;
} {
  const [all, setAll] = useState(false);
  const { showAll, showFewer } = profileTabsText.roleFit;
  return {
    cut: (rows) => (all ? rows : rows.slice(0, limit)),
    more: (count) =>
      count > limit && (
        <button type="button" className="ghost record-more" onClick={() => setAll(!all)}>
          {all ? showFewer : showAll(count)}
        </button>
      ),
  };
}

/** The foot of a group: the rest of a long list, and the button that opens a dialog. */
export function RecordFoot({ more, label, onOpen }: { more?: ReactNode; label: string; onOpen: () => void }) {
  const { editable, readOnlyNote } = useEditor("clubs");
  return (
    <div className="ties-foot record-foot">
      {more}
      <button
        type="button"
        className="heal-toggle"
        aria-haspopup="dialog"
        disabled={!editable}
        data-tip={editable ? undefined : readOnlyNote}
        onClick={onOpen}
      >
        {label}
      </button>
    </div>
  );
}

interface RecordGroupProps {
  title: string;
  /** What the group's (i) says. */
  note?: string | null;
  /** Said instead of the rows of an empty list. */
  none: string;
  /** The button that adds something. */
  add: string;
  onAdd: () => void;
  /** A name for the group, which the styles and the tests go by. */
  className?: string;
  /** The rows. */
  children: ReactNode;
}

/** How many rows a group shows until all are asked for. */
const ROWS = 6;

/** A list of the club's: its rows and the button that adds one. */
export function RecordGroup({ title, note, none, add, onAdd, className, children }: RecordGroupProps) {
  const folded = useFolded(ROWS);
  const rows = Children.toArray(children);
  return (
    <section className={className ? `profile-group ${className}` : "profile-group"}>
      <GroupTitle note={note}>{title}</GroupTitle>
      {rows.length === 0 ? <p className="note">{none}</p> : <ul className="record-rows">{folded.cut(rows)}</ul>}
      <RecordFoot more={folded.more(rows.length)} label={add} onOpen={onAdd} />
    </section>
  );
}

interface RecordDialogProps {
  title: string;
  /** What it is about, under the title. */
  about: ReactNode;
  /** Whether the inputs hold something else than the game has, and all of it can be sent. */
  ready: boolean;
  onSave: () => Promise<unknown>;
  /** Takes it away; left out for something new, and for what cannot go. */
  onRemove?: () => Promise<unknown>;
  onClose: () => void;
  /** Beside the buttons: what the game does with a change. */
  foot?: ReactNode;
  className?: string;
  children: ReactNode;
}

/**
 * The dialog of one thing: its inputs, Save, Remove and Cancel. While it is written they all wait; once it is, the dialog
 * closes and the profile reads the game again.
 */
export function RecordDialog(props: RecordDialogProps) {
  const { title, about, ready, onSave, onRemove, onClose, foot, className = "", children } = props;
  const { onEdited } = useContext(EditorContext);
  const base = useId();
  const dialog = useRef<HTMLDivElement>(null);
  const [busy, setBusy] = useState(false);
  const [failure, setFailure] = useState<string | null>(null);
  useModal(dialog, !busy, onClose);

  // Focus goes to the first input, and once the dialog is gone back to the button that opened it.
  const opener = useRef(document.activeElement);
  useEffect(() => {
    const button = opener.current;
    dialog.current?.querySelector<HTMLElement>(".record-fields :is(input, select, button)")?.focus();
    return () => {
      if (button instanceof HTMLElement && button.isConnected) {
        button.focus();
      }
    };
  }, []);

  const run = async (change: () => Promise<unknown>) => {
    setBusy(true);
    setFailure(null);
    try {
      await change();
      onEdited();
      onClose();
    } catch (e) {
      setFailure(describeError(e));
      setBusy(false);
    }
  };

  return createPortal(
    // A click beside the dialog does nothing, and keeps focus where it is.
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
        className={`modal move-dialog record-dialog ${className}`.trim()}
        role="dialog"
        aria-modal="true"
        aria-labelledby={`${base}-title`}
        aria-describedby={`${base}-about`}
        aria-busy={busy || undefined}
        tabIndex={-1}
      >
        <header className="modal-head">
          <h2 id={`${base}-title`}>{title}</h2>
          <p id={`${base}-about`} className="move-player">
            {about}
          </p>
        </header>
        <div className="modal-body">
          <fieldset className="record-fields" disabled={busy}>
            {children}
          </fieldset>
        </div>
        {failure !== null && (
          <div className="banner move-error" role="alert">
            {failure}
          </div>
        )}
        <footer className="modal-foot">
          <span className="move-foot-note">{foot}</span>
          <button type="button" className="primary" disabled={busy || !ready} onClick={() => void run(onSave)}>
            {busy ? text.saving : text.save}
          </button>
          {onRemove && (
            <button type="button" className="record-remove" disabled={busy} onClick={() => void run(onRemove)}>
              {text.remove}
            </button>
          )}
          <button type="button" disabled={busy} onClick={onClose}>
            {text.cancel}
          </button>
        </footer>
      </div>
    </div>,
    document.body,
  );
}

interface TermProps {
  id: string;
  label: string;
  /** What stands under the input: why it cannot be sent, or what it means. */
  note?: { message: string; invalid: boolean } | null;
  children: ReactNode;
}

/** An input of a dialog under its name. */
export function Term({ id, label, note = null, children }: TermProps) {
  return (
    <div className="move-term">
      <label htmlFor={id}>{label}</label>
      {children}
      {note && (
        <p id={`${id}-note`} className={note.invalid ? "move-note invalid" : "move-note"}>
          {note.message}
        </p>
      )}
    </div>
  );
}

/**
 * How an input stands: `text` is what it holds and `value` what that is worth, null for what cannot be sent; `was` is
 * what the game has, null for something new, whose inputs are not marked as changed nor, while empty, as wrong.
 */
export function standing<T extends number | string>(text: string, value: T | null, was: T | null): Verdict {
  if (value === null) {
    return was === null && text === "" ? { status: "same" } : { status: "invalid" };
  }
  return was === null || value === was ? { status: "same" } : { status: "changed", value: 0 };
}

/**
 * The pounds an amount typed in the chosen currency stands for: `was` while it is that amount as shown, so that it is
 * not rounded for nothing. Null for what is no whole amount, or more than `most`.
 */
export function poundsIn(text: string, was: number | null, most: number): number | null {
  const shown = Number(text.trim());
  if (text.trim() === "" || !Number.isInteger(shown) || shown < 0) {
    return null;
  }
  const pounds = was !== null && shown === toShown(was) ? was : toPounds(shown);
  return pounds > most ? null : pounds;
}

/** The day a date input holds, as a number like 20290630: null unless it is a real one from `first` on. */
export function dayIn(text: string, first: number): number | null {
  const day = numberFromIso(text);
  return day === null || day < first || day > LAST_DAY ? null : day;
}

interface InputProps {
  id: string;
  value: string;
  verdict: Verdict;
  onChange: (value: string) => void;
}

/** An amount of money, with the sign of the currency before it. */
export function MoneyInput({ id, value, verdict, onChange }: InputProps) {
  return (
    <span className="move-money">
      <span className="move-unit" aria-hidden="true">
        {currencySymbol}
      </span>
      <NumberInput id={id} value={value} verdict={verdict} onChange={onChange} />
    </span>
  );
}

/** A number; `step` is 1 but for one with decimals, and `short` makes the input of a small one narrow. */
export function NumberInput({
  id,
  value,
  verdict,
  step = 1,
  short = false,
  onChange,
}: InputProps & { step?: number; short?: boolean }) {
  return (
    <input
      id={id}
      className={short ? `${inputClass(verdict)} move-sell-on` : inputClass(verdict)}
      type="number"
      min={0}
      step={step}
      value={value}
      aria-invalid={verdict.status === "invalid" || undefined}
      onChange={(e) => onChange(e.currentTarget.value)}
      // A wheel turned over the focused input would change it: let go of it, so the dialog scrolls.
      onWheel={(e) => e.currentTarget.blur()}
    />
  );
}

/** A day; `first` is the earliest it takes, a number like 20280701 (see `dayIn`). */
export function DayInput({ id, value, verdict, first, onChange }: InputProps & { first: number }) {
  return (
    <input
      id={id}
      className={inputClass(verdict)}
      type="date"
      min={isoFromNumber(first)}
      max={isoFromNumber(LAST_DAY)}
      value={value}
      aria-invalid={verdict.status === "invalid" || undefined}
      onChange={(e) => onChange(e.currentTarget.value)}
    />
  );
}

/** A choice of codes by their names. */
export function CodeSelect({
  id,
  value,
  was,
  codes,
  name,
  onChange,
}: {
  id: string;
  value: number;
  /** The code the game has; null for something new. */
  was: number | null;
  codes: readonly number[];
  name: (code: number) => string;
  onChange: (code: number) => void;
}) {
  return (
    <select
      id={id}
      className={was !== null && value !== was ? "move-input changed" : "move-input"}
      value={value}
      onChange={(e) => onChange(Number(e.currentTarget.value))}
    >
      {codes.map((code) => (
        <option key={code} value={code}>
          {name(code)}
        </option>
      ))}
    </select>
  );
}
