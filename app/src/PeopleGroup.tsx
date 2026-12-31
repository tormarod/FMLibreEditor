// What a profile shows of the person, whether he plays or works at a club: how he feels about you, the clubs and people
// he likes and dislikes, what he speaks and, for a member of staff, the nations whose football he knows, with the dialog
// that changes them; whether he still plays for his country; and how much he would like each job in football, beside
// his coaching licence. Each change of the dialog is written at once, logged like any change and undone from the Changes
// view.

import { useEffect, useId, useRef, useState, type KeyboardEvent, type ReactNode } from "react";
import { createPortal } from "react-dom";
import { ClubSearch } from "./ClubSearch";
import { EditableValue } from "./EditControls";
import {
  type BondEnd,
  listLanguages,
  listNations,
  prepareForCoaching,
  setBond,
  setInternationalRetirement,
  setLanguage,
  setNationKnowledge,
} from "./editing";
import { describeError, formatNumber } from "./format";
import {
  choiceLabel,
  clauseText,
  fieldLabel,
  interestJobLabel,
  peopleText as text,
  profileText,
  staffStyleText,
  tieText,
} from "./labels";
import { ClubLine } from "./MoveDialog";
import { PersonSearch } from "./PersonSearch";
import { ClubLink, NationFlag, WithPicture } from "./Picture";
import { Fact, RatingList, type RatingRow } from "./ProfileParts";
import { MOST_KNOWLEDGE } from "./staffStyle";
import type { Bond, Language, Nation, NationKnowledge, PersonDetails } from "./types";
import { useModal } from "./useModal";
import { useEditor } from "./useProfileEditing";
import { useWriting, type Writing } from "./useWriting";

type PersonEntity = "player" | "staff";

/** The strongest a tie is. */
const MOST_STRENGTH = 100;

/** How strong a new tie is, and how well a new nation is known, until another number is typed. */
const NEW_STRENGTH = 80;
const NEW_KNOWLEDGE = 80;

/** How many of the clubs or people liked, or disliked, the profile names; the dialog lists them all. */
const NAMED = 6;

/** How well a language can be spoken. */
const MOST_LEVEL = 10;

/** How keen on a job someone can be, and the best coaching licence, by the game's code. */
const KEENEST = 20;
const BEST_LICENCE = 1;

/** Why someone likes a human manager, by the game's code: as his manager. */
const AS_MANAGER = 6;

/** The jobs in football the game keeps someone's interest in, in the order the group lists them. */
const JOB_INTERESTS = [
  "manager",
  "assistant",
  "coach",
  "goalkeeping_coach",
  "fitness_coach",
  "set_piece_coach",
  "scout",
  "analyst",
  "physio",
  "sports_scientist",
  "director_of_football",
  "technical_director",
  "youth_development",
  "loan_manager",
  "chairperson",
] as const;

/** How someone feels about a human manager, in the game's words, by the strength of the tie. */
function feelingWord(strength: number): string {
  const { feelings } = text;
  if (strength > 10) {
    return strength > 75 ? feelings.veryClose : strength > 50 ? feelings.close : feelings.acquaintance;
  }
  if (strength < -10) {
    return strength < -75 ? feelings.rival : strength < -50 ? feelings.adversary : feelings.distant;
  }
  return tieText.none;
}

/** How well a language is spoken, in the game's words; the language someone grew up with has no level. */
function levelWord(level: number | null): string {
  const { levels } = text;
  return level === null ? levels.native : level > 7 ? levels.fluent : level > 4 ? levels.good : levels.basic;
}

/** Why someone likes a club or a person. */
const reasonsOf = (kind: Bond["kind"]) => (kind === "club" ? text.clubReasons : text.personReasons);

const bondName = (bond: Bond) => bond.name ?? String(bond.uid);

/** The ties someone has with the clubs and people he likes, then with those he does not, the strongest first. */
const byLiking = (bonds: readonly Bond[]) => [
  ...bonds.filter((bond) => bond.strength > 0),
  ...bonds.filter((bond) => bond.strength < 0),
];

interface PeopleGroupProps {
  entity: PersonEntity;
  uid: number;
  name: string;
  person: PersonDetails;
  /** The nations a member of staff knows, the best known first; left out for a player. */
  knowledge?: NationKnowledge[];
}

/** The name of a nation someone knows, and that it is its women's football. */
function nationName({ uid, name, women }: NationKnowledge): string {
  const nation = name ?? String(uid);
  return women ? staffStyleText.womenOf(nation) : nation;
}

/** The group in the profile, and the button that opens its dialog while the game can be written to. */
export function PeopleGroup({ entity, uid, name, person, knowledge }: PeopleGroupProps) {
  const { editable, readOnlyNote } = useEditor("personal");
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

  const managers = new Set(person.managers.map((manager) => manager.uid));
  // A tie to a human manager is told by how he feels about them.
  const others = person.bonds.filter((bond) => bond.kind === "club" || !managers.has(bond.uid));
  const list = (kind: Bond["kind"], liked: boolean) =>
    others.filter((bond) => bond.kind === kind && bond.strength > 0 === liked);
  const lists: { label: string; bonds: Bond[]; always: boolean }[] = [
    { label: text.favouriteClubs, bonds: list("club", true), always: true },
    { label: text.dislikedClubs, bonds: list("club", false), always: false },
    { label: text.favouritePeople, bonds: list("person", true), always: true },
    { label: text.dislikedPeople, bonds: list("person", false), always: false },
  ];

  return (
    <section className="profile-group">
      <h3>{text.heading}</h3>
      <dl className="stats ties">
        {person.managers.map((manager) => (
          <Fact
            key={manager.uid}
            label={person.managers.length === 1 ? text.withYou : text.withManager(manager.name)}
          >
            {feelingWord(manager.strength)}
            {manager.strength !== 0 && <span className="tie-rule">{` · ${formatNumber(manager.strength)}`}</span>}
          </Fact>
        ))}
        {lists
          .filter(({ bonds, always }) => always || bonds.length > 0)
          .map(({ label, bonds }) => (
            <Fact key={label} label={label}>
              <BondList bonds={bonds} />
            </Fact>
          ))}
        <Fact label={text.languages}>
          {person.languages.length === 0 ? (
            <span className="muted">{tieText.none}</span>
          ) : (
            person.languages.map((language, index) => (
              <span key={language.id}>
                {index > 0 && ", "}
                {language.name}
                <span className="tie-rule">{` (${levelWord(language.level)})`}</span>
              </span>
            ))
          )}
        </Fact>
        {knowledge && (
          <Fact label={staffStyleText.nations}>
            {knowledge.length === 0 ? (
              <span className="muted">{tieText.none}</span>
            ) : (
              <>
                {knowledge.slice(0, NAMED).map((nation, index) => (
                  <span key={`${nation.uid} ${nation.women}`}>
                    {index > 0 && ", "}
                    {nationName(nation)}
                    <span className="tie-rule">{` (${formatNumber(nation.level)})`}</span>
                  </span>
                ))}
                {knowledge.length > NAMED && (
                  <span className="muted">{` ${text.more(knowledge.length - NAMED)}`}</span>
                )}
              </>
            )}
          </Fact>
        )}
      </dl>
      <div className="ties-foot">
        <button
          ref={button}
          type="button"
          className="heal-toggle"
          aria-haspopup="dialog"
          disabled={!editable}
          data-tip={editable ? (knowledge ? text.changeStaffTitle : text.changeTitle) : readOnlyNote}
          onClick={() => setOpen(true)}
        >
          {tieText.change}
        </button>
      </div>
      {open && (
        <PeopleDialog
          entity={entity}
          uid={uid}
          name={name}
          person={person}
          knowledge={knowledge}
          onClose={() => setOpen(false)}
        />
      )}
    </section>
  );
}

/** The clubs or people of one kind of tie, the strongest first, with why and how strong it is. */
function BondList({ bonds }: { bonds: Bond[] }) {
  if (bonds.length === 0) {
    return <span className="muted">{tieText.none}</span>;
  }
  return (
    <ul className="tie-list">
      {bonds.slice(0, NAMED).map((bond) => (
        <li key={bond.id}>
          {bond.kind === "club" ? (
            <ClubLink uid={bond.uid} name={bondName(bond)} />
          ) : (
            <span data-mini={`person:${bond.uid}`}>{bondName(bond)}</span>
          )}
          <span className="tie-rule">
            {[reasonsOf(bond.kind)[bond.reason], formatNumber(Math.abs(bond.strength))]
              .filter(Boolean)
              .map((part) => ` · ${part}`)
              .join("")}
          </span>
        </li>
      ))}
      {bonds.length > NAMED && <li className="muted">{text.more(bonds.length - NAMED)}</li>}
    </ul>
  );
}

/** What is being added in the dialog, once it has been picked in its search. */
type Adding =
  | { kind: "club"; picked: { to: BondEnd; row: ReactNode } | null }
  | { kind: "person"; picked: { to: BondEnd; row: ReactNode } | null }
  | null;

/**
 * How he feels about the human managers of the save, the clubs and people he likes and dislikes, what he speaks and,
 * for a member of staff, the nations he knows, with the controls that change them. A write keeps every control busy
 * until the profile has read the game again.
 */
function PeopleDialog({ entity, uid, name, person, knowledge, onClose }: PeopleGroupProps & { onClose: () => void }) {
  const base = useId();
  const id = (part: string) => `${base}-${part}`;
  const dialog = useRef<HTMLDivElement>(null);
  const closeButton = useRef<HTMLButtonElement>(null);
  const { busy, error, write } = useWriting(dialog, closeButton, person);
  // How well he knows a nation is an ability of his.
  const abilities = useEditor("abilities");
  const [languages, setLanguages] = useState<Language[]>([]);
  const [unread, setUnread] = useState<string | null>(null);
  const [adding, setAdding] = useState<Adding>(null);
  const [newLanguage, setNewLanguage] = useState("");
  const [newLevel, setNewLevel] = useState(MOST_LEVEL);

  useModal(dialog, !busy, onClose);

  useEffect(() => {
    let alive = true;
    closeButton.current?.focus();
    listLanguages().then(
      (all) => alive && setLanguages([...all].sort((a, b) => a.name.localeCompare(b.name))),
      (e) => alive && setUnread(describeError(e)),
    );
    return () => {
      alive = false;
    };
  }, []);

  const managers = new Set(person.managers.map((manager) => manager.uid));
  const bonds = (kind: Bond["kind"]) =>
    byLiking(person.bonds.filter((bond) => bond.kind === kind && !(kind === "person" && managers.has(bond.uid))));
  const spoken = new Set(person.languages.map((language) => language.id));
  // Why he likes a human manager stays what it was; one he did not like before he likes as his manager.
  const reasonFor = (manager: number) =>
    person.bonds.find((bond) => bond.kind === "person" && bond.uid === manager)?.reason || AS_MANAGER;

  const add = (to: BondEnd, strength: number, reason: number) =>
    void write(async () => {
      await setBond(entity, uid, to, strength, reason);
      setAdding(null);
    });

  const section = (kind: Bond["kind"], label: string) => {
    const rows = bonds(kind);
    const picked = adding?.kind === kind ? adding.picked : null;
    const addLabel = kind === "club" ? tieText.addClub : text.addPerson;
    return (
      <section className="move-section" aria-labelledby={id(kind)}>
        <h3 id={id(kind)}>{label}</h3>
        {rows.length === 0 && adding?.kind !== kind && <p className="muted tie-none">{tieText.none}</p>}
        <ul className="tie-rows">
          {rows.map((bond) => (
            <BondRow
              key={bond.id}
              kind={kind}
              name={bondName(bond)}
              row={kind === "club" ? <ClubLine uid={bond.uid} name={bondName(bond)} /> : bondName(bond)}
              strength={bond.strength}
              reason={bond.reason}
              busy={busy}
              onChange={(strength, reason) =>
                void write(() => setBond(entity, uid, { held: bond.id }, strength, reason))
              }
            />
          ))}
        </ul>
        {adding?.kind !== kind ? (
          <button
            type="button"
            className="heal-toggle"
            disabled={busy}
            onClick={() => setAdding({ kind, picked: null })}
          >
            {addLabel}
          </button>
        ) : picked === null ? (
          <div className="tie-pick">
            {kind === "club" ? (
              <ClubSearch
                label={addLabel}
                onPick={(club) =>
                  setAdding({
                    kind,
                    picked: { to: { club: club.uid }, row: <ClubLine uid={club.uid} name={club.name} women={club.women} /> },
                  })
                }
                onCancel={() => setAdding(null)}
              />
            ) : (
              <PersonSearch
                label={addLabel}
                onPick={(found) =>
                  setAdding({
                    kind,
                    picked: { to: found.kind === "player" ? { player: found.uid } : { staff: found.uid }, row: found.name },
                  })
                }
                onCancel={() => setAdding(null)}
              />
            )}
            <div className="tie-pick-foot">
              <button type="button" disabled={busy} onClick={() => setAdding(null)}>
                {tieText.cancel}
              </button>
            </div>
          </div>
        ) : (
          <NewBond kind={kind} row={picked.row} busy={busy} onAdd={(strength, reason) => add(picked.to, strength, reason)} onCancel={() => setAdding(null)} />
        )}
      </section>
    );
  };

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
          <h2 id={id("title")}>{text.heading}</h2>
          <p id={id("person")} className="move-player">
            {name}
          </p>
        </header>

        <div className="modal-body">
          <p className="move-note">{tieText.hint}</p>

          {person.managers.length > 0 && (
            <section className="move-section" aria-labelledby={id("managers")}>
              <h3 id={id("managers")}>{text.withYou}</h3>
              <ul className="tie-rows">
                {person.managers.map((manager) => (
                  <li key={manager.uid} className="tie-row bond-row">
                    <Strength
                      label={text.strengthOf(manager.name)}
                      value={manager.strength}
                      min={-MOST_STRENGTH}
                      busy={busy}
                      name={(typed) => `${manager.name} · ${feelingWord(typed)}`}
                      onSave={(strength) =>
                        void write(() =>
                          setBond(entity, uid, { staff: manager.uid }, strength, strength > 0 ? reasonFor(manager.uid) : 0),
                        )
                      }
                    />
                  </li>
                ))}
              </ul>
            </section>
          )}

          {section("club", text.clubs)}
          {section("person", text.people)}

          <section className="move-section" aria-labelledby={id("languages")}>
            <h3 id={id("languages")}>{text.languages}</h3>
            <ul className="tie-rows">
              {person.languages.map((language) => (
                <li key={language.id} className="tie-row">
                  <span className="tie-target">{language.name}</span>
                  {language.level === null ? (
                    <span className="muted">{levelWord(null)}</span>
                  ) : (
                    <>
                      <LevelSelect
                        label={text.levelOf(language.name)}
                        level={language.level}
                        busy={busy}
                        onChange={(level) => void write(() => setLanguage(entity, uid, language.id, level))}
                      />
                      <button
                        type="button"
                        disabled={busy}
                        title={tieText.removeTitle(language.name)}
                        onClick={() => void write(() => setLanguage(entity, uid, language.id, null))}
                      >
                        {tieText.remove}
                      </button>
                    </>
                  )}
                </li>
              ))}
            </ul>
            <div className="tie-row">
              <select
                aria-label={text.addLanguage}
                value={newLanguage}
                disabled={busy}
                onChange={(e) => setNewLanguage(e.currentTarget.value)}
              >
                <option value="">{text.addLanguage}</option>
                {languages
                  .filter((language) => !spoken.has(language.id))
                  .map((language) => (
                    <option key={language.id} value={language.id}>
                      {language.name}
                    </option>
                  ))}
              </select>
              <LevelSelect label={text.newLevel} level={newLevel} busy={busy} onChange={setNewLevel} />
              <button
                type="button"
                disabled={busy || newLanguage === ""}
                onClick={() =>
                  void write(async () => {
                    await setLanguage(entity, uid, Number(newLanguage), newLevel);
                    setNewLanguage("");
                  })
                }
              >
                {tieText.add}
              </button>
            </div>
          </section>

          {knowledge && abilities.editable && (
            <KnowledgeSection uid={uid} knowledge={knowledge} busy={busy} write={write} />
          )}
        </div>

        <div className="ties-status" role="status">
          {busy ? tieText.working : ""}
        </div>
        {(error ?? unread) !== null && (
          <div className="banner move-error" role="alert">
            {error ?? unread}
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

/** The nations whose football a member of staff knows, how well, and the row that adds one: the last of the dialog. */
function KnowledgeSection({
  uid,
  knowledge,
  busy,
  write,
}: {
  uid: number;
  knowledge: NationKnowledge[];
  busy: boolean;
  write: Writing["write"];
}) {
  const heading = useId();
  const [nations, setNations] = useState<Nation[]>([]);
  const [added, setAdded] = useState("");
  const [typed, setTyped] = useState(String(NEW_KNOWLEDGE));

  useEffect(() => {
    let alive = true;
    listNations().then(
      (all) => alive && setNations(all.filter((nation) => nation.uid !== null)),
      // The nations he knows can be changed without the list.
      () => {},
    );
    return () => {
      alive = false;
    };
  }, []);

  // A nation is known by its men's football or its women's, whichever he knows of the others: once is enough.
  const known = new Set(knowledge.map((nation) => nation.uid));
  const level = numberIn(typed, 1, MOST_KNOWLEDGE);
  const add = () => {
    if (level !== null && added !== "" && !busy) {
      void write(async () => {
        await setNationKnowledge(uid, Number(added), null, level);
        setAdded("");
      });
    }
  };
  return (
    <section className="move-section" aria-labelledby={heading}>
      <h3 id={heading}>{staffStyleText.nations}</h3>
      <ul className="tie-rows">
        {knowledge.map((nation) => {
          const name = nationName(nation);
          return (
            <li key={`${nation.uid} ${nation.women}`} className="tie-row bond-row">
              <Strength
                label={staffStyleText.knowledgeOf(name)}
                value={nation.level}
                min={1}
                busy={busy}
                name={() => (
                  <WithPicture inline picture={<NationFlag uid={nation.uid} />}>
                    {name}
                  </WithPicture>
                )}
                onSave={(value) => void write(() => setNationKnowledge(uid, nation.uid, nation.women, value))}
              />
              <button
                type="button"
                disabled={busy}
                title={tieText.removeTitle(name)}
                onClick={() => void write(() => setNationKnowledge(uid, nation.uid, nation.women, null))}
              >
                {tieText.remove}
              </button>
            </li>
          );
        })}
      </ul>
      <div className="tie-row bond-row">
        <select
          aria-label={staffStyleText.addNation}
          value={added}
          disabled={busy}
          onChange={(e) => setAdded(e.currentTarget.value)}
        >
          <option value="">{staffStyleText.addNation}</option>
          {nations
            .filter((nation) => nation.uid !== null && !known.has(nation.uid))
            .map((nation) => (
              <option key={nation.address} value={nation.uid ?? ""}>
                {nation.name}
              </option>
            ))}
        </select>
        <StrengthBox
          label={staffStyleText.newKnowledge}
          typed={typed}
          min={1}
          busy={busy}
          onType={setTyped}
          onEnter={add}
        />
        <button type="button" disabled={busy || added === "" || level === null} onClick={add}>
          {tieText.add}
        </button>
      </div>
    </section>
  );
}

/** Whether someone likes a club or a person, and why: one of the game's reasons, or that he dislikes them. */
function FeelingSelect({
  kind,
  label,
  reason,
  busy,
  onChange,
}: {
  kind: Bond["kind"];
  label: string;
  /** The game's code; 0 for one he dislikes. */
  reason: number;
  busy: boolean;
  onChange: (reason: number) => void;
}) {
  const reasons = reasonsOf(kind);
  return (
    <select aria-label={label} value={reason} disabled={busy} onChange={(e) => onChange(Number(e.currentTarget.value))}>
      <optgroup label={text.likes}>
        {Object.entries(reasons).map(([code, reasonText]) => (
          <option key={code} value={code}>
            {reasonText}
          </option>
        ))}
      </optgroup>
      <option value={0}>{text.dislikes}</option>
    </select>
  );
}

/**
 * How strong a tie is, in a box, with Save beside it once another strength is typed; Enter saves too. `name` stands
 * before it and may say what the strength typed comes to.
 */
function Strength({
  label,
  value,
  min,
  busy,
  name,
  onSave,
}: {
  label: string;
  value: number;
  min: number;
  busy: boolean;
  name?: (typed: number) => ReactNode;
  onSave: (strength: number) => void;
}) {
  const [typed, setTyped] = useState(String(value));
  useEffect(() => setTyped(String(value)), [value]);
  const strength = strengthIn(typed, min);
  const changed = strength !== null && strength !== value;
  const save = () => {
    if (changed && !busy) {
      onSave(strength);
    }
  };
  return (
    <>
      {name && <span className="tie-target">{name(strength ?? value)}</span>}
      <StrengthBox label={label} typed={typed} min={min} busy={busy} onType={setTyped} onEnter={save} />
      {changed && (
        <button type="button" disabled={busy} onClick={save}>
          {clauseText.save}
        </button>
      )}
    </>
  );
}

/** What was typed, when it is a whole number from `min` to `most`; null otherwise. */
function numberIn(typed: string, min: number, most: number): number | null {
  const value = Number(typed.trim());
  return typed.trim() !== "" && Number.isInteger(value) && value >= min && value <= most ? value : null;
}

/** The strength typed, when it is a whole number from `min` to the most there is; null otherwise. */
const strengthIn = (typed: string, min: number): number | null => numberIn(typed, min, MOST_STRENGTH);

function StrengthBox({
  label,
  typed,
  min,
  busy,
  onType,
  onEnter,
}: {
  label: string;
  typed: string;
  min: number;
  busy: boolean;
  onType: (typed: string) => void;
  onEnter: () => void;
}) {
  return (
    <input
      type="text"
      inputMode="numeric"
      className="bond-strength"
      aria-label={label}
      aria-invalid={strengthIn(typed, min) === null || undefined}
      data-tip={text.strengthTip(min, MOST_STRENGTH)}
      value={typed}
      disabled={busy}
      onChange={(e) => onType(e.currentTarget.value)}
      onKeyDown={(e: KeyboardEvent) => {
        if (e.key === "Enter") {
          e.preventDefault();
          onEnter();
        }
      }}
    />
  );
}

/** One club or person he likes or dislikes: why, how strong, and Remove. */
function BondRow({
  kind,
  name,
  row,
  strength,
  reason,
  busy,
  onChange,
}: {
  kind: Bond["kind"];
  name: string;
  row: ReactNode;
  strength: number;
  reason: number;
  busy: boolean;
  onChange: (strength: number, reason: number) => void;
}) {
  const strong = Math.abs(strength);
  const signed = (size: number, why: number) => (why === 0 ? -size : size);
  return (
    <li className="tie-row bond-row">
      <span className="tie-target">{row}</span>
      <FeelingSelect
        kind={kind}
        label={text.feelingOf(name)}
        reason={reason}
        busy={busy}
        onChange={(why) => onChange(signed(strong, why), why)}
      />
      <span className="tie-actions">
        <Strength
          label={text.strengthOf(name)}
          value={strong}
          min={1}
          busy={busy}
          onSave={(size) => onChange(signed(size, reason), reason)}
        />
        <button type="button" disabled={busy} title={tieText.removeTitle(name)} onClick={() => onChange(0, 0)}>
          {tieText.remove}
        </button>
      </span>
    </li>
  );
}

/** The club or person just picked: how he is to feel about them, and Add. */
function NewBond({
  kind,
  row,
  busy,
  onAdd,
  onCancel,
}: {
  kind: Bond["kind"];
  row: ReactNode;
  busy: boolean;
  onAdd: (strength: number, reason: number) => void;
  onCancel: () => void;
}) {
  const [reason, setReason] = useState(kind === "club" ? 1 : 10);
  const [typed, setTyped] = useState(String(NEW_STRENGTH));
  const strength = strengthIn(typed, 1);
  const add = () => {
    if (strength !== null && !busy) {
      onAdd(reason === 0 ? -strength : strength, reason);
    }
  };
  return (
    <div className="tie-pick">
      <div className="tie-row bond-row">
        <span className="tie-target">{row}</span>
        <FeelingSelect kind={kind} label={text.newFeeling} reason={reason} busy={busy} onChange={setReason} />
        <StrengthBox label={text.newStrength} typed={typed} min={1} busy={busy} onType={setTyped} onEnter={add} />
      </div>
      <div className="tie-pick-foot">
        <button type="button" className="primary" disabled={busy || strength === null} onClick={add}>
          {tieText.add}
        </button>
        <button type="button" disabled={busy} onClick={onCancel}>
          {tieText.cancel}
        </button>
      </div>
    </div>
  );
}

/** How well a language is spoken: 1 to 10, with the game's word for each. */
function LevelSelect({
  label,
  level,
  busy,
  onChange,
}: {
  label: string;
  level: number;
  busy: boolean;
  onChange: (level: number) => void;
}) {
  return (
    <select aria-label={label} value={level} disabled={busy} onChange={(e) => onChange(Number(e.currentTarget.value))}>
      {Array.from({ length: MOST_LEVEL }, (_, index) => MOST_LEVEL - index).map((value) => (
        <option key={value} value={value}>
          {`${formatNumber(value)} · ${levelWord(value)}`}
        </option>
      ))}
    </select>
  );
}

/**
 * Whether the player plays for his country still, with the button that has him retire from international football, or
 * come back. Like healing, it asks no question; Changes undoes it.
 */
export function InternationalPlan({ uid, retired }: { uid: number; retired: boolean }) {
  const { editable, readOnlyNote, onEdited } = useEditor("personal");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  // The button stays busy until the profile has read the game again.
  useEffect(() => {
    setBusy(false);
  }, [retired]);

  const turn = async () => {
    if (busy) {
      return;
    }
    setBusy(true);
    setError(null);
    try {
      await setInternationalRetirement(uid, !retired);
      onEdited();
    } catch (e) {
      setError(describeError(e));
      setBusy(false);
    }
  };

  return (
    <div className="clauses">
      <div className="injuries-head">
        <h4>{text.international}</h4>
        <button
          type="button"
          className="heal-toggle"
          disabled={!editable}
          aria-disabled={busy || undefined}
          aria-busy={busy || undefined}
          data-tip={editable ? (retired ? text.comeBackTitle : text.retireTitle) : readOnlyNote}
          onClick={() => void turn()}
        >
          {retired ? text.comeBack : text.retire}
        </button>
      </div>
      <p className="note">{retired ? text.retired : text.available}</p>
      {error && <p className="banner">{error}</p>}
    </div>
  );
}

/**
 * How much he would like each job in football, as ratings, beside his coaching licence: what the game goes by when he
 * plays no more. It gives a player these plans late in his career; before, there is nothing to change. Over them, the
 * two jobs a member of staff would like best; under them, the button that readies a player for coaching.
 */
export function JobsGroup({
  entity,
  uid,
  person,
  goalkeeper = false,
  preferred,
}: {
  entity: PersonEntity;
  uid: number;
  person: PersonDetails;
  /** Of a player: whether he keeps goal, and so would coach goalkeepers. */
  goalkeeper?: boolean;
  /** The codes of the jobs a member of staff would like best and next best, 0 for none; left out for a player. */
  preferred?: number[];
}) {
  const { jobInterests: interests, coachingLicence: licence } = person;
  const rows = (keys: readonly string[]): RatingRow[] =>
    keys.map((key) => ({
      key,
      field: `job_interest.${key}`,
      label: interestJobLabel(key),
      value: interests?.[key],
    }));
  const half = Math.ceil(JOB_INTERESTS.length / 2);
  const licenceField = fieldLabel(entity, "coaching_licence");
  return (
    <section className="profile-group jobs-group">
      <h3 className="with-aside">
        {text.jobs}
        {/* A licence says what it is; only "None" needs the word before it. */}
        <span className="title-value" data-tip={licence ? licenceField : undefined}>
          {licence === 0 && <span className="muted">{licenceField} </span>}
          <EditableValue field="coaching_licence">{choiceLabel("coaching_licence", licence)}</EditableValue>
        </span>
      </h3>
      {preferred && (
        <div className="profile-split preferred-jobs">
          {["preferred_job.first", "preferred_job.second"].map((field, index) => (
            <dl key={field} className="stats">
              <Fact label={fieldLabel(entity, field)}>
                <EditableValue field={field} inFact>
                  {choiceLabel(field, preferred[index])}
                </EditableValue>
              </Fact>
            </dl>
          ))}
        </div>
      )}
      {interests === null ? (
        <p className="note">{text.noJobs}</p>
      ) : (
        <div className="profile-split">
          <RatingList rows={rows(JOB_INTERESTS.slice(0, half))} />
          <RatingList rows={rows(JOB_INTERESTS.slice(half))} />
        </div>
      )}
      {entity === "player" && interests !== null && (
        <CoachingPlan
          uid={uid}
          person={person}
          ready={
            licence === BEST_LICENCE &&
            ["manager", "assistant", "coach", ...(goalkeeper ? ["goalkeeping_coach"] : [])].every(
              (job) => interests[job] === KEENEST,
            )
          }
        />
      )}
    </section>
  );
}

/**
 * The button that readies a player for a job in coaching: as keen on it as can be, with the best licence. Like healing,
 * it asks no question; Changes undoes it. `ready` when there is nothing left of it to do.
 */
function CoachingPlan({ uid, person, ready }: { uid: number; person: PersonDetails; ready: boolean }) {
  const { editable, readOnlyNote, onEdited } = useEditor("abilities");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  // The button stays busy until the profile has read the game again.
  useEffect(() => {
    setBusy(false);
  }, [person]);

  const prepare = async () => {
    if (busy) {
      return;
    }
    setBusy(true);
    setError(null);
    try {
      const { applied, failed } = await prepareForCoaching(uid);
      if (failed.length > 0) {
        setError(describeError(failed[0].error));
      }
      if (applied > 0) {
        onEdited();
      } else {
        setBusy(false);
      }
    } catch (e) {
      setError(describeError(e));
      setBusy(false);
    }
  };

  return (
    <>
      <div className="ties-foot">
        <button
          type="button"
          className="heal-toggle"
          disabled={!editable || ready}
          aria-disabled={busy || undefined}
          aria-busy={busy || undefined}
          data-tip={!editable ? readOnlyNote : ready ? text.prepared : text.prepareTitle}
          onClick={() => void prepare()}
        >
          {text.prepare}
        </button>
      </div>
      {error && <p className="banner">{error}</p>}
    </>
  );
}

/** What a change to how someone feels about a club or a person came to, on one side: "Friend · 80", "Dislikes · 40". */
export function bondText(kind: Bond["kind"], strength: number, reason: number | undefined): string {
  if (strength === 0) {
    return profileText.none;
  }
  const why = strength < 0 ? text.dislikes : reason === undefined ? text.likes : reasonsOf(kind)[reason];
  return [why ?? text.likes, formatNumber(Math.abs(strength))].join(" · ");
}

/** How well a language is spoken, as a change of it says: 0 for not at all. */
export const languageText = (level: number): string =>
  level === 0 ? profileText.none : `${levelWord(level)} · ${formatNumber(level)}`;
