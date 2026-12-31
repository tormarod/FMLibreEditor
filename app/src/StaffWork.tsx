// How a member of staff works, in his profile: on the Overview how good a coach he is at each kind of training, in the
// game's half stars, and which jobs suit him best; on the Tactics tab the football he plays, how he runs a team and a
// club, the formations he prefers, his set pieces, and what he tends to do, with the dialog that changes the last. The
// game shows some of it on his page and keeps the rest to itself. A human manager has the seven traits instead: his
// tactic says how he plays.

import { useEffect, useId, useRef, useState } from "react";
import { createPortal } from "react-dom";
import { EditableValue } from "./EditControls";
import { setTendency } from "./editing";
import { formatNumber } from "./format";
import { choiceLabel, jobLabel, profileText, staffStyleText as text, tieText } from "./labels";
import { Fact, GroupTitle, RatingGroup, RatingList, type RatingRow, tierClass } from "./ProfileParts";
import {
  FORMATION_PLACES,
  MANAGER_TRAITS,
  MOST_TENDENCY,
  SET_PIECES,
  STYLE_RATINGS,
  TENDENCIES,
  TENDS_FROM,
  TENDS_NOT_BELOW,
  TRAINING,
} from "./staffStyle";
import type { StaffDetails, StaffStyle, Tendency } from "./types";
import { useModal } from "./useModal";
import { useEditor } from "./useProfileEditing";
import { useWriting } from "./useWriting";

/** The jobs whose holders take training, by their contract codes; a player-coach's is one more. */
const COACHES: ReadonlySet<number> = new Set([2, 16, 20, 22, 26, 34, 64]);

/** How many of the jobs that suit someone best the Overview names. */
const SUITS_SHOWN = 5;

/** How much a new tendency is until something else is picked. */
const NEW_TENDENCY = 18;

/** A star 14 wide, and its left half. */
const STAR = "M7 1 8.8 5 13.1 5.4 9.9 8.3 10.8 12.6 7 10.4 3.2 12.6 4.1 8.3.9 5.4 5.2 5Z";
const HALF_STAR = "M7 1V10.4L3.2 12.6 4.1 8.3.9 5.4 5.2 5Z";

/** How good someone is at a kind of training: `half` of the ten half stars. */
export function Stars({ half }: { half: number }) {
  const label = text.starsOf(formatNumber(half / 2, { maximumFractionDigits: 1 }));
  return (
    <svg className="stars" viewBox="0 0 70 14" role="img" aria-label={label}>
      <title>{label}</title>
      {[0, 1, 2, 3, 4].map((star) => {
        const on = half - star * 2;
        return (
          <g key={star} transform={`translate(${star * 14} 0)`}>
            <path className={on >= 2 ? "on" : undefined} d={STAR} />
            {on === 1 && <path className="on" d={HALF_STAR} />}
          </g>
        );
      })}
    </svg>
  );
}

/** How well someone suits a job, out of 100, in the colour of the attributes' bands. */
export function Suitability({ rating }: { rating: number }) {
  return <span className={`value ${tierClass(Math.max(1, Math.round(rating / 5)))}`}>{formatNumber(rating)}</span>;
}

/** On the Overview: how good a coach he is, where he is one or could be, and the jobs that suit him best. */
export function StaffSkills({ details }: { details: StaffDetails }) {
  const { job, coaching, suits } = details;
  const coaches = details.isHuman || job === null || COACHES.has(job - (job % 2));
  return (
    <div className="profile-split">
      {coaches && (
        <section className="profile-group">
          <GroupTitle note={text.starsNote}>{text.stars}</GroupTitle>
          <dl className="stats">
            {TRAINING.map((kind) => (
              <Fact key={kind} label={text.training[kind]}>
                <Stars half={coaching[kind] ?? 0} />
              </Fact>
            ))}
          </dl>
        </section>
      )}
      {suits.length > 0 && (
        <section className="profile-group">
          <GroupTitle note={text.suitsNote}>{text.suits}</GroupTitle>
          <dl className="stats ratings">
            {suits.slice(0, SUITS_SHOWN).map(([code, rating]) => (
              <Fact key={code} label={jobLabel(code)}>
                <Suitability rating={rating} />
              </Fact>
            ))}
          </dl>
        </section>
      )}
    </div>
  );
}

/** Whether there is something for the Tactics tab to hold: of a human manager the game has his traits alone. */
export const showsWork = ({ isHuman, style, managerTraits, tendencies }: StaffDetails): boolean =>
  isHuman ? managerTraits !== null : style !== null || tendencies !== null;

/** What the Tactics tab holds: how he works, as the layout of this version of the game places it. */
export function StylePanel({ details }: { details: StaffDetails }) {
  const { style, managerTraits, tendencies } = details;
  return (
    <>
      {details.isHuman ? (
        managerTraits && <ManagerTraits traits={managerTraits} />
      ) : (
        <>
          {style && <Formations style={style} />}
          {style && <Style style={style} />}
          {tendencies && <Tendencies uid={details.uid} name={details.name} tendencies={tendencies} />}
        </>
      )}
    </>
  );
}

/** What the game says of a human manager, on hover what each means. */
function ManagerTraits({ traits }: { traits: Record<string, number> }) {
  const rows: RatingRow[] = MANAGER_TRAITS.map((key) => ({
    key,
    field: `manager.${key}`,
    label: text.traitNames[key],
    value: traits[key],
    title: text.traitNotes[key],
    neutral: true,
  }));
  const half = Math.ceil(rows.length / 2);
  return (
    <section className="profile-group">
      <h3>{text.traits}</h3>
      <div className="profile-split">
        <RatingList rows={rows.slice(0, half)} />
        <RatingList rows={rows.slice(half)} />
      </div>
    </section>
  );
}

/** The formations he prefers with the ball and without it, side by side. */
function Formations({ style }: { style: StaffStyle }) {
  const column = (out: boolean) => (
    <section className="profile-group">
      <h3>{out ? text.outOfPossession : text.inPossession}</h3>
      <dl className="stats formation-rows">
        {FORMATION_PLACES.map((place, index) => {
          const field = `formation.${place}${out ? "_out" : ""}`;
          return (
            <Fact key={place} label={text.formationPlaces[place]}>
              <EditableValue field={field} inFact>
                {choiceLabel(field, style.formations[out ? FORMATION_PLACES.length + index : index])}
              </EditableValue>
            </Fact>
          );
        })}
      </dl>
    </section>
  );
  return (
    <div className="profile-split">
      {column(false)}
      {column(true)}
    </div>
  );
}

/** What the ratings that say it least by their names mean. */
const NOTES: Readonly<Record<string, string>> = { depth: text.depthNote, marking: text.markingNote };

/** His ratings and his set pieces: the football he plays, twice as wide, beside how he runs a team and a club. */
function Style({ style }: { style: StaffStyle }) {
  const rows = (group: keyof typeof STYLE_RATINGS): RatingRow[] =>
    STYLE_RATINGS[group].map((key) => ({
      key,
      field: `style.${key}`,
      label: text.ratings[key],
      value: style.ratings[key],
      title: NOTES[key],
      neutral: true,
    }));
  const playing = rows("playing");
  const half = Math.ceil(playing.length / 2);
  const pieces = Math.ceil(SET_PIECES.length / 2);
  const setPieces = (from: number, to?: number) => (
    <dl className="stats">
      {SET_PIECES.slice(from, to).map((key, index) => {
        const field = `set_piece.${key}`;
        return (
          <Fact key={key} label={text.setPieceNames[key]}>
            <EditableValue field={field} inFact>
              {choiceLabel(field, style.setPieces[from + index])}
            </EditableValue>
          </Fact>
        );
      })}
    </dl>
  );
  return (
    <div className="profile-columns">
      <div className="profile-stack jobs-group">
        <section className="profile-group">
          <h3>{text.playing}</h3>
          <div className="profile-split">
            <RatingList rows={playing.slice(0, half)} />
            <RatingList rows={playing.slice(half)} />
          </div>
        </section>
        <section className="profile-group">
          <h3>{text.setPieces}</h3>
          <div className="profile-split">
            {setPieces(0, pieces)}
            {setPieces(pieces)}
          </div>
        </section>
      </div>
      <div className="profile-stack">
        <RatingGroup title={text.running} rows={rows("running")} />
        <RatingGroup title={text.board} rows={rows("board")} />
      </div>
    </div>
  );
}

const tendencyName = (id: number): string => text.tendencyNames[id] ?? String(id);

/** What he tends to do and not to do, the strongest first, with the button that opens the dialog that changes it. */
function Tendencies({ uid, name, tendencies }: { uid: number; name: string; tendencies: Tendency[] }) {
  const { editable, readOnlyNote } = useEditor("abilities");
  const [open, setOpen] = useState(false);
  const button = useRef<HTMLButtonElement>(null);
  const wasOpen = useRef(false);

  // Once the dialog is gone, focus goes back to the button that opened it.
  useEffect(() => {
    if (wasOpen.current && !open) {
      button.current?.focus();
    }
    wasOpen.current = open;
  }, [open]);

  const does = tendencies.filter(({ value }) => value >= TENDS_FROM).sort((a, b) => b.value - a.value);
  const doesNot = tendencies.filter(({ value }) => value < TENDS_NOT_BELOW).sort((a, b) => a.value - b.value);
  const between = tendencies.length - does.length - doesNot.length;
  const column = (label: string, rows: Tendency[]) => (
    <section className="profile-group">
      <h3>{label}</h3>
      {rows.length === 0 ? (
        <p className="note">{profileText.none}</p>
      ) : (
        <dl className="stats">
          {rows.map(({ id, value }) => (
            <Fact key={id} label={tendencyName(id)}>
              {formatNumber(value)}
            </Fact>
          ))}
        </dl>
      )}
    </section>
  );

  return (
    <div className="tendency-rows">
      <div className="profile-split">
        {column(text.tendsTo, does)}
        {column(text.tendsNotTo, doesNot)}
      </div>
      <div className="ties-foot">
        {between > 0 && <span className="muted">{text.between(between)}</span>}
        <button
          ref={button}
          type="button"
          className="heal-toggle"
          aria-haspopup="dialog"
          disabled={!editable}
          data-tip={editable ? text.tendenciesTitle : readOnlyNote}
          onClick={() => setOpen(true)}
        >
          {tieText.change}
        </button>
      </div>
      {open && <TendencyDialog uid={uid} name={name} tendencies={tendencies} onClose={() => setOpen(false)} />}
    </div>
  );
}

/** How much someone tends to do something: 1 to 20, with what the game takes the strongest and the weakest for. */
function TendencySelect({
  label,
  value,
  busy,
  onChange,
}: {
  label: string;
  value: number;
  busy: boolean;
  onChange: (value: number) => void;
}) {
  const word = (level: number) =>
    level >= TENDS_FROM ? ` · ${text.tendsTo}` : level < TENDS_NOT_BELOW ? ` · ${text.tendsNotTo}` : "";
  return (
    <select aria-label={label} value={value} disabled={busy} onChange={(e) => onChange(Number(e.currentTarget.value))}>
      {Array.from({ length: MOST_TENDENCY }, (_, index) => MOST_TENDENCY - index).map((level) => (
        <option key={level} value={level}>
          {`${formatNumber(level)}${word(level)}`}
        </option>
      ))}
    </select>
  );
}

const GROUPS = Object.keys(TENDENCIES) as (keyof typeof TENDENCIES)[];

/**
 * Everything he tends to do or not to do, by what it is about, with the controls that change it; and first the one that
 * adds another. Each change is written at once, and every control waits until the profile has read the game again.
 */
function TendencyDialog({
  uid,
  name,
  tendencies,
  onClose,
}: {
  uid: number;
  name: string;
  tendencies: Tendency[];
  onClose: () => void;
}) {
  const base = useId();
  const id = (part: string) => `${base}-${part}`;
  const dialog = useRef<HTMLDivElement>(null);
  const closeButton = useRef<HTMLButtonElement>(null);
  const { busy, error, write } = useWriting(dialog, closeButton, tendencies);
  const [added, setAdded] = useState("");
  const [level, setLevel] = useState(NEW_TENDENCY);

  useModal(dialog, !busy, onClose);
  useEffect(() => closeButton.current?.focus(), []);

  const held = new Map(tendencies.map((tendency) => [tendency.id, tendency.value]));
  const set = (tendency: number, value: number) => write(() => setTendency(uid, { id: tendency, value }));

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
        className="modal move-dialog ties-dialog"
        role="dialog"
        aria-modal="true"
        aria-labelledby={id("title")}
        aria-describedby={id("person")}
        aria-busy={busy || undefined}
        tabIndex={-1}
      >
        <header className="modal-head">
          <h2 id={id("title")}>{text.tendencies}</h2>
          <p id={id("person")} className="move-player">
            {name}
          </p>
        </header>

        <div className="modal-body">
          <p className="move-note">{text.tendenciesHint}</p>
          <div className="tie-row">
            <select
              className="tie-target"
              aria-label={text.addTendency}
              value={added}
              disabled={busy}
              onChange={(e) => setAdded(e.currentTarget.value)}
            >
              <option value="">{text.addTendency}</option>
              {GROUPS.map((group) => (
                <optgroup key={group} label={text.tendencyGroups[group]}>
                  {TENDENCIES[group]
                    .filter((code) => !held.has(code))
                    .map((code) => (
                      <option key={code} value={code}>
                        {tendencyName(code)}
                      </option>
                    ))}
                </optgroup>
              ))}
            </select>
            <TendencySelect label={text.newTendencyLevel} value={level} busy={busy} onChange={setLevel} />
            <button
              type="button"
              disabled={busy || added === ""}
              onClick={() => {
                void set(Number(added), level);
                setAdded("");
              }}
            >
              {tieText.add}
            </button>
          </div>

          {GROUPS.map((group) => {
            const rows = TENDENCIES[group].filter((code) => held.has(code));
            return (
              rows.length > 0 && (
                <section key={group} className="move-section" aria-labelledby={id(group)}>
                  <h3 id={id(group)}>{text.tendencyGroups[group]}</h3>
                  <ul className="tie-rows">
                    {rows.map((code) => (
                      <li key={code} className="tie-row">
                        <span className="tie-target">{tendencyName(code)}</span>
                        <TendencySelect
                          label={text.tendencyLevel(tendencyName(code))}
                          value={held.get(code) ?? 1}
                          busy={busy}
                          onChange={(value) => void set(code, value)}
                        />
                        <button
                          type="button"
                          disabled={busy}
                          title={tieText.removeTitle(tendencyName(code))}
                          onClick={() => void set(code, 0)}
                        >
                          {tieText.remove}
                        </button>
                      </li>
                    ))}
                  </ul>
                </section>
              )
            );
          })}
        </div>

        <div className="ties-status" role="status">
          {busy ? tieText.working : ""}
        </div>
        {error !== null && (
          <div className="banner move-error" role="alert">
            {error}
          </div>
        )}

        <footer className="modal-foot">
          <button ref={closeButton} type="button" disabled={busy} onClick={onClose}>
            {tieText.close}
          </button>
        </footer>
      </div>
    </div>,
    document.body,
  );
}
