// What the user's scouts make of players, as the player list and the profiles show it: the stars they give the current
// and the potential ability, the grade of their recommendation, and how well they know him (see scout_reports.rs). They
// are what the game itself shows, so a realistic career keeps them.

import type { CSSProperties, ReactNode } from "react";
import { formatDate, formatPercent } from "./format";
import { profileText, scoutsText as text } from "./labels";
import { Fact } from "./ProfileParts";
import type { ScoutsView } from "./types";

/** What the scouts say of a player, each a column of the player list. */
export type ScoutsPart = keyof typeof text.names;
const PARTS: readonly ScoutsPart[] = ["ability", "potential", "recommendation", "knowledge"];

/** The game's grades of a recommendation, each with the least of the 100 it stands for. It gives none to the lowest. */
const GRADES: readonly (readonly [grade: string, least: number])[] = [
  ["A+", 90], ["A", 82], ["A-", 76], ["B+", 72], ["B", 68], ["B-", 64], ["C+", 60], ["C", 56], ["C-", 52],
  ["D", 30], ["E", 20], ["F", 10],
];

/** The worst grade a filter asks for: the game's scouts write those below it of players they advise against. */
const WORST_ASKED = 52;

/** Of the 20 the scouts give: 11 to 20 are a half to five gold stars, 1 to 10 as many silver ones. */
const GOLD = 10;
const MOST = 20;

/** A recommendation of 0 to 100 as the game's grade. */
const gradeOf = (recommendation: number) => GRADES.find(([, least]) => recommendation >= least)?.[0];

/** As many stars as `halves` halves of one: "3½". */
function starCount(halves: number): string {
  const whole = Math.floor(halves / 2);
  return `${whole > 0 ? whole : ""}${halves % 2 === 1 ? "½" : ""}`;
}

/** A least that a filter asks for, "≥ 3½"; the best there is stands alone. */
const atLeast = (words: string, best: boolean) => (best ? words : `≥ ${words}`);

/** What the filters of the player list ask for at least: gold stars, one to five, and grades. The best first. */
export const STAR_CHOICES: readonly { value: string; label: string }[] = Array.from({ length: 9 }, (_, at) => ({
  value: String(MOST - at),
  label: `${atLeast(starCount(MOST - at - GOLD), at === 0)} ★`,
}));
export const GRADE_CHOICES: readonly { value: string; label: string }[] = GRADES.filter(
  ([, least]) => least >= WORST_ASKED,
).map(([grade, least], at) => ({ value: String(least), label: atLeast(grade, at === 0) }));

/** The range of stars in words: "Stars: 3–4½". */
function starsText([least, most]: ScoutsView["ability"]): string {
  if (most > GOLD && least <= GOLD) {
    return `${text.silver(starCount(least))} – ${text.stars(starCount(most - GOLD))}`;
  }
  const [low, high] = most > GOLD ? [least - GOLD, most - GOLD] : [least, most];
  const range = low === high ? starCount(low) : `${starCount(low)}–${starCount(high)}`;
  return most > GOLD ? text.stars(range) : text.silver(range);
}

/** The five stars of an ability: as many whole ones as the scouts are sure of, and faint ones up to what it may be. */
export function ScoutStars({ stars }: { stars: ScoutsView["ability"] }) {
  const [least, most] = stars;
  const gold = most > GOLD;
  const part = (halves: number) => `${Math.max(0, gold ? halves - GOLD : halves) * 10}%`;
  const words = starsText(stars);
  return (
    <span
      className={gold ? "scout-stars" : "scout-stars silver"}
      role="img"
      aria-label={words}
      title={words}
      style={{ "--sure": part(least), "--most": part(most) } as CSSProperties}
    />
  );
}

/**
 * How much the scouts recommend a player: the game's grade, with the number behind it in its hover text. It is the one
 * on the Scout side of the game's report; its lists show one that also counts the analyst's, which it keeps nowhere.
 */
export function ScoutGrade({ view }: { view: ScoutsView }) {
  const grade = gradeOf(view.recommendation);
  const title = `${text.names.recommendation}: ${view.recommendation}/100\n${text.overall}`;
  return (
    <span className={grade ? "scout-grade" : "muted"} title={title}>
      {grade ?? profileText.none}
    </span>
  );
}

/** How well the scouts know him, with the day of their report in its hover text. */
export function ScoutKnowledge({ view }: { view: ScoutsView }) {
  return (
    <span title={[text.names.knowledge, formatDate(view.date)].filter(Boolean).join(" · ")}>
      {formatPercent(view.knowledge)}
    </span>
  );
}

/** All they say of him, on a line of his profile. */
export function ScoutLine({ view }: { view: ScoutsView }) {
  const parts: Record<ScoutsPart, ReactNode> = {
    ability: <ScoutStars stars={view.ability} />,
    potential: <ScoutStars stars={view.potential} />,
    recommendation: <ScoutGrade view={view} />,
    knowledge: <ScoutKnowledge view={view} />,
  };
  return (
    <dl className="stats scout-line">
      <Fact label={text.heading}>
        {PARTS.map((part) => (
          <span key={part}>
            <span className="muted">{text.heads[part]}</span> {parts[part]}
          </span>
        ))}
      </Fact>
    </dl>
  );
}
