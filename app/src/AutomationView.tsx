// One automation on show (see `AutomationsDialog`): the form of when it runs, what it does and for whom; its next day
// and what it would come to if it ran now; and the history of its runs. What the form holds and stands for is in
// `automationDraft.ts`.

import { useEffect, useId, useLayoutEffect, useRef, useState, type ReactNode } from "react";
import {
  endingText,
  JOBS,
  MONEY_FIELDS,
  MONTHS_RANGE,
  NAME_LENGTH,
  nextText,
  partOf,
  picksWhom,
  runText,
  STEPS,
  stepName,
  stepTitle,
  suggestedName,
  WEEKDAYS,
  type AutomationForm,
  type Box,
  type JobKind,
  type Judged,
  type Tables,
  type WhenKey,
} from "./automationDraft";
import { planAutomation } from "./automations";
import { isOffered, ValueInput } from "./ChangesForm";
import { isoFromNumber, numberFromDate } from "./editing";
import { describeError, formatDate } from "./format";
import { strings } from "./i18n";
import {
  automationText as text,
  careerText,
  fieldLabel,
  massEditText,
  packageText,
  templateText,
} from "./labels";
import { AGE_RANGE, groupFields, operationKinds } from "./massDraft";
import { affectedText, partDetails, TemplateChoice } from "./PackageView";
import type {
  Automation,
  AutomationDraft,
  AutomationPlan,
  AutomationRun,
  EditField,
  FmDate,
  PackagePlaces,
} from "./types";
import { WhomPicker, type PlaceKind } from "./WhomPicker";

/** How long a choice waits for the next before it is worked out what it comes to. */
const WAIT_MS = 250;

/** The kinds of places one can be for. */
const PLACES: readonly PlaceKind[] = ["myClubs", "clubs", "league", "nation", "topDivisions", "everyone"];

const NO_FIELDS: ReadonlyMap<string, EditField> = new Map();

interface AutomationViewProps {
  form: AutomationForm;
  judged: Judged;
  /** The career's automation it is an edit of; null for a new one. */
  kept: Automation | null;
  /** Whether the form is still as it was opened. */
  unchanged: boolean;
  tables: Tables;
  places: PackagePlaces | null;
  /** The game's day. */
  today: FmDate | null;
  /** The number of changes there were to the career's automations: after each, what it comes to is worked out anew. */
  revision: number;
  busy: boolean;
  onForm: (form: AutomationForm) => void;
  /** Takes back what a run wrote, by its mass edit. */
  onUndo: (batch: number) => void;
}

export function AutomationView(props: AutomationViewProps) {
  const { form, judged, kept, unchanged, tables, places, today, revision, busy, onForm, onUndo } = props;
  const problemId = useId();
  const set = (change: Partial<AutomationForm>) => onForm({ ...form, ...change });
  const draft = "draft" in judged ? judged.draft : null;
  const problem = "draft" in judged ? null : judged;
  // One that is over is only worked out for another day.
  const over = kept !== null && kept.over && unchanged;
  const { planned, fresh } = usePlan(over ? null : draft, revision);
  const suggested = draft === null ? undefined : suggestedName(draft, tables);
  const noteOf = (box: Box) => (problem?.at === box && problem.message !== null ? problemId : undefined);

  return (
    <div className="modal-body automation-body">
      <fieldset className="automation-form shape-fields" disabled={busy}>
        <Row label={text.when}>
          <select
            name="when"
            aria-label={text.when}
            value={form.when}
            onChange={(e) => set({ when: e.currentTarget.value as WhenKey })}
          >
            <option value="day">{text.whens.day}</option>
            {WEEKDAYS.map((key, day) => (
              <option key={key} value={key}>
                {text.weekdays[day]}
              </option>
            ))}
            <option value="match">{text.whens.match}</option>
            <option value="season">{text.whens.season}</option>
            <option value="date">{text.whens.date}</option>
          </select>
          {form.when === "date" && (
            <input
              name="date"
              type="date"
              className="mass-input"
              aria-label={text.day}
              min={today ? isoFromNumber(numberFromDate(today)) : undefined}
              value={form.date}
              onChange={(e) => set({ date: e.currentTarget.value })}
            />
          )}
        </Row>
        <Row label={text.do}>
          <select
            name="job"
            aria-label={text.do}
            value={form.job}
            onChange={(e) => set({ job: e.currentTarget.value as JobKind })}
          >
            {JOBS.map((job) => (
              <option key={job} value={job}>
                {text.jobs[job]}
              </option>
            ))}
          </select>
          <JobFields form={form} kept={kept} tables={tables} noteOf={noteOf} onChange={set} />
          {problem !== null && problem.message !== null && (
            <p id={problemId} className="mass-note" role="alert">
              {problem.message}
            </p>
          )}
        </Row>
        {picksWhom(form.job) && (
          <Row label={packageText.for}>
            <WhomPicker bare kinds={PLACES} places={places} value={form.place} onChange={(place) => set({ place })} />
          </Row>
        )}
        <Row label={templateText.name}>
          <input
            name="name"
            className="mass-input automation-name"
            aria-label={templateText.name}
            value={form.name}
            maxLength={NAME_LENGTH}
            placeholder={suggested}
            spellCheck={false}
            autoComplete="off"
            onChange={(e) => set({ name: e.currentTarget.value })}
          />
        </Row>
      </fieldset>

      {/* A live region that is always there, so that it is read out when it is worked out. */}
      <div className={`automation-form automation-plan${fresh || over ? "" : " stale"}`} role="status">
        {(draft !== null || over) && (
          <>
            <Row label={text.nextRun}>
              <span>
                {kept !== null && !kept.on
                  ? text.off
                  : over
                    ? text.over
                    : planned?.plan && nextText({ next: planned.plan.next, over: false, when: (draft ?? kept)!.when })}
              </span>
            </Row>
            {!over && draft !== null && (
              <Row label={text.ifNow}>
                {planned === null ? (
                  <span className="muted">{packageText.working}</span>
                ) : planned.plan === null ? (
                  <span className="note error">{planned.error}</span>
                ) : (
                  <Outcome draft={planned.draft} plan={planned.plan} tables={tables} />
                )}
              </Row>
            )}
          </>
        )}
      </div>

      {kept !== null && <History automation={kept} busy={busy} onUndo={onUndo} />}
    </div>
  );
}

/** A line of the form: its name, and what is picked or said. */
function Row({ label, children }: { label: string; children: ReactNode }) {
  return (
    <div className="automation-row">
      <span className="automation-label">{label}</span>
      <div className="automation-fields">{children}</div>
    </div>
  );
}

interface JobFieldsProps {
  form: AutomationForm;
  kept: Automation | null;
  tables: Tables;
  /** The id of the line that says why the box cannot be applied; none while it can. */
  noteOf: (box: Box) => string | undefined;
  onChange: (change: Partial<AutomationForm>) => void;
}

/** What the job that is picked asks for. */
function JobFields({ form, kept, tables, noteOf, onChange }: JobFieldsProps) {
  switch (form.job) {
    case "team":
      return (
        <div className="automation-params automation-steps">
          {STEPS.filter((step) => step !== "boost" || form.when === "match").map((step) => (
            <label key={step} data-tip={stepTitle(step)}>
              <input
                type="checkbox"
                name={step}
                checked={form.steps.includes(step)}
                onChange={(e) =>
                  onChange({
                    steps: e.currentTarget.checked
                      ? [...form.steps, step]
                      : form.steps.filter((other) => other !== step),
                  })
                }
              />
              {stepName(step)}
            </label>
          ))}
        </div>
      );
    case "keep": {
      const fields = tables.get("player") ?? NO_FIELDS;
      // What has a floor and a ceiling.
      const offered = [...fields.values()].filter(
        (field) => (isOffered(field) || field.key === form.field) && operationKinds(field).includes("atLeast"),
      );
      return (
        <div className="automation-params">
          <select
            name="field"
            aria-label={massEditText.field}
            value={form.field}
            // The same number means something else for another field: it is typed again.
            onChange={(e) => onChange({ field: e.currentTarget.value, value: "" })}
          >
            {groupFields("player", offered).map((group) => (
              <optgroup key={group.id} label={massEditText.groups[group.id]}>
                {group.fields.map(({ key }) => (
                  <option key={key} value={key}>
                    {fieldLabel("player", key)}
                  </option>
                ))}
              </optgroup>
            ))}
          </select>
          <select
            name="limit"
            aria-label={massEditText.operation}
            value={form.limit}
            onChange={(e) => onChange({ limit: e.currentTarget.value as AutomationForm["limit"] })}
          >
            <option value="atLeast">{massEditText.operations.atLeast}</option>
            <option value="atMost">{massEditText.operations.atMost}</option>
          </select>
          <span className="mass-value-cell">
            <ValueInput
              field={fields.get(form.field)}
              kind={form.limit}
              value={form.value}
              label={massEditText.values[form.limit]}
              noteId={noteOf("value")}
              onChange={(value) => onChange({ value })}
            />
          </span>
          <NumberBox
            name="toAge"
            before={text.toAge}
            hint={text.anyAge}
            value={form.toAge}
            range={AGE_RANGE}
            noteId={noteOf("toAge")}
            onChange={(toAge) => onChange({ toAge })}
          />
        </div>
      );
    }
    case "money":
      return (
        <div className="automation-params">
          <select
            name="moneyField"
            aria-label={massEditText.field}
            value={form.moneyField}
            onChange={(e) => onChange({ moneyField: e.currentTarget.value })}
          >
            {MONEY_FIELDS.map((field) => (
              <option key={field} value={field}>
                {fieldLabel("club", field)}
              </option>
            ))}
          </select>
          <span className="mass-value-cell">
            <ValueInput
              field={tables.get("club")?.get(form.moneyField)}
              kind="add"
              value={form.amount}
              label={massEditText.values.add}
              noteId={noteOf("amount")}
              onChange={(amount) => onChange({ amount })}
            />
          </span>
        </div>
      );
    case "template": {
      // The template it was made with, which the user may have deleted since.
      const job = kept?.job;
      const own = job?.do === "template" && job.recipe === undefined ? job.template : null;
      return (
        <div className="automation-params">
          <TemplateChoice
            bare
            own={own && { key: `t:${own.name}`, template: own }}
            value={form.template?.key ?? ""}
            onPick={(template) => onChange({ template })}
          />
        </div>
      );
    }
    case "contracts":
      return (
        <div className="automation-params">
          <NumberBox
            name="months"
            before={text.before}
            after={text.after}
            value={form.months}
            range={MONTHS_RANGE}
            noteId={noteOf("months")}
            onChange={(months) => onChange({ months })}
          />
        </div>
      );
    case "unfreeze":
      return null;
  }
}

interface NumberBoxProps {
  name: string;
  before: string;
  after?: string;
  /** What the empty box says. */
  hint?: string;
  value: string;
  range: { min: number; max: number };
  noteId: string | undefined;
  onChange: (value: string) => void;
}

/** A small whole number, with its words around it. */
function NumberBox({ name, before, after, hint, value, range, noteId, onChange }: NumberBoxProps) {
  return (
    <label className="automation-number">
      {before}
      <input
        name={name}
        type="number"
        className={noteId === undefined ? "mass-input" : "mass-input invalid"}
        min={range.min}
        max={range.max}
        step={1}
        placeholder={hint}
        value={value}
        aria-invalid={noteId !== undefined || undefined}
        aria-describedby={noteId}
        onChange={(e) => onChange(e.currentTarget.value)}
        // A wheel turned over the focused input would change it: let go of it, so the dialog scrolls.
        onWheel={(e) => e.currentTarget.blur()}
      />
      {after}
    </label>
  );
}

// What it comes to ----------------------------------------------------------------------------------------------------

/** What an automation was last found to come to, or why it cannot be kept. */
interface Planned {
  /** What was asked: the same again is not worked out anew. */
  key: string;
  draft: AutomationDraft;
  plan: AutomationPlan | null;
  error: string | null;
}

/** What `draft` would come to if it ran now, worked out a moment after it changed. */
function usePlan(draft: AutomationDraft | null, revision: number): { planned: Planned | null; fresh: boolean } {
  const [planned, setPlanned] = useState<Planned | null>(null);
  // Its name changes nothing.
  const key = draft === null ? null : JSON.stringify([revision, { ...draft, name: "" }]);
  const latest = useRef(draft);
  useLayoutEffect(() => {
    latest.current = draft;
  });
  useEffect(() => {
    if (key === null) {
      return;
    }
    let current = true;
    const work = () => {
      const now = latest.current;
      if (now === null) {
        return;
      }
      planAutomation(now).then(
        (plan) => current && setPlanned({ key, draft: now, plan, error: null }),
        (e) => current && setPlanned({ key, draft: now, plan: null, error: describeError(e) }),
      );
    };
    const timer = window.setTimeout(work, WAIT_MS);
    return () => {
      current = false;
      window.clearTimeout(timer);
    };
  }, [key]);
  return { planned: key === null ? null : planned, fresh: planned !== null && planned.key === key };
}

/** What a run would change or tell: the changes of values open on the list of them. */
function Outcome({ draft, plan, tables }: { draft: AutomationDraft; plan: AutomationPlan; tables: Tables }) {
  const { changes, count = 0 } = plan;
  const part = partOf(draft);
  if (changes !== undefined && part !== null) {
    const line =
      changes.changes === 0
        ? text.nothingToDo
        : `${packageText.changes(changes.changes)} · ${affectedText(changes)}`;
    const [preview] = changes.parts;
    const details = preview && partDetails(part, preview, tables.get(part.entity) ?? NO_FIELDS);
    return details ? (
      <details>
        <summary className="package-part-head">{line}</summary>
        <div className="package-part-body">{details}</div>
      </details>
    ) : (
      <span>{line}</span>
    );
  }
  switch (draft.job.do) {
    case "team":
      return count > 0 ? (
        <span>{packageText.affected.player(count)}</span>
      ) : (
        <span className="note error">{describeError({ code: "automation.noClub", params: {}, message: "" })}</span>
      );
    case "contracts": {
      const names = endingText({ players: plan.players, count });
      return <span>{count > 0 ? `${text.told(count)}: ${names}` : text.nothingToDo}</span>;
    }
    default:
      return <span>{count > 0 ? careerText.frozen(count) : text.nothingToDo}</span>;
  }
}

// Its history ---------------------------------------------------------------------------------------------------------

/** The runs of an automation, the last one first, each with its undo while the change log has what it wrote. */
function History({
  automation: { runs, written },
  busy,
  onUndo,
}: {
  automation: Automation;
  busy: boolean;
  onUndo: (batch: number) => void;
}) {
  return (
    <section className="package-list automation-history">
      <h3>{text.history}</h3>
      {runs.length === 0 ? (
        <p className="muted package-note">{text.neverRan}</p>
      ) : (
        <ul>
          {runs.map((run) => {
            const log = written.find((one) => one.run === run.at);
            const undone = log !== undefined && log.standing === 0;
            return (
              <li key={run.at} data-gone={run.gone || undefined}>
                <span className="automation-day">{formatDate(run.date)}</span>
                <span className="automation-what">
                  {undone ? strings.changes.batchCount(run.changed, 0) : ranText(run)}
                </span>
                {run.gone && (
                  <span className="tag" data-tip={text.goneTitle}>
                    {text.gone}
                  </span>
                )}
                {!run.gone && log !== undefined && log.undoable > 0 && (
                  <button type="button" className="automation-undo" disabled={busy} onClick={() => onUndo(log.batch)}>
                    {strings.changes.undo}
                  </button>
                )}
              </li>
            );
          })}
        </ul>
      )}
    </section>
  );
}

/** What a run came to, with the first of the players whose contracts it told of. */
export const ranText = (run: AutomationRun): string =>
  run.count > 0 ? `${runText(run)}: ${endingText(run)}` : runText(run);
