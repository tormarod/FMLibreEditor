// What the watch lists and the automations have to say at the foot of the window, for a few seconds: that a player was
// put in a list, that notices came while the user played, or what ran by itself, with the button that shows them.

import { useCallback, useEffect, useState } from "react";
import { scoutingText } from "./labels";
import { saySomething, useSaid } from "./watch";

const text = scoutingText.watch;

/** How long a line stays, and how long news does. */
const LINE_MS = 3500;
const NEWS_MS = 12_000;

interface WatchToastProps {
  /** Shows the notices, and the automations. */
  onShow: () => void;
  onAutomations: () => void;
}

export function WatchToast({ onShow, onAutomations }: WatchToastProps) {
  const said = useSaid();
  const [held, setHeld] = useState(false);
  const gone = useCallback(() => saySomething(null), []);
  useEffect(() => {
    if (said === null) {
      // Taken away under the pointer: no event tells that it left.
      setHeld(false);
      return;
    }
    if (held) {
      return;
    }
    const timer = window.setTimeout(gone, "line" in said ? LINE_MS : NEWS_MS);
    return () => window.clearTimeout(timer);
  }, [said, held, gone]);
  if (said === null) {
    return null;
  }
  const news = !("line" in said);
  return (
    <div
      className="written-notice watch-toast"
      data-news={news || undefined}
      role="status"
      onMouseEnter={() => setHeld(true)}
      onMouseLeave={() => setHeld(false)}
      onFocus={() => setHeld(true)}
      onBlur={() => setHeld(false)}
    >
      <span>{"line" in said ? said.line : "ran" in said ? said.ran : text.fresh(said.fresh)}</span>
      {news && (
        <button
          type="button"
          onClick={() => {
            gone();
            ("ran" in said ? onAutomations : onShow)();
          }}
        >
          {text.show}
        </button>
      )}
    </div>
  );
}
