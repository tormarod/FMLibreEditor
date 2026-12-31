// "Value for money": the players who play best this season for what they cost, or for what they earn. Each is placed
// among those who play his part of the pitch in his own league and played enough: by how he plays, by his value and by
// his wage. The wider the gap between the first and the others, the better the buy.
//
// The figures are the game's; how well a player plays is the editor's own estimate (see season_stats.rs).

import { memo, useEffect, useMemo, useRef, useState } from "react";
import { toPounds } from "./currency";
import { currencySymbol, describeError, formatMoney, formatNumber, formatWage } from "./format";
import { InfoTip } from "./InfoTip";
import { positionLabel, scoutingText, seasonText, wagePerPeriodShort } from "./labels";
import { NationFlag } from "./Picture";
import { findPerformers } from "./scoutApi";
import { ClubLine, PlayerName, RowActions, shortMoney, shortWage } from "./ScoutParts";
import { STAT_GROUPS, statFigure, statLabel, statName } from "./seasonStats";
import { Picker } from "./Suggest";
import type {
  LeagueChoice,
  Performer,
  PerformerOrder,
  PerformerRequest,
  Performers,
  PlayerSummary,
  ScoutingOverview,
  StatGroup,
} from "./types";

const text = scoutingText.performers;

export const PERFORMER_ORDERS: readonly PerformerOrder[] = ["price", "wage", "performance"];

/** The leagues to look in, besides one of them by its UID. */
const LEVEL = "level";
const OWN = "own";
const ALL = "all";

/** What the user looks for; the numbers are kept as typed, and the league as "level", "own", "all" or a UID. */
export interface PerformerBrief {
  group: StatGroup | "";
  league: string;
  maxAge: string;
  maxValue: string;
  withinBudget: boolean;
  order: PerformerOrder;
}

export const DEFAULT_PERFORMER_BRIEF: PerformerBrief = {
  group: "",
  league: LEVEL,
  maxAge: "",
  maxValue: "",
  withinBudget: false,
  order: "price",
};

const DEBOUNCE_MS = 250;
const PAGE = 50;
const MOST = 500;

/** A whole number from what was typed, or null when it is empty or not a number. */
function wholeNumber(typed: string): number | null {
  const number = typed.trim() === "" ? NaN : Number(typed);
  return Number.isFinite(number) ? Math.max(0, Math.round(number)) : null;
}

const leagueName = ({ name, nation }: LeagueChoice) => (nation === null ? name : `${name} · ${nation}`);

interface ScoutPerformersProps {
  overview: ScoutingOverview;
  version: number;
  brief: PerformerBrief;
  onBrief: (patch: Partial<PerformerBrief>) => void;
  onOpen: (player: PlayerSummary) => void;
  onSimilar: (player: PlayerSummary) => void;
  onPlan: (player: PlayerSummary) => void;
  hidden: boolean;
}

export function ScoutPerformers({
  overview,
  version,
  brief,
  onBrief,
  onOpen,
  onSimilar,
  onPlan,
  hidden,
}: ScoutPerformersProps) {
  const briefKey = JSON.stringify(brief);
  const [limit, setLimit] = useState(PAGE);
  useEffect(() => setLimit(PAGE), [briefKey]);
  const [result, setResult] = useState<Performers | null>(null);
  const ownLeague = result?.ownLeague ?? null;
  const request: PerformerRequest = useMemo(() => {
    const value = wholeNumber(brief.maxValue);
    return {
      group: brief.group || null,
      league: brief.league === OWN ? ownLeague : wholeNumber(brief.league),
      ownLevel: brief.league === LEVEL,
      maxAge: wholeNumber(brief.maxAge),
      maxValue: value === null ? null : toPounds(value),
      withinBudget: brief.withinBudget,
      order: brief.order,
      limit,
    };
  }, [brief, ownLeague, limit]);
  const requestKey = JSON.stringify(request);

  const [searching, setSearching] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const seq = useRef(0);
  // What was found last: the same ask of the same game is not made again when the section is shown again.
  const askedFor = useRef<string | null>(null);
  useEffect(() => {
    if (hidden) {
      return;
    }
    const asked = `${version}:${overview.club.uid}:${requestKey}`;
    const mine = ++seq.current;
    const known = askedFor.current === asked;
    setSearching(!known);
    if (known) {
      return;
    }
    const timer = window.setTimeout(
      () => {
        findPerformers(request).then(
          (found) => {
            if (mine === seq.current) {
              askedFor.current = asked;
              setResult(found);
              setError(null);
              setSearching(false);
            }
          },
          (e) => {
            if (mine === seq.current) {
              askedFor.current = null;
              setResult(null);
              setError(describeError(e));
              setSearching(false);
            }
          },
        );
      },
      askedFor.current === null ? 0 : DEBOUNCE_MS,
    );
    return () => window.clearTimeout(timer);
    // `requestKey` stands for `request`.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [requestKey, overview, version, hidden]);

  const leagues = result?.leagues;
  const leagueOptions = useMemo(
    () => [
      { value: LEVEL, label: text.leagues.level },
      ...(ownLeague === null ? [] : [{ value: OWN, label: text.leagues.own }]),
      { value: ALL, label: text.leagues.all },
      ...(leagues ?? []).map((league) => ({ value: String(league.uid), label: leagueName(league) })),
    ],
    [leagues, ownLeague],
  );

  const nationOf = useMemo(() => new Map((leagues ?? []).map(({ uid, nationUid }) => [uid, nationUid])), [leagues]);

  const players = result?.players ?? [];
  const more = result !== null && players.length >= limit && limit < MOST && result.found > limit;
  const byWage = brief.order === "wage";

  return (
    <div className="scout-performers" hidden={hidden}>
      <div className="scout-filterbar">
        <label className="scout-field">
          <span>{scoutingText.opportunities.position}</span>
          <select
            name="group"
            value={brief.group}
            onChange={(e) => onBrief({ group: e.currentTarget.value as StatGroup | "" })}
          >
            <option value="">{scoutingText.opportunities.anyPosition}</option>
            {STAT_GROUPS.map((group) => (
              <option key={group} value={group}>
                {seasonText.groups[group]}
              </option>
            ))}
          </select>
        </label>
        <div className="scout-field scout-field-wide">
          <span>{text.league}</span>
          <Picker
            label={text.league}
            value={brief.league}
            options={leagueOptions}
            onChange={(league) => onBrief({ league })}
            placeholder={text.league}
          />
        </div>
        <label className="scout-field scout-field-short">
          <span>{scoutingText.brief.maxAge}</span>
          <input
            type="number"
            name="max-age"
            min={14}
            max={45}
            value={brief.maxAge}
            onChange={(e) => onBrief({ maxAge: e.currentTarget.value })}
          />
        </label>
        <label className="scout-field">
          <span>
            {text.maxValue} ({currencySymbol})
          </span>
          <input
            type="number"
            name="max-value"
            min={0}
            step={100000}
            value={brief.maxValue}
            onChange={(e) => onBrief({ maxValue: e.currentTarget.value })}
          />
        </label>
        <label className="scout-field scout-field-wide">
          <span>{scoutingText.wonderkids.order}</span>
          <select
            name="order"
            value={brief.order}
            onChange={(e) => onBrief({ order: e.currentTarget.value as PerformerOrder })}
          >
            {PERFORMER_ORDERS.map((order) => (
              <option key={order} value={order}>
                {text.orders[order]}
              </option>
            ))}
          </select>
        </label>
        <label className="scout-check">
          <input
            type="checkbox"
            name="within-budget"
            checked={brief.withinBudget}
            onChange={(e) => onBrief({ withinBudget: e.currentTarget.checked })}
          />
          {scoutingText.planner.withinBudget}
        </label>
      </div>

      {error && <div className="banner scout-banner">{error}</div>}

      <div className="scout-toolbar">
        <span className="scout-summary muted" aria-live="polite">
          {result
            ? scoutingText.wonderkids.summary(result.found, players.length)
            : searching
              ? scoutingText.searching
              : ""}
          {result && searching && ` · ${scoutingText.searching}`}
        </span>
        <span className="scout-how">
          <InfoTip label={text.how.label} note={text.how.note} />
          <span className="muted">{text.how.label}</span>
        </span>
      </div>

      {result &&
        (players.length === 0 ? (
          <p className="empty">{text.empty}</p>
        ) : (
          <table className="grid scout-grid performer-grid">
            <thead>
              <tr>
                <th className="col-name">{scoutingText.columns.player}</th>
                <th className="num">{seasonText.short.rating}</th>
                <th>{text.columns.strengths}</th>
                <th className="performer-col-gap">
                  <span className="scout-th-info">
                    {byWage ? text.columns.againstWage : text.columns.againstValue}
                    <InfoTip label={text.gap.label} note={byWage ? text.gap.wage : text.gap.value} />
                  </span>
                </th>
                <th className="num">{seasonText.places.price}</th>
                <th className="scout-col-actions">
                  <span className="sr-only">{scoutingText.actions.column}</span>
                </th>
              </tr>
            </thead>
            <tbody>
              {players.map((performer) => (
                <Row
                  key={performer.player.uid}
                  performer={performer}
                  leagueNation={nationOf.get(performer.leagueUid) ?? null}
                  own={performer.player.clubUid === result.clubUid}
                  byWage={byWage}
                  onOpen={onOpen}
                  onSimilar={onSimilar}
                  onPlan={onPlan}
                />
              ))}
            </tbody>
          </table>
        ))}
      {more && (
        <button type="button" className="scout-more" onClick={() => setLimit(Math.min(MOST, limit + PAGE))}>
          {scoutingText.moreRows(PAGE)}
        </button>
      )}
      <p className="scout-note muted">{text.note}</p>
    </div>
  );
}

interface RowProps {
  performer: Performer;
  /** The nation his league is in, for its flag. */
  leagueNation: number | null;
  own: boolean;
  byWage: boolean;
  onOpen: (player: PlayerSummary) => void;
  onSimilar: (player: PlayerSummary) => void;
  onPlan: (player: PlayerSummary) => void;
}

const Row = memo(function Row({ performer, leagueNation, own, byWage, onOpen, onSimilar, onPlan }: RowProps) {
  const { player, performance } = performer;
  const cost = byWage ? performer.pay : performer.price;
  return (
    <tr data-uid={player.uid}>
      <td className="col-name">
        <PlayerName
          player={player}
          onOpen={onOpen}
          sub={
            <span className="planner-sub">
              <span>
                {[
                  player.age === null ? null : scoutingText.compare.age(player.age),
                  player.positions[0] === undefined ? null : positionLabel(player.positions[0]),
                ]
                  .filter(Boolean)
                  .join(" · ")}
              </span>
              <ClubLine player={player} owner={null} />
              <span className="performer-league" title={performer.league}>
                <NationFlag uid={leagueNation} />
                {performer.league}
              </span>
            </span>
          }
        />
      </td>
      <td className="num">
        <span className="wonderkid-main">
          {performer.rating === null ? scoutingText.none : statFigure("rating", performer.rating)}
        </span>
        <span className="sub">{text.matches(performer.appearances)}</span>
      </td>
      <td className="performer-strengths">
        {performer.strengths.length === 0 ? (
          <span className="muted">{scoutingText.none}</span>
        ) : (
          performer.strengths.map(({ key, percentile, value }) => (
            <span key={key} title={`${statLabel(key)}: ${statFigure(key, value)}`}>
              {statName(key)} <b>{formatNumber(percentile)}</b>
            </span>
          ))
        )}
      </td>
      <td className="performer-col-gap">
        <Gap performance={performance} cost={cost} byWage={byWage} />
      </td>
      <td className="num scout-money">
        <span className="scout-fee" title={performer.value === null ? undefined : formatMoney(performer.value)}>
          {performer.value === null ? scoutingText.none : shortMoney(performer.value)}
        </span>
        {performer.wage !== null && (
          <span className="sub" title={`${formatWage(performer.wage)}${wagePerPeriodShort}`}>
            {shortWage(performer.wage)}
            {wagePerPeriodShort}
          </span>
        )}
      </td>
      <td className="scout-col-actions">
        <RowActions
          player={player}
          compact
          onSimilar={() => onSimilar(player)}
          onPlan={own ? undefined : () => onPlan(player)}
        />
      </td>
    </tr>
  );
});

/** How he plays against what he costs: his two places on one track, a ring for the cost and a dot for how he plays. */
function Gap({ performance, cost, byWage }: { performance: number; cost: number | null; byWage: boolean }) {
  const told = text.gapIs(performance, cost, byWage);
  const from = Math.min(performance, cost ?? performance);
  const to = Math.max(performance, cost ?? performance);
  return (
    <span className="performer-gap" title={told} aria-label={told} role="img">
      <span className="performer-track" aria-hidden="true">
        <span
          className="performer-span"
          data-dear={(cost !== null && cost > performance) || undefined}
          style={{ left: `${from}%`, width: `${to - from}%` }}
        />
        {cost !== null && <span className="performer-cost" style={{ left: `${cost}%` }} />}
        <span className="performer-play" style={{ left: `${performance}%` }} />
      </span>
      <span className="performer-places" aria-hidden="true">
        <b>{formatNumber(performance)}</b>
        <span className="muted">{cost === null ? "" : formatNumber(cost)}</span>
      </span>
    </span>
  );
}
