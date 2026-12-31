// What a player does in a match beside the others of his kind in his league, as a radar: a spoke for each figure his
// part of the pitch is judged by, as long as the share of them he does better than. The dashed ring half way out is the
// league's middle. The figures themselves stand in the table beside it (see PlayerSeason.tsx).

import { formatNumber } from "./format";
import { seasonText as text } from "./labels";
import { statName } from "./seasonStats";
import type { StatKey } from "./types";

/** The drawing's size in its own units, near the pixels it gets. */
const WIDTH = 380;
const HEIGHT = 292;
const RADIUS = 98;
const CENTRE = { x: WIDTH / 2, y: HEIGHT / 2 };

/** How far outside the last ring a name stands, and how tall a line of it is. */
const GAP = 14;
const LINE = 13;

/** A name longer than this goes over two lines, broken where a word ends nearest its middle. */
const LONG = 14;

const RINGS = [25, 50, 75, 100];

export interface RadarSpoke {
  key: StatKey;
  /** Of a hundred of the others, how many he does better than. */
  percentile: number;
  /** Its hover text. */
  told: string;
}

function linesOf(name: string): string[] {
  if (name.length <= LONG || !name.includes(" ")) {
    return [name];
  }
  const breaks = [...name].flatMap((letter, at) => (letter === " " ? [at] : []));
  const middle = breaks.reduce((best, at) =>
    Math.abs(at - name.length / 2) < Math.abs(best - name.length / 2) ? at : best,
  );
  return [name.slice(0, middle), name.slice(middle + 1)];
}

export function SeasonRadar({ name, spokes }: { name: string; spokes: readonly RadarSpoke[] }) {
  // The first figure points up; the rest follow clockwise.
  const angle = (at: number) => (at * 2 * Math.PI) / spokes.length - Math.PI / 2;
  const point = (at: number, share: number) => ({
    x: CENTRE.x + Math.cos(angle(at)) * RADIUS * (share / 100),
    y: CENTRE.y + Math.sin(angle(at)) * RADIUS * (share / 100),
  });
  const path = (share: (at: number) => number) =>
    spokes
      .map((_, at) => point(at, share(at)))
      .map(({ x, y }) => `${x.toFixed(1)},${y.toFixed(1)}`)
      .join(" ");

  return (
    <svg
      className="season-radar"
      viewBox={`0 0 ${WIDTH} ${HEIGHT}`}
      role="img"
      aria-label={`${name}: ${spokes.map(({ key, percentile }) => `${statName(key)} ${percentile}`).join(", ")}`}
    >
      <g className="radar-rings">
        {RINGS.map((ring) => (
          <polygon key={ring} points={path(() => ring)} data-middle={ring === 50 || undefined}>
            {ring === 50 && <title>{text.radarMiddle}</title>}
          </polygon>
        ))}
        {spokes.map(({ key }, at) => {
          const end = point(at, 100);
          return <line key={key} x1={CENTRE.x} y1={CENTRE.y} x2={end.x} y2={end.y} />;
        })}
      </g>
      <polygon className="radar-shape" points={path((at) => spokes[at].percentile)} />
      {spokes.map(({ key, percentile, told }, at) => {
        const spot = point(at, percentile);
        const label = point(at, 100 + (GAP * 100) / RADIUS);
        const across = Math.cos(angle(at));
        const down = Math.sin(angle(at));
        const lines = linesOf(statName(key));
        // The block of the name and its number is set so that it stands clear of the ring on every side.
        const top = label.y - (LINE * lines.length) / 2 + (down * LINE * lines.length) / 2;
        const anchor = Math.abs(across) < 0.2 ? "middle" : across > 0 ? "start" : "end";
        return (
          <g key={key} className="radar-spoke">
            <title>{told}</title>
            <circle className="radar-hit" cx={spot.x} cy={spot.y} r={12} />
            <circle className="radar-point" cx={spot.x} cy={spot.y} r={3.5} />
            <text x={label.x} y={top} textAnchor={anchor}>
              {lines.map((line, row) => (
                <tspan key={line} x={label.x} dy={row === 0 ? "0" : LINE}>
                  {line}
                </tspan>
              ))}
              <tspan className="radar-number" x={label.x} dy={LINE + 1}>
                {formatNumber(percentile)}
              </tspan>
            </text>
          </g>
        );
      })}
    </svg>
  );
}
