import type { CSSProperties } from "react";
import { profileText, realisticText } from "./labels";
import { abilityText, isUnknown } from "./realistic";

/**
 * Current or potential ability (1–200) with a bar; negative potentials are ranges. In a realistic career it may be
 * the range it is in, or a question mark (see realistic.ts).
 */
export function Ability({ value }: { value: number }) {
  const text = abilityText(value);
  if (value < 0 || isUnknown(value)) {
    return (
      <span className="ability range" title={value < 0 ? profileText.potentialRange : realisticText.hidden}>
        {text}
      </span>
    );
  }
  const style = { "--fill": `${Math.min(100, value / 2)}%` } as CSSProperties;
  return (
    <span className={text === String(value) ? "ability" : "ability band"} style={style}>
      {text}
    </span>
  );
}
