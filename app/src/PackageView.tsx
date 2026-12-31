// One package on show, with everything it would change in the save the game has loaded: a scenario with its choices to
// make, a template for many, one of the user's packages, or one made of the career's own changes. What it comes to is
// worked out anew after each choice; Apply writes exactly what is shown, and Undo takes it back as one.

import { useContext, useEffect, useLayoutEffect, useMemo, useRef, useState, type ReactNode } from "react";
import { useStarts } from "./ChangesForm";
import { toPounds, toShown } from "./currency";
import { valueText } from "./editDraft";
import {
  applyPackage,
  changeLog,
  keepPackage,
  limitedCompetitions,
  orderScenario,
  planPackage,
  shownValue,
  undoBatch,
} from "./editing";
import { fieldTable } from "./fieldTables";
import { currencySymbol, describeError, formatMoney } from "./format";
import { strings } from "./i18n";
import {
  fieldLabel,
  massEditText,
  packageText as text,
  profileText,
  recipeText,
  templateText,
  valueChange,
} from "./labels";
import { PreviewTable, Problems, SkippedList } from "./MassEditDialog";
import { undoFailureLines } from "./massDraft";
import { firstOf, isEachPart, isRulePart, partEntity, partLine, partTitle } from "./packageWords";
import { ruleTitle } from "./squadRules";
import { Picker } from "./Suggest";
import { recipeName, STEP_FIELDS } from "./templateWords";
import type {
  EditEntity,
  EditField,
  Entity,
  LimitedCompetition,
  LoggedChange,
  MadePackage,
  MassReport,
  Package,
  PackageEachPart,
  PackagePart,
  PackagePartPreview,
  PackagePlaces,
  PackagePreview,
  ScenarioAsks,
  ScenarioOrder,
  Template,
} from "./types";
import { EditorContext } from "./useProfileEditing";
import { inNation, pickedThing, placeOf, whomOf, WhomPicker, type Place, type PlaceKind } from "./WhomPicker";

/** What is on show. */
export type Opened =
  | { kind: "scenario"; asks: ScenarioAsks }
  /** One of the user's templates, or a recipe, for many. */
  | { kind: "template" }
  /** One of the user's packages, or one that was read from a text and is not kept yet. */
  | { kind: "package"; package: Package; kept: boolean }
  /** One made of the career's own changes: it is only kept, as the save has them already. */
  | { kind: "changes"; made: MadePackage };

/** How long a choice waits for the next before its changes are worked out. */
const WAIT_MS = 250;

/** The most a package's name and its maker's words hold. */
const NAME_LENGTH = 50;
const ABOUT_LENGTH = 300;

/** The most values of people named one by one that a part lists. */
const VALUES_LISTED = 200;

/** The kinds of places each scenario, and a template, can be for. */
const PLACES: Record<Exclude<ScenarioAsks["place"], "competition" | null> | "template", readonly PlaceKind[]> = {
  nation: ["nation"],
  nationOrLeague: ["nation", "league"],
  anyClubs: ["league", "nation", "topDivisions"],
  template: ["myClubs", "league", "nation", "topDivisions", "everyone"],
};

const ENTITIES: readonly EditEntity[] = ["player", "staff", "club", "nationalTeam", "competition"];

type Fields = ReadonlyMap<string, EditField>;
export type FieldTables = ReadonlyMap<EditEntity, Fields>;
const NO_FIELDS: Fields = new Map();

/** The field tables of everything a package gives values to; null until they are read. */
export function useFieldTables(onError: (error: unknown) => void): FieldTables | null {
  const [tables, setTables] = useState<FieldTables | null>(null);
  useEffect(() => {
    let current = true;
    const entities = ENTITIES.filter((entity) => entity !== "competition");
    Promise.all(entities.map(fieldTable)).then(
      (read) => {
        const byKey = read.map((table) => new Map(table.map((field) => [field.key, field] as const)));
        if (current) {
          setTables(new Map(entities.map((entity, at) => [entity, byKey[at]] as const)));
        }
      },
      (e) => current && onError(e),
    );
    return () => {
      current = false;
    };
    // Read once: what an error does may be another function each time.
  }, []);
  return tables;
}

/** The package the choices stand for. */
interface Wanted {
  /** What it is made of: the same again is not worked out anew. */
  key: string;
  make: () => Promise<Package>;
}

/** A package as it was last worked out. */
interface Shown {
  key: string;
  /** With every part, those left out too. */
  whole: Package;
  /** Null where every part is left out. */
  preview: PackagePreview | null;
}

interface PackageViewProps {
  opened: Opened;
  title: string;
  places: PackagePlaces | null;
  tables: FieldTables | null;
  /** The user's packages, for one the parts on show can be added to. */
  kept: readonly Package[];
  busy: boolean;
  /** Runs one call at a time; what it throws is shown. */
  run: (task: () => Promise<void>) => Promise<void>;
  onKept: (list: Package[]) => void;
  onBack: () => void;
}

export function PackageView({ opened, title, places, tables, kept, busy, run, onKept, onBack }: PackageViewProps) {
  const { onEdited } = useContext(EditorContext);
  const [place, setPlace] = useState<Place | null>(null);
  const [competition, setCompetition] = useState<number | null>(null);
  const [competitions, setCompetitions] = useState<LimitedCompetition[] | null>(null);
  const asked = opened.kind === "scenario" ? opened.asks.amount : null;
  const [amount, setAmount] = useState(() =>
    asked === null ? "" : String(asked.kind === "money" ? toShown(asked.usual) : asked.usual),
  );
  const [template, setTemplate] = useState<{ key: string; template: Template } | null>(null);
  // The parts left out, by their place in the package.
  const [out, setOut] = useState<ReadonlySet<number>>(new Set());
  const [shown, setShown] = useState<Shown | null>(null);
  const [failed, setFailed] = useState<{ key: string; error: string } | null>(null);
  const [saving, setSaving] = useState(opened.kind === "changes");
  const [saved, setSaved] = useState<string | null>(null);
  const [report, setReport] = useState<MassReport | null>(null);
  const [undone, setUndone] = useState<{ undone: number; problems: string[] } | null>(null);
  const applied = report !== null;

  // The choices -------------------------------------------------------------------------------------------------------

  const asks = opened.kind === "scenario" ? opened.asks.place : null;
  const kinds = opened.kind === "template" ? PLACES.template : asks && asks !== "competition" ? PLACES[asks] : null;
  useEffect(() => {
    if (kinds !== null && places !== null) {
      setPlace((old) => old ?? placeOf(kinds[0], places));
    }
  }, [kinds, places]);

  useEffect(() => {
    if (asks !== "competition") {
      return;
    }
    let current = true;
    limitedCompetitions().then(
      (list) => {
        if (current) {
          setCompetitions(list);
        }
      },
      (e) => {
        if (current) {
          setCompetitions([]);
          setFailed({ key: "", error: describeError(e) });
        }
      },
    );
    return () => {
      current = false;
    };
  }, [asks]);
  // The user's own league, where it is one of them.
  useEffect(() => {
    const own = places?.league;
    if (competitions?.some(({ uid }) => uid === own)) {
      setCompetition((old) => old ?? own ?? null);
    }
  }, [competitions, places]);

  const range = asked && {
    least: asked.kind === "money" ? toShown(asked.least) : asked.least,
    most: asked.kind === "money" ? toShown(asked.most) : asked.most,
  };
  const typed = amount.trim() === "" ? NaN : Number(amount);
  const amountFits = range === null || (Number.isInteger(typed) && typed >= range.least && typed <= range.most);
  const pounds = asked?.kind === "money" ? Math.min(Math.max(toPounds(typed), asked.least), asked.most) : null;
  const pickedPlace = place !== null && places !== null ? pickedThing(place, places) : null;

  /** What the choices stand for, once they are all made. */
  const wanted = ((): Wanted | null => {
    if (opened.kind === "package" || opened.kind === "changes") {
      const whole = opened.kind === "package" ? opened.package : opened.made.package;
      return { key: "", make: () => Promise.resolve(whole) };
    }
    if (opened.kind === "template") {
      const among = place !== null && places !== null ? whomOf(place, places) : null;
      if (template === null || among === null) {
        return null;
      }
      const { name: _, ...rest } = template.template;
      const whole: Package = { name: title, parts: [{ among, ...rest }] };
      return { key: JSON.stringify(whole), make: () => Promise.resolve(whole) };
    }
    const order: ScenarioOrder = { scenario: opened.asks.scenario };
    if (asks === "competition") {
      const picked = competitions?.find(({ uid }) => uid === competition);
      if (picked === undefined) {
        return null;
      }
      order.place = { competition: { uid: picked.uid, name: picked.name } };
    } else if (asks !== null) {
      if (place?.kind === "topDivisions") {
        order.place = "topDivisions";
      } else if (place === null || pickedPlace === null) {
        return null;
      } else {
        order.place = place.kind === "nation" ? { nation: pickedPlace } : { league: pickedPlace };
      }
    }
    if (asked !== null) {
      if (!amountFits) {
        return null;
      }
      order.amount = pounds ?? typed;
    }
    return { key: JSON.stringify(order), make: () => orderScenario(order) };
  })();

  // What they come to -------------------------------------------------------------------------------------------------

  const key = wanted === null ? null : `${wanted.key}|${[...out].join()}`;
  const latest = useRef({ wanted, out, title });
  useLayoutEffect(() => {
    latest.current = { wanted, out, title };
  });
  useEffect(() => {
    if (key === null) {
      return;
    }
    let current = true;
    const work = async () => {
      const { wanted: now, out: without, title: name } = latest.current;
      if (now === null) {
        return;
      }
      try {
        const whole = await now.make();
        const parts = whole.parts.filter((_, at) => !without.has(at));
        // Applied, it is logged under this name.
        const preview = current && parts.length > 0 ? await planPackage({ ...whole, name, parts }) : null;
        if (current) {
          setShown({ key, whole, preview });
          setFailed(null);
        }
      } catch (e) {
        if (current) {
          setFailed({ key, error: describeError(e) });
        }
      }
    };
    const timer = window.setTimeout(() => void work(), WAIT_MS);
    return () => {
      current = false;
      window.clearTimeout(timer);
    };
  }, [key]);

  const failure = failed !== null && (failed.key === "" || failed.key === key) ? failed.error : null;
  const fresh = shown !== null && shown.key === key;
  const preview = shown?.preview ?? null;
  const parts = shown?.whole.parts ?? [];
  const included = parts.filter((_, at) => !out.has(at));
  // A choice taken back leaves nothing to show; one that changed shows the old until the new is worked out.
  const visible = key !== null && failure === null && shown !== null;

  const summary =
    failure !== null || key === null
      ? ""
      : !fresh && !applied
        ? text.working
        : preview === null
          ? ""
          : preview.changes === 0
            ? text.nothing
            : text.summary(preview.changes, affectedText(preview));

  // The calls ---------------------------------------------------------------------------------------------------------

  const apply = () =>
    run(async () => {
      if (preview === null || !fresh) {
        return;
      }
      const done = await applyPackage(preview.id);
      if (done.applied > 0) {
        onEdited();
      }
      setReport(done);
    });

  const undo = () =>
    run(async () => {
      if (report === null) {
        return;
      }
      const done = await undoBatch(report.batch);
      if (done.undone > 0) {
        onEdited();
      }
      // The failures only have the numbers of the changes: the log names them.
      const log = done.failed.length > 0 ? await changeLog().catch((): LoggedChange[] => []) : [];
      setUndone({ undone: done.undone, problems: undoFailureLines(done.failed, log) });
    });

  const keep = (name: string, about: string, into: Package | null) =>
    run(async () => {
      const held = new Set(into?.parts.map((part) => JSON.stringify(part)));
      const next: Package =
        into === null
          ? { name, ...(about && { about }), parts: included }
          : { ...into, parts: [...into.parts, ...included.filter((part) => !held.has(JSON.stringify(part)))] };
      onKept(await keepPackage(next, into?.name));
      setSaved(next.name);
      setSaving(false);
    });

  /** The kind of thing the field `field` of a change that was not written is of. */
  const entityOf = (field: string): EditEntity => {
    if (field.startsWith("rule.")) {
      return "competition";
    }
    if (field === STEP_FIELDS.heal || field === STEP_FIELDS.keepPlaying) {
      return "player";
    }
    return included.map(partEntity).find((entity) => tables?.get(entity)?.has(field)) ?? "player";
  };

  const canUndo = report !== null && report.applied > 0 && (undone === null || undone.problems.length > 0);
  const canSave = opened.kind !== "package" || !opened.kept;
  // Not more than a box holds: a scenario by its name and where it is for.
  const suggested = [
    opened.kind === "template" && template !== null ? templateTitle(template) : title,
    pickedPlace?.name ?? competitions?.find(({ uid }) => uid === competition)?.name,
  ];

  return (
    <>
      <div className="modal-body package-body">
        {opened.kind === "changes" && <LeftOutNotes made={opened.made} />}
        {(opened.kind === "scenario" || opened.kind === "template") && (
          <fieldset className="package-choices shape-fields" disabled={busy || applied}>
            {opened.kind === "template" && <TemplateChoice value={template?.key ?? ""} onPick={setTemplate} />}
            {kinds !== null && place !== null && places !== null && (
              <WhomPicker kinds={kinds} places={places} value={place} onChange={setPlace} />
            )}
            {competitions !== null && competitions.length > 0 && (
              <span className="package-choice">
                <span>{text.competition}</span>
                <Picker
                  label={text.competition}
                  placeholder={text.pick}
                  value={competition === null ? "" : String(competition)}
                  options={competitions.map(({ uid, name, nation }) => inNation(uid, name, nation))}
                  onChange={(uid) => setCompetition(Number(uid))}
                />
              </span>
            )}
            {asked !== null && range !== null && opened.kind === "scenario" && (
              <label className="package-choice">
                <span>{(text.amounts as Partial<Record<string, string>>)[opened.asks.scenario]}</span>
                {asked.kind === "money" && <span aria-hidden="true">{currencySymbol}</span>}
                <input
                  name="amount"
                  type="number"
                  className={asked.kind === "money" ? "package-money" : undefined}
                  min={range.least}
                  max={range.most}
                  step={1}
                  value={amount}
                  aria-invalid={!amountFits || undefined}
                  onChange={(e) => setAmount(e.currentTarget.value)}
                  // A wheel turned over the focused input would change it: let go of it, so the dialog scrolls.
                  onWheel={(e) => e.currentTarget.blur()}
                />
                {pounds !== null && amountFits && <span className="muted">{formatMoney(pounds)}</span>}
              </label>
            )}
          </fieldset>
        )}
        {asks === "competition" && competitions?.length === 0 && failure === null && (
          <p className="muted package-note">{text.noCompetitions}</p>
        )}
        {range !== null && !amountFits && (
          <p className="note error package-note" role="alert">
            {describeError({
              code: "package.amount",
              params: { min: String(range.least), max: String(range.most) },
              message: "",
            })}
          </p>
        )}
        {failure !== null && (
          <div className="banner" role="alert">
            {failure}
          </div>
        )}

        {/* A live region that is always there, so that it is read out when the changes are worked out. */}
        <p className="mass-summary" role="status">
          {summary}
        </p>
        {visible && tables !== null && (
          <ul className={fresh ? "package-parts" : "package-parts stale"} aria-busy={!fresh || undefined}>
            {parts.map((part, at) => {
              const place = included.indexOf(part);
              return (
                <PartRow
                  key={at}
                  part={part}
                  preview={out.has(at) ? null : (preview?.parts[place] ?? null)}
                  fields={tables.get(partEntity(part)) ?? NO_FIELDS}
                  roomy={parts.length <= 2}
                  include={
                    parts.length > 1 && !applied
                      ? (on) => setOut((old) => new Set(on ? [...old].filter((other) => other !== at) : [...old, at]))
                      : null
                  }
                  included={!out.has(at)}
                  busy={busy}
                />
              );
            })}
          </ul>
        )}
      </div>

      {saving && (
        <SaveForm
          suggested={opened.kind === "changes" ? "" : suggestedName(suggested)}
          about={opened.kind === "package" ? (opened.package.about ?? "") : ""}
          kept={kept}
          busy={busy || included.length === 0}
          onSave={(name, about, into) => void keep(name, about, into)}
          onCancel={opened.kind === "changes" ? null : () => setSaving(false)}
        />
      )}
      {/* What Save, Apply and Undo came to: outside the scrolling body, so that it is always in view. */}
      <div className="mass-result" role="status" aria-live="polite">
        {saved !== null && <p>{strings.changes.templateSaved(saved)}</p>}
        {report !== null && (
          <>
            <p>{massEditText.applied(report.applied)}</p>
            <Problems
              lines={report.failed.map((one) =>
                massEditText.failure(one.name, fieldLabel(entityOf(one.field), one.field), describeError(one.error)),
              )}
            />
          </>
        )}
        {undone !== null && (
          <>
            <p>{massEditText.undone(undone.undone)}</p>
            <Problems lines={undone.problems} />
          </>
        )}
      </div>

      <footer className="modal-foot">
        <span className="mass-foot-note" />
        {canSave && !saving && saved === null && (
          <button
            type="button"
            className={opened.kind === "changes" ? "primary package-save" : "package-save"}
            disabled={busy || !visible || !fresh || included.length === 0}
            onClick={() => setSaving(true)}
          >
            {text.save}
          </button>
        )}
        {canUndo && (
          <button
            type="button"
            className="package-undo"
            disabled={busy}
            data-tip={text.undoTitle}
            onClick={() => void undo()}
          >
            {text.undo}
          </button>
        )}
        {!applied && opened.kind !== "changes" && (
          <button
            type="button"
            className="primary package-apply"
            disabled={busy || !visible || !fresh || preview === null || preview.changes === 0}
            onClick={() => void apply()}
          >
            {massEditText.apply}
          </button>
        )}
        <button type="button" className="package-back" disabled={busy} onClick={onBack}>
          {templateText.back}
        </button>
      </footer>
    </>
  );
}

/** "23 clubs, 2 national teams". */
export function affectedText({ affected }: PackagePreview): string {
  const counts = ENTITIES.flatMap((entity) => {
    const count = affected[entity] ?? 0;
    return count > 0 ? [text.affected[entity](count)] : [];
  });
  return counts.join(", ");
}

/** The name a package gets unless another is typed: what it is and where, as much as a name holds. */
const suggestedName = (words: readonly (string | undefined)[]): string =>
  words
    .filter(Boolean)
    .join(": ")
    .slice(0, NAME_LENGTH);

/** What a template for many is called: by its own name, or the recipe's. */
const templateTitle = ({ key, template }: { key: string; template: Template }) =>
  key.startsWith("r:") ? recipeName(key.slice(2)) : template.name;

/** What a package made of the career's changes leaves out, and whom another career does not have. */
function LeftOutNotes({ made }: { made: MadePackage }) {
  return (
    <>
      {made.left > 0 && <p className="muted package-note">{text.left(made.left)}</p>}
      {made.newgens > 0 && <p className="muted package-note">{text.newgens(made.newgens)}</p>}
    </>
  );
}

interface TemplateChoiceProps {
  value: string;
  onPick: (picked: { key: string; template: Template } | null) => void;
  /** One that is offered though the user's templates have it no more: an automation keeps what it was made with. */
  own?: { key: string; template: Template } | null;
  /** Whether what it is for is said beside it: the select has its name for assistive technology alone. */
  bare?: boolean;
}

/** The select of the templates and the recipes there are, by what each is for. */
export function TemplateChoice({ value, onPick, own = null, bare = false }: TemplateChoiceProps) {
  const starts = { player: useStarts("player"), staff: useStarts("staff"), club: useStarts("club") };
  const entities: readonly Entity[] = ["player", "staff", "club"];
  const kept = entities.flatMap((entity) => starts[entity].saved);
  const lost = own !== null && own.key.startsWith("t:") && !kept.some((one) => `t:${one.name}` === own.key);
  const saved = lost ? [{ ...own.template, name: own.key.slice(2) }, ...kept] : kept;
  const pick = (key: string) => {
    const name = key.slice(2);
    const found = key.startsWith("t:")
      ? saved.find((one) => one.name === name)
      : entities.flatMap((entity) => starts[entity].offered).find((recipe) => recipe.key === name)?.template;
    onPick(found ? { key, template: found } : null);
  };
  return (
    <label className="package-choice">
      <span className={bare ? "sr-only" : undefined}>{text.template}</span>
      <select name="template" value={value} onChange={(e) => pick(e.currentTarget.value)}>
        <option value="">{text.pick}</option>
        {saved.length > 0 && (
          <optgroup label={templateText.mine}>
            {saved.map(({ name }) => (
              <option key={name} value={`t:${name}`}>
                {name}
              </option>
            ))}
          </optgroup>
        )}
        {entities.map(
          (entity) =>
            starts[entity].offered.length > 0 && (
              <optgroup key={entity} label={`${templateText.recipes} · ${templateText.kinds[entity]}`}>
                {starts[entity].offered.map((recipe) => (
                  <option key={recipe.key} value={`r:${recipe.key}`}>
                    {recipeName(recipe.key)}
                  </option>
                ))}
              </optgroup>
            ),
        )}
      </select>
    </label>
  );
}

interface SaveFormProps {
  suggested: string;
  about: string;
  kept: readonly Package[];
  busy: boolean;
  /** Called with the name and the words for a new package, or with the one the parts are added to. */
  onSave: (name: string, about: string, into: Package | null) => void;
  /** Null where there is nothing to do but to save it. */
  onCancel: (() => void) | null;
}

/** Where the package goes: a new one of the user's, with a name and a line about it, or into one there is. */
function SaveForm({ suggested, about: given, kept, busy, onSave, onCancel }: SaveFormProps) {
  const [name, setName] = useState(suggested);
  const [about, setAbout] = useState(given);
  // The name of the package they are added to; none for a new one.
  const [into, setInto] = useState<string | null>(null);
  const held = kept.find((one) => one.name === into) ?? null;
  return (
    <form
      className="package-save-form"
      data-takes-escape={onCancel === null ? undefined : true}
      onSubmit={(e) => {
        e.preventDefault();
        if (held !== null || name.trim() !== "") {
          onSave(name.trim(), about.trim(), held);
        }
      }}
      onKeyDown={(e) => {
        if (e.key === "Escape" && onCancel !== null) {
          e.stopPropagation();
          onCancel();
        }
      }}
    >
      {kept.length > 0 && (
        <select
          name="into"
          aria-label={text.save}
          value={into === null ? "" : `in:${into}`}
          onChange={(e) => setInto(e.currentTarget.value === "" ? null : e.currentTarget.value.slice("in:".length))}
        >
          <option value="">{text.newOne}</option>
          <optgroup label={text.addTo}>
            {kept.map((one) => (
              <option key={one.name} value={`in:${one.name}`}>
                {one.name}
              </option>
            ))}
          </optgroup>
        </select>
      )}
      {held === null && (
        <>
          <input
            name="name"
            className="package-name"
            autoFocus
            value={name}
            maxLength={NAME_LENGTH}
            placeholder={text.namePlaceholder}
            aria-label={text.namePlaceholder}
            spellCheck={false}
            autoComplete="off"
            onChange={(e) => setName(e.currentTarget.value)}
          />
          <input
            name="about"
            className="package-about"
            value={about}
            maxLength={ABOUT_LENGTH}
            placeholder={text.aboutPlaceholder}
            aria-label={text.aboutPlaceholder}
            autoComplete="off"
            onChange={(e) => setAbout(e.currentTarget.value)}
          />
        </>
      )}
      <button type="submit" className="package-keep" disabled={busy || (held === null && name.trim() === "")}>
        {strings.changes.saveTemplateButton}
      </button>
      {onCancel !== null && (
        <button type="button" className="package-cancel" onClick={onCancel}>
          {recipeText.cancel}
        </button>
      )}
    </form>
  );
}

// A part ----------------------------------------------------------------------------------------------------------------

interface PartRowProps {
  part: PackagePart;
  /** What it comes to; null while it is left out. */
  preview: PackagePartPreview | null;
  fields: Fields;
  /** Whether there is room to show every part's changes from the start. */
  roomy: boolean;
  included: boolean;
  /** Takes it in or leaves it out; null where there is no choice. */
  include: ((on: boolean) => void) | null;
  busy: boolean;
}

/** One part of the package: whom it is for and what it does, and what it changes in this save under it. */
function PartRow({ part, preview, fields, roomy, included, include, busy }: PartRowProps) {
  const title = partTitle(part);
  const head = (
    <>
      <span className="package-part-name">
        <strong>{title}</strong>
        <span className="muted">{partLine(part, fields)}</span>
      </span>
      {preview !== null && (
        <span className={preview.changes > 0 ? "package-part-count" : "package-part-count muted"}>
          {text.changes(preview.changes)}
        </span>
      )}
    </>
  );
  const details = preview === null ? null : partDetails(part, preview, fields);
  return (
    <li className={included ? "package-part" : "package-part out"}>
      {include !== null && (
        <input
          type="checkbox"
          checked={included}
          disabled={busy}
          aria-label={text.include(title)}
          onChange={(e) => include(e.currentTarget.checked)}
        />
      )}
      {details === null ? (
        <div className="package-part-head">{head}</div>
      ) : (
        // One that changes nothing says why.
        <details open={roomy || preview?.changes === 0}>
          <summary className="package-part-head">{head}</summary>
          <div className="package-part-body">{details}</div>
        </details>
      )}
    </li>
  );
}

/** What a part changes, whom it does not find and what it leaves alone; null where there is nothing to say of it. */
export function partDetails(part: PackagePart, preview: PackagePartPreview, fields: Fields): ReactNode {
  const entity = partEntity(part);
  const notes = [
    preview.without > 0 && text.without(preview.without),
    preview.missingCount > 0 && text.missing(missingNames(preview)),
  ].filter((note) => note !== false);
  const skipped = [...preview.closed, ...preview.skipped];
  const skippedCount = preview.closed.length + preview.skippedCount;
  const listed = isEachPart(part) || preview.changes > 0;
  if (!listed && notes.length === 0 && skippedCount + preview.left.length === 0) {
    return null;
  }
  return (
    <>
      {isRulePart(part) ? (
        <RuleTable preview={preview} />
      ) : isEachPart(part) ? (
        <EachTable part={part} preview={preview} fields={fields} />
      ) : (
        <PreviewTable entity={entity} preview={preview} fields={fields} />
      )}
      {notes.map((note) => (
        <p key={note} className="muted package-note">
          {note}
        </p>
      ))}
      {skippedCount + preview.left.length > 0 && (
        <SkippedList entity={entity} preview={{ skipped, skippedCount, left: preview.left }} />
      )}
    </>
  );
}

/** The first few that are missing, and how many more there are. */
function missingNames({ missing, missingCount }: PackagePartPreview): string {
  const names = missing.map(({ name, uid }) => name || `#${uid}`);
  // The list has only the first of them.
  return firstOf([...names, ...Array<string>(Math.max(0, missingCount - names.length)).fill("")]);
}

/** The squad rules a part changes, in both seasons' lists. */
function RuleTable({ preview }: { preview: PackagePartPreview }) {
  if (preview.rules.length === 0) {
    return null;
  }
  return (
    <div className="mass-table-wrap" role="region" aria-label={text.tableLabel} tabIndex={0}>
      <table className="grid mass-grid mass-changes">
        <thead>
          <tr>
            <th>{text.season}</th>
            <th>{text.rule}</th>
            <th>{massEditText.columns.change}</th>
          </tr>
        </thead>
        <tbody>
          {preview.rules.map((rule) => (
            <tr key={`${rule.competition}:${rule.season}:${rule.rule}`}>
              <td>{strings.competitions.seasons[rule.season]}</td>
              <td className="name">
                {ruleTitle(rule.kindName, rule.kind)}
                {rule.teamsFrom !== null && <span className="muted"> · {rule.teamsFrom}</span>}
              </td>
              <td className="change-value">{valueChange(rule.old, rule.new)}</td>
            </tr>
          ))}
        </tbody>
      </table>
    </div>
  );
}

/** Every value a part gives to those it names: from what to what where it changes one, and the value where it does not. */
function EachTable({ part, preview, fields }: { part: PackageEachPart; preview: PackagePartPreview; fields: Fields }) {
  const values = useMemo(() => {
    const changes = new Map(preview.rows.map((row) => [`${row.uid}:${row.field}`, row] as const));
    const missing = new Set(preview.missing.map(({ uid }) => uid));
    const all = part.each
      .filter(({ uid }) => !missing.has(uid))
      .flatMap(({ uid, name, values: given }) =>
        Object.entries(given).map(([field, value]) => {
          const change = changes.get(`${uid}:${field}`);
          return { uid, name: change?.name ?? name ?? "", field, value, old: change?.old ?? null };
        }),
      );
    // What it changes first, each kept in the order it has.
    return [...all.filter(({ old }) => old !== null), ...all.filter(({ old }) => old === null)];
  }, [part, preview]);
  if (values.length === 0) {
    return null;
  }
  const more = values.length - VALUES_LISTED;
  return (
    <div className="mass-listing">
      <div className="mass-table-wrap" role="region" aria-label={text.tableLabel} tabIndex={0}>
        <table className="grid mass-grid mass-changes">
          <thead>
            <tr>
              <th>{massEditText.columns.name}</th>
              <th>{part.entity === "staff" ? profileText.id : profileText.uid}</th>
              <th>{massEditText.columns.field}</th>
              <th>{massEditText.columns.change}</th>
            </tr>
          </thead>
          <tbody>
            {values.slice(0, VALUES_LISTED).map(({ uid, name, field: key, value, old }) => {
              const field = fields.get(key);
              const words = (stored: number) => valueText(field, field ? shownValue(field, stored) : stored);
              return (
                <tr key={`${uid}:${key}`}>
                  <td className="name">{name}</td>
                  <td className="uid">{uid}</td>
                  <td>{fieldLabel(part.entity, key)}</td>
                  <td className={old === null ? "muted" : "change-value"}>
                    {old === null ? words(value) : valueChange(words(old), words(value))}
                  </td>
                </tr>
              );
            })}
          </tbody>
        </table>
      </div>
      {more > 0 && <p className="mass-more">{massEditText.more(more)}</p>}
    </div>
  );
}
