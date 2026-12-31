// The Transfer windows group in the panel of a competition: the days its clubs may trade on, this season and next, and
// a form in a window's row that gives it other days, for this season alone or the seasons after it too. What the game
// makes itself (UEFA's and the Club World Cup's windows) is shown and left alone.

import { useContext, useEffect, useId, useRef, useState } from "react";
import { dateFromNumber, isoFromNumber, numberFromDate, numberFromIso, setTransferWindow, transferWindows } from "./editing";
import { describeError, formatDate, formatDateRange } from "./format";
import { competitionsText } from "./labels";
import { GroupTitle } from "./ProfileParts";
import type { FmDate, TransferWindow, WindowsRead } from "./types";
import { EditorContext, useEditor } from "./useProfileEditing";

const text = competitionsText.windows;

const isoOf = (date: FmDate | null) => (date === null ? "" : isoFromNumber(numberFromDate(date)));

/** The days a window is open on; "Set by the game" where it counts them another way. */
const daysText = (opens: FmDate | null, closes: FmDate | null) =>
  opens === null || closes === null ? text.unknown : formatDateRange(opens, closes);

/** `version` changes when the game's data was read again, or something was written: the windows are asked for again. */
export function TransferWindows({ competition, version }: { competition: number; version: number }) {
  const { changesWindows } = useContext(EditorContext);
  const [read, setRead] = useState<{ of: number; found: WindowsRead } | null>(null);
  const [failure, setFailure] = useState<string | null>(null);
  const [changing, setChanging] = useState<number | null>(null);

  useEffect(() => {
    if (!changesWindows) {
      return;
    }
    let cancelled = false;
    transferWindows(competition).then(
      (found) => {
        if (!cancelled) {
          setRead({ of: competition, found });
          setFailure(null);
        }
      },
      (e) => !cancelled && setFailure(describeError(e)),
    );
    return () => {
      cancelled = true;
    };
  }, [changesWindows, competition, version]);

  // Where the editor does not know this version's windows there is no group: the rules above say what is not known.
  const found = read !== null && read.of === competition ? read.found : null;
  if (!changesWindows || (found !== null && found.unavailable !== null)) {
    return null;
  }

  return (
    <section className="profile-group transfer-windows">
      <GroupTitle note={found !== null && found.windows.length > 0 ? text.info : null}>{text.title}</GroupTitle>
      {found === null && failure === null && <p className="note">{text.reading}</p>}
      {failure !== null && (
        <p className="move-note invalid" role="alert">
          {failure}
        </p>
      )}
      {found !== null && found.windows.length === 0 && <p className="note">{text.none}</p>}
      {found !== null && found.windows.length > 0 && (
        <table className="rule-table window-table">
          <thead>
            <tr>
              <th>{text.columns.window}</th>
              <th>{text.columns.current}</th>
              <th>{text.columns.next}</th>
              <th />
            </tr>
          </thead>
          <tbody>
            {found.windows.map((window) => (
              <WindowRow
                key={window.index}
                competition={competition}
                window={window}
                changing={changing === window.index}
                onChange={(on) => setChanging(on ? window.index : null)}
                onSaved={(windows) => {
                  setRead({ of: competition, found: { unavailable: null, windows } });
                  setChanging(null);
                }}
              />
            ))}
          </tbody>
        </table>
      )}
    </section>
  );
}

interface WindowRowProps {
  competition: number;
  window: TransferWindow;
  changing: boolean;
  onChange: (on: boolean) => void;
  onSaved: (windows: TransferWindow[]) => void;
}

/** A window's days, and under them, while it is being changed, the form with its new ones. */
function WindowRow({ competition, window, changing, onChange, onSaved }: WindowRowProps) {
  const { editable, readOnlyNote } = useEditor("competitions");
  const button = useRef<HTMLButtonElement>(null);
  const wasChanging = useRef(false);

  // Once the form is gone, focus goes back to the button that opened it.
  useEffect(() => {
    if (wasChanging.current && !changing) {
      button.current?.focus();
    }
    wasChanging.current = changing;
  }, [changing]);

  const days = daysText(window.opens, window.closes);
  return (
    <>
      <tr data-window={window.index}>
        <th scope="row">
          <span className="rule-who">{text.kinds[window.kind]}</span>
          {window.open && <span className="tag window-open">{text.open}</span>}
        </th>
        <td>{days}</td>
        <td className="muted">{daysText(window.nextOpens, window.nextCloses)}</td>
        <td className="window-actions">
          <button
            ref={button}
            type="button"
            className="link-button window-change"
            aria-label={text.changeOf(days)}
            aria-expanded={changing}
            disabled={!editable || !window.changeable}
            data-tip={!window.changeable ? text.fixedTitle : editable ? undefined : readOnlyNote}
            onClick={() => onChange(!changing)}
          >
            {text.change}
          </button>
        </td>
      </tr>
      {changing && (
        <tr className="window-form-row">
          <td colSpan={4}>
            <WindowForm competition={competition} window={window} onCancel={() => onChange(false)} onSaved={onSaved} />
          </td>
        </tr>
      )}
    </>
  );
}

interface WindowFormProps {
  competition: number;
  window: TransferWindow;
  onCancel: () => void;
  onSaved: (windows: TransferWindow[]) => void;
}

function WindowForm({ competition, window, onCancel, onSaved }: WindowFormProps) {
  const { onEdited } = useContext(EditorContext);
  const noteId = useId();
  const [opensText, setOpensText] = useState(isoOf(window.opens));
  const [closesText, setClosesText] = useState(isoOf(window.closes));
  const [later, setLater] = useState(false);
  const [saving, setSaving] = useState(false);
  const [failure, setFailure] = useState<string | null>(null);

  const [first, last] = [numberFromDate(window.first), numberFromDate(window.last)];
  const [opens, closes] = [numberFromIso(opensText), numberFromIso(closesText)];
  const good = opens !== null && closes !== null && first <= opens && opens <= closes && closes <= last;
  const same = opensText === isoOf(window.opens) && closesText === isoOf(window.closes);

  const save = async () => {
    if (opens === null || closes === null) {
      return;
    }
    setSaving(true);
    setFailure(null);
    try {
      const from = window.opens === null ? null : numberFromDate(window.opens);
      const { windows } = await setTransferWindow(competition, window.index, from, opens, closes, later);
      onEdited();
      onSaved(windows);
    } catch (e) {
      setFailure(describeError(e));
      setSaving(false);
    }
  };

  const day = (label: string, value: string, set: (value: string) => void, part: "opens" | "closes") => (
    <label>
      <span>{label}</span>
      <input
        className={`move-input move-day${good ? "" : " invalid"}`}
        type="date"
        data-day={part}
        min={isoFromNumber(first)}
        max={isoFromNumber(last)}
        value={value}
        readOnly={saving}
        aria-invalid={!good || undefined}
        aria-describedby={good ? undefined : noteId}
        onChange={(event) => set(event.currentTarget.value)}
      />
    </label>
  );

  return (
    <form
      className="window-form"
      onSubmit={(event) => {
        event.preventDefault();
        if (good && !saving && (!same || later)) {
          void save();
        }
      }}
      onKeyDown={(event) => {
        // Escape is the form's: the panel around it stays open.
        if (event.key === "Escape" && !saving) {
          event.stopPropagation();
          onCancel();
        }
      }}
    >
      {day(text.opens, opensText, setOpensText, "opens")}
      {day(text.closes, closesText, setClosesText, "closes")}
      <label className="window-later">
        <input type="checkbox" checked={later} disabled={saving} onChange={(event) => setLater(event.currentTarget.checked)} />
        <span>{text.later}</span>
      </label>
      <span className="window-buttons">
        <button type="submit" className="primary" disabled={saving || !good || (same && !later)}>
          {saving ? text.saving : text.save}
        </button>
        <button type="button" disabled={saving} onClick={onCancel}>
          {text.cancel}
        </button>
      </span>
      {!good && (
        <p id={noteId} className="move-note invalid">
          {text.invalid(formatDate(dateFromNumber(first)), formatDate(dateFromNumber(last)))}
        </p>
      )}
      {failure !== null && (
        <p className="move-note invalid" role="alert">
          {failure}
        </p>
      )}
    </form>
  );
}
