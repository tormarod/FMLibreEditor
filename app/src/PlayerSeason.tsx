// The Statistics tab of a player's profile: what he did this season, one row for each kind of match, and how he
// compares with those who play his part of the pitch in his league. The figures are the game's; how well he plays is
// the editor's own estimate (see season_stats.rs). Nothing here writes to the game.

import { useState } from "react";
import { formatNumber, formatPercent } from "./format";
import { InfoTip } from "./InfoTip";
import { profileTabsText, seasonText as text } from "./labels";
import { NationFlag, WithPicture } from "./Picture";
import { useProfileDetails } from "./ProfileParts";
import { fitBand } from "./ScoutParts";
import { SeasonRadar } from "./SeasonRadar";
import { isPer90, statFigure, statLabel, statName } from "./seasonStats";
import { SkeletonBlocks } from "./Skeleton";
import type { ComparedStat, LeagueStanding, PlayerSeason, SeasonRow, StatKey } from "./types";

/** How many blocks stand in the skeleton while the season is read: the table and the comparison. */
const SKELETON_BLOCKS = 2;

/** Fewer figures than this make no radar. */
const LEAST_SPOKES = 5;

interface SeasonTabProps {
  uid: number;
  name: string;
  goalkeeper: boolean;
  version: number;
}

export function SeasonTab({ uid, name, goalkeeper, version }: SeasonTabProps) {
  const loaded = useProfileDetails<PlayerSeason>("player_season", uid, version);
  if (!loaded) {
    return (
      <>
        <SkeletonBlocks count={SKELETON_BLOCKS} />
        <p className="profile-status sr-only" role="status">
          {text.loading}
        </p>
      </>
    );
  }
  if (loaded.error !== undefined || !loaded.details) {
    return (
      <div className="banner" role="alert">
        {loaded.error}
      </div>
    );
  }
  const { rows, league } = loaded.details;
  return (
    <>
      <section className="profile-group season-matches">
        <h3>{text.title}</h3>
        {rows.length === 0 ? <p className="note">{text.noMatches}</p> : <Matches rows={rows} goalkeeper={goalkeeper} />}
      </section>
      {league && <Standing key={uid} name={name} league={league} />}
    </>
  );
}

/** A count of a match table, with a zero kept quiet. */
const Count = ({ value, title, className = "" }: { value: number; title?: string; className?: string }) => (
  <td className={`num ${value === 0 ? "muted " : ""}${className}`} title={title}>
    {formatNumber(value)}
  </td>
);

function Matches({ rows, goalkeeper }: { rows: readonly SeasonRow[]; goalkeeper: boolean }) {
  // One kind of match needs no row that adds it up.
  const kinds = rows.filter((row) => row.kind !== "club" && row.kind !== "friendly").length;
  const shown = rows.filter((row) => row.kind !== "club" || kinds > 1);
  const two = (key: StatKey, value: number | null) => (value === null ? text.none : statFigure(key, value));
  const heads: [label: string, title: string, className?: string][] = [
    [text.short.appearances, text.appearancesTitle],
    [text.short.minutes, statName("minutes")],
    ...(goalkeeper
      ? ([
          [text.short.conceded, statName("conceded90")],
          [text.short.cleanSheets, statName("cleanSheets")],
        ] as [string, string][])
      : ([
          [text.short.goals, statName("goals")],
          [text.short.assists, statName("assists")],
          [text.short.xg, statName("xg")],
          [text.short.xa, statName("xa")],
        ] as [string, string][])),
    [text.short.playerOfTheMatch, statName("playerOfTheMatch"), "season-best"],
    [text.short.cards, text.cardsTitle],
    [text.short.rating, statName("rating")],
  ];
  return (
    <div className="season-scroll">
      <table className="grid season-table">
        <thead>
          <tr>
            <th>{text.competition}</th>
            {heads.map(([label, title, className = ""]) => (
              <th key={title} className={`num ${className}`} title={title}>
                {label}
              </th>
            ))}
          </tr>
        </thead>
        <tbody>
          {shown.map((row) => (
            <tr key={row.kind} data-kind={row.kind}>
              <th scope="row">{text.kinds[row.kind]}</th>
              <td className="num">
                {formatNumber(row.starts)}
                {row.substitute > 0 && <span className="muted"> ({formatNumber(row.substitute)})</span>}
              </td>
              <td className="num">{formatNumber(row.minutes)}</td>
              {goalkeeper ? (
                <>
                  <Count value={row.conceded} />
                  <Count value={row.cleanSheets} />
                </>
              ) : (
                <>
                  <Count
                    value={row.goals}
                    title={row.penaltiesTaken > 0 ? text.penalties(row.penaltiesScored, row.penaltiesTaken) : undefined}
                  />
                  <Count value={row.assists} />
                  <td className="num">{two("xg", row.xg)}</td>
                  <td className="num">{two("xa", row.xa)}</td>
                </>
              )}
              <Count value={row.playerOfTheMatch} className="season-best" />
              <td className="num season-cards" title={text.cards(row.yellowCards, row.redCards)}>
                <span className={row.yellowCards === 0 ? "muted" : undefined}>{formatNumber(row.yellowCards)}</span>
                <span className="muted"> / </span>
                <span className={row.redCards === 0 ? "muted" : undefined}>{formatNumber(row.redCards)}</span>
              </td>
              <td className="num season-rating">{two("rating", row.rating)}</td>
            </tr>
          ))}
        </tbody>
      </table>
    </div>
  );
}

/** What a figure's hover text says: "Key passes /90: 1.84, league average 1.21, better than 87%". */
function told({ key, value, average, percentile }: ComparedStat): string {
  return [
    `${statLabel(key)}: ${value === null ? text.none : statFigure(key, value)}`,
    ...(average === null ? [] : [text.averageIs(statFigure(key, average))]),
    ...(percentile === null ? [] : [text.betterThan(formatPercent(percentile))]),
  ].join(" · ");
}

function Standing({ name, league }: { name: string; league: LeagueStanding }) {
  const [all, setAll] = useState(false);
  const main = league.figures.filter((figure) => figure.main);
  const spokes = main.flatMap((figure) =>
    figure.percentile === null ? [] : [{ key: figure.key, percentile: figure.percentile, told: told(figure) }],
  );
  const placed = league.performance !== null;
  const shown = all ? league.figures : main;
  const note = !league.enough
    ? text.tooLittle(formatNumber(league.needed))
    : !placed
      ? text.tooFew
      : !league.detailed
        ? text.partly
        : null;
  return (
    <section className="profile-group season-standing">
      <h3 className="with-aside">
        <WithPicture inline picture={<NationFlag uid={league.nationUid} />}>
          {league.name}
        </WithPicture>
        <span className="group-aside season-peers">
          {text.peers(text.groups[league.group], formatNumber(league.needed), league.peers)}
        </span>
      </h3>
      {note !== null && <p className="note season-note">{note}</p>}
      <div className={placed ? "season-compare" : "season-compare alone"}>
        {placed && (
          <div className="season-chart">
            {spokes.length >= LEAST_SPOKES && <SeasonRadar name={name} spokes={spokes} />}
            <Places league={league} />
          </div>
        )}
        <div>
          <table className="grid season-figures">
            <thead>
              <tr>
                <th>{text.statistic}</th>
                <th className="num">{text.his}</th>
                <th className="num">{text.average}</th>
                {placed && (
                  <th className="season-col-place" title={text.placeTitle}>
                    {text.place}
                  </th>
                )}
              </tr>
            </thead>
            <tbody>
              {shown.map((figure) => (
                <tr key={figure.key} data-stat={figure.key} title={told(figure)}>
                  <th scope="row">
                    {statName(figure.key)}
                    {isPer90(figure.key) && <span className="muted"> /90</span>}
                  </th>
                  <td className="num season-own">
                    {figure.value === null ? text.none : statFigure(figure.key, figure.value)}
                  </td>
                  <td className="num muted">
                    {figure.average === null ? text.none : statFigure(figure.key, figure.average)}
                  </td>
                  {placed && (
                    <td className="season-col-place">
                      {figure.percentile !== null && <Place percentile={figure.percentile} />}
                    </td>
                  )}
                </tr>
              ))}
            </tbody>
          </table>
          {league.figures.length > main.length && (
            <button type="button" className="role-fit-more" onClick={() => setAll(!all)}>
              {all ? profileTabsText.roleFit.showFewer : profileTabsText.roleFit.showAll(league.figures.length)}
            </button>
          )}
        </div>
      </div>
    </section>
  );
}

/** A place among a hundred: a bar in its band's colour, or in ink where more is not better, and its number. */
function Place({ percentile, plain = false }: { percentile: number; plain?: boolean }) {
  return (
    <span className="scout-fit">
      <span className="scout-bar" aria-hidden="true">
        <span
          data-band={plain ? undefined : fitBand(percentile)}
          className={plain ? "plain" : undefined}
          style={{ width: `${percentile}%` }}
        />
      </span>
      <span className="num">{formatNumber(percentile)}</span>
    </span>
  );
}

/** How he plays beside what he is worth and what he earns: his place among the same players by each. */
function Places({ league }: { league: LeagueStanding }) {
  const places = [
    { id: "performance", percentile: league.performance, plain: false },
    { id: "price", percentile: league.price, plain: true },
    { id: "wage", percentile: league.wage, plain: true },
  ] as const;
  return (
    <dl className="season-places">
      {places.map(
        ({ id, percentile, plain }) =>
          percentile !== null && (
            <div key={id} data-place={id} title={text.placesTitle[id](formatPercent(percentile))}>
              <dt>
                {text.places[id]}
                {id === "performance" && <InfoTip label={text.how.label} note={text.how.note} />}
              </dt>
              <dd>
                <Place percentile={percentile} plain={plain} />
              </dd>
            </div>
          ),
      )}
    </dl>
  );
}
