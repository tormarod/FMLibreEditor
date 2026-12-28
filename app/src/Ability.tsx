// The current and the potential ability, and what keeps them out of sight while the user has them hidden (see
// appearance.ts). A hidden value is a mark of one width, whatever the value, until the pointer rests on it or the
// keyboard reaches it. Until then the value is not in the page at all: no text, no hover text, no bar or colour.

import { useState, type CSSProperties, type ReactNode } from "react";
import { HIDDEN_MARK, useHidden, type Hidden } from "./appearance";
import { appearanceText, profileText } from "./labels";

interface ConcealedProps {
  /** Which ability the value is, or gives away. */
  kind: keyof Hidden;
  /** The value as it shows when it is not hidden. */
  children: ReactNode;
  className?: string;
}

/** `children` as they are; while `kind` is hidden, the mark, which shows them while pointed at or focused. */
export function Concealed({ kind, children, className }: ConcealedProps) {
  const hidden = useHidden()[kind];
  const [pointed, setPointed] = useState(false);
  const [focused, setFocused] = useState(false);
  if (!hidden) {
    return <>{children}</>;
  }
  const shown = pointed || focused;
  const name = kind === "current" ? appearanceText.hiddenCurrent : appearanceText.hiddenPotential;
  return (
    <span
      className={className === undefined ? "concealed" : `${className} concealed`}
      tabIndex={0}
      // The value is read out as it comes into the page.
      role="status"
      aria-label={shown ? undefined : name}
      onMouseEnter={() => setPointed(true)}
      onMouseLeave={() => setPointed(false)}
      onFocus={() => setFocused(true)}
      onBlur={() => setFocused(false)}
    >
      {shown ? children : HIDDEN_MARK}
    </span>
  );
}

/** The ability the field `key` holds, for a value shown by its field; null for any other field. */
export function abilityKind(key: string): keyof Hidden | null {
  return key === "current_ability" ? "current" : key === "potential_ability" ? "potential" : null;
}

/** `children`, a value of the field `field`, concealed where that is a hidden ability. */
export function ConcealedField({ field, children }: { field: string; children: ReactNode }) {
  const kind = abilityKind(field);
  return kind === null ? <>{children}</> : <Concealed kind={kind}>{children}</Concealed>;
}

/** Current or potential ability (1–200) with a bar; negative potentials are ranges. */
export function Ability({ value, kind }: { value: number; kind: keyof Hidden }) {
  const hidden = useHidden()[kind];
  if (hidden) {
    return (
      <Concealed kind={kind} className="ability">
        {value}
      </Concealed>
    );
  }
  if (value < 0) {
    return (
      <span className="ability range" title={profileText.potentialRange}>
        {value}
      </span>
    );
  }
  const style = { "--fill": `${Math.min(100, value / 2)}%` } as CSSProperties;
  return (
    <span className="ability" style={style}>
      {value}
    </span>
  );
}
