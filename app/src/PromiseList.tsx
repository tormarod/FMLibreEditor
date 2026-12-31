// The promises between a player or a member of staff and his manager, in the Contract tab of his profile, and on a human
// manager's own all those he gave: what each is about, whom it is with, and how long it still runs or how it came out.
// Its buttons have an open one run a year longer, have it count as kept, and take it away. Like healing, they ask no
// question: each change is logged like any other and undone from the Changes view.

import { useEffect, useState } from "react";
import { changePromise, numberFromDate } from "./editing";
import { describeError, formatDate } from "./format";
import { peopleText } from "./labels";
import type { FmDate, PersonPromise } from "./types";
import { useEditor } from "./useProfileEditing";

const text = peopleText.promises;

/** What a promise is about, with the competition it names. */
export function promiseText(about: string, competition: string | null): string {
  const named = competition ?? text.competition;
  switch (about) {
    case "win":
      return text.win(named);
    case "challenge":
      return text.challenge(named);
    case "reach":
      return text.reach(named);
    case "finish":
      return text.finish(named);
    default:
      return text.about[about] ?? about;
  }
}

/** A year after `day`; the last day of February for one on the 29th. */
function yearLater({ year, month, day }: FmDate): FmDate {
  const lastDay = new Date(Date.UTC(year + 1, month, 0)).getUTCDate();
  return { year: year + 1, month, day: Math.min(day, lastDay) };
}

interface PromiseListProps {
  entity: "player" | "staff";
  uid: number;
  promises: PersonPromise[];
}

export function PromiseList({ entity, uid, promises }: PromiseListProps) {
  const { editable, readOnlyNote, onEdited } = useEditor("fitness");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  // The buttons stay busy until the profile has read the game again.
  useEffect(() => {
    setBusy(false);
  }, [promises]);

  const change = async (promise: PersonPromise, edit: Parameters<typeof changePromise>[3]) => {
    if (busy) {
      return;
    }
    setBusy(true);
    setError(null);
    try {
      await changePromise(entity, uid, promise.id, edit);
      onEdited();
    } catch (e) {
      setError(describeError(e));
      setBusy(false);
    }
  };

  const row = (promise: PersonPromise) => {
    const about = promiseText(promise.about, promise.competition);
    const later = promise.until && yearLater(promise.until);
    const button = (label: string, tip: string, edit: Parameters<typeof changePromise>[3]) => (
      <button
        type="button"
        disabled={!editable}
        aria-disabled={busy || undefined}
        aria-label={`${label}: ${about}`}
        data-tip={editable ? tip : readOnlyNote}
        onClick={() => void change(promise, edit)}
      >
        {label}
      </button>
    );
    return (
      <li key={promise.id} className="tie-row">
        <span className="tie-target">
          <span className="injury-name">{about}</span>
          <span className="injury-dates">
            {[
              promise.other && (promise.given ? text.to(promise.other) : text.from(promise.other)),
              promise.state === "open"
                ? promise.until && text.until(formatDate(promise.until))
                : promise.state === "kept"
                  ? text.kept
                  : text.broken,
            ]
              .filter(Boolean)
              .join(" · ")}
          </span>
        </span>
        <span className="tie-actions">
          {promise.state === "open" && later && (
            button(text.extend, text.extendTitle(formatDate(later)), { until: numberFromDate(later) })
          )}
          {promise.state !== "kept" && button(text.keep, text.keepTitle, "keep")}
          {button(text.remove, text.removeTitle, "remove")}
        </span>
      </li>
    );
  };

  return (
    <div className="clauses">
      <div className="injuries-head">
        <h4>{text.heading}</h4>
      </div>
      {promises.length === 0 ? (
        <p className="note">{text.none}</p>
      ) : (
        <ul className="tie-rows promise-rows" aria-busy={busy || undefined}>
          {promises.map(row)}
        </ul>
      )}
      {error && <p className="banner">{error}</p>}
    </div>
  );
}
