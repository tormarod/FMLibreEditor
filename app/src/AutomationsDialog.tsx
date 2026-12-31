// The career's automations, in one dialog with two faces: the list of them, each with the box that starts and stops it,
// over the ready-made ones to start from; and one of them, with its form and its history (see `AutomationView`).

import { useCallback, useContext, useEffect, useId, useRef, useState } from "react";
import { createPortal } from "react-dom";
import {
  automationLine,
  blankForm,
  formOf,
  judgeForm,
  nextText,
  runText,
  starterForm,
  STARTERS,
  type AutomationForm,
  type Judged,
  type Tables,
} from "./automationDraft";
import {
  deleteAutomation,
  keepAutomation,
  readAutomations,
  runAutomation,
  stopAutomations,
  switchAutomation,
  useAutomations,
} from "./automations";
import { AutomationView, ranText } from "./AutomationView";
import { changeLog, undoBatch } from "./editing";
import { describeError, formatDate } from "./format";
import { strings } from "./i18n";
import { automationText as text, massEditText, recipeText, templateText } from "./labels";
import { Problems } from "./MassEditDialog";
import { undoFailureLines } from "./massDraft";
import { useFieldTables } from "./PackageView";
import type { Automation, LoggedChange } from "./types";
import { useModal } from "./useModal";
import { EditorContext } from "./useProfileEditing";
import { usePlaces } from "./WhomPicker";

/** What is on show, and how it was when it was opened. */
interface Opened {
  title: string;
  form: AutomationForm;
  first: AutomationForm;
}

/** What Run now or Undo came to. */
interface Outcome {
  line: string;
  problems: string[];
}

const same = (a: AutomationForm, b: AutomationForm) => JSON.stringify(a) === JSON.stringify(b);

/** Why none can be kept: the save has no human manager. */
const noCareer = () => describeError({ code: "automation.noCareer", params: {}, message: "" });

export function AutomationsDialog({ onClose }: { onClose: () => void }) {
  const { gameDate, onEdited } = useContext(EditorContext);
  const view = useAutomations();
  const titleId = useId();
  const aboutId = useId();
  const dialog = useRef<HTMLDivElement>(null);
  const cancel = useRef<HTMLButtonElement>(null);
  const alive = useRef(true);
  const [opened, setOpened] = useState<Opened | null>(null);
  // The question that is up: whether to delete the one on show, or to drop what was changed in it.
  const [asking, setAsking] = useState<"delete" | "discard" | null>(null);
  const [busy, setBusy] = useState(false);
  const [outcome, setOutcome] = useState<Outcome | null>(null);
  const [error, setError] = useState<string | null>(null);
  const showError = useCallback((e: unknown) => setError(describeError(e)), []);
  const places = usePlaces(showError);
  const tables = useFieldTables(showError);
  const today = view.today ?? gameDate;

  const form = opened?.form ?? null;
  const kept = view.automations.find(({ id }) => id === form?.id) ?? null;
  const unchanged = opened === null || same(opened.form, opened.first);
  const judged: Judged | null = form !== null && tables !== null ? judgeForm(form, tables, places) : null;

  const open = (title: string, next: AutomationForm) => {
    setOpened({ title, form: next, first: next });
    setOutcome(null);
    setError(null);
  };
  const toList = () => {
    setOpened(null);
    setAsking(null);
    setOutcome(null);
    setError(null);
  };
  const back = () => (unchanged ? toList() : setAsking("discard"));

  // Escape takes a question back, then goes back to the list, then closes.
  useModal(dialog, !busy, asking !== null ? () => setAsking(null) : opened !== null ? back : onClose);

  // Focus comes to the dialog, and goes back to what had it once it closes. One may have run since they were read.
  useEffect(() => {
    alive.current = true;
    const before = document.activeElement;
    readAutomations().catch(showError);
    return () => {
      alive.current = false;
      if (before instanceof HTMLElement && before.isConnected) {
        before.focus();
      }
    };
  }, [showError]);

  // Each face starts at its top.
  const face = opened === null ? "list" : "automation";
  useEffect(() => dialog.current?.focus(), [face]);

  // The game has another career now: the one on show is none of its.
  const gone = form?.id !== undefined && kept === null;
  useEffect(() => {
    if (gone) {
      toList();
    }
  }, [gone]);

  // A question starts on its safe answer; a button that went takes focus with it, which comes back to the dialog.
  useEffect(() => {
    if (asking !== null) {
      cancel.current?.focus();
    } else if (!busy && (document.activeElement === document.body || document.activeElement === null)) {
      dialog.current?.focus();
    }
  }, [asking, busy, view]);

  /** Runs one call at a time; what it throws is shown. */
  const run = async (task: () => Promise<void>) => {
    if (busy) {
      return;
    }
    setBusy(true);
    setError(null);
    setOutcome(null);
    try {
      await task();
    } catch (e) {
      if (alive.current) {
        showError(e);
      }
    } finally {
      if (alive.current) {
        setBusy(false);
      }
    }
  };

  const toggle = (automation: Automation) =>
    run(async () => {
      await switchAutomation(automation.id, !automation.on);
    });

  const stopAll = () =>
    run(async () => {
      await stopAutomations();
    });

  const save = () =>
    run(async () => {
      if (judged !== null && "draft" in judged) {
        await keepAutomation(judged.draft);
        toList();
      }
    });

  const remove = () =>
    run(async () => {
      setAsking(null);
      if (form?.id !== undefined) {
        await deleteAutomation(form.id);
        toList();
      }
    });

  const runNow = () =>
    run(async () => {
      if (kept === null) {
        return;
      }
      const ran = await runAutomation(kept.id);
      setOutcome({
        line: ranText(ran),
        problems: ran.changed > 0 && ran.refusal !== undefined ? [describeError(ran.refusal)] : [],
      });
    });

  const undo = (batch: number) =>
    run(async () => {
      const done = await undoBatch(batch);
      if (done.undone > 0) {
        onEdited();
      }
      // The failures only have the numbers of the changes: the log names them.
      const log = done.failed.length > 0 ? await changeLog().catch((): LoggedChange[] => []) : [];
      setOutcome({ line: massEditText.undone(done.undone), problems: undoFailureLines(done.failed, log) });
      await readAutomations();
    });

  const anyOn = view.automations.some(({ on, over }) => on && !over);
  const canSave = judged !== null && "draft" in judged && (form?.id === undefined || !unchanged);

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
        className="modal mass-dialog packages-dialog automations-dialog"
        data-face={face}
        role="dialog"
        aria-modal="true"
        aria-labelledby={titleId}
        aria-describedby={opened === null ? aboutId : undefined}
        aria-busy={busy || undefined}
        tabIndex={-1}
      >
        <header className="modal-head">
          <h2 id={titleId}>{opened?.title ?? text.title}</h2>
          {opened === null && (
            <p id={aboutId} className="mass-scope-note">
              {text.about}
            </p>
          )}
        </header>

        {opened !== null && judged !== null && tables !== null ? (
          <AutomationView
            form={opened.form}
            judged={judged}
            kept={kept}
            unchanged={unchanged}
            tables={tables}
            places={places}
            today={today}
            revision={view.revision}
            busy={busy}
            onForm={(next) => setOpened({ ...opened, form: next })}
            onUndo={(batch) => void undo(batch)}
          />
        ) : (
          <div className="modal-body">
            {!view.kept && <p className="muted package-note">{noCareer()}</p>}
            {view.kept && !view.fileKnown && <p className="muted package-note">{text.fileUnknown}</p>}
            {view.kept && (
              <section className="package-list automation-list">
                <h3>{text.mine}</h3>
                {view.automations.length === 0 && <p className="muted package-note">{text.empty}</p>}
                {view.automations.length > 0 && (
                  <ul>
                    {view.automations.map((automation) => (
                      <AutomationRow
                        key={automation.id}
                        automation={automation}
                        tables={tables}
                        busy={busy}
                        onToggle={() => void toggle(automation)}
                        onOpen={() => tables && open(automation.name, formOf(automation, tables, today))}
                      />
                    ))}
                  </ul>
                )}
              </section>
            )}
            <section className="package-list">
              <h3>{text.starters}</h3>
              <ul>
                {STARTERS.map((starter) => {
                  const start = starterForm(starter, today);
                  const stands = tables && judgeForm(start, tables, null);
                  return (
                    <li key={starter} data-starter={starter}>
                      <button
                        type="button"
                        className="package-open"
                        disabled={busy || !view.kept || tables === null}
                        onClick={() => open(start.name, start)}
                      >
                        <strong>{start.name}</strong>
                        <span>{stands && "draft" in stands && automationLine(stands.draft, tables)}</span>
                      </button>
                    </li>
                  );
                })}
              </ul>
            </section>
          </div>
        )}

        {/* What Run now and Undo came to: a live region that is always there. */}
        <div className="mass-result" role="status" aria-live="polite">
          {outcome !== null && (
            <>
              <p>{outcome.line}</p>
              <Problems lines={outcome.problems} />
            </>
          )}
        </div>
        {error !== null && (
          <div className="banner mass-error" role="alert">
            {error}
          </div>
        )}

        <footer className="modal-foot">
          <span className="mass-foot-note">
            {asking === "delete" && kept !== null
              ? templateText.confirmDelete(kept.name)
              : asking === "discard"
                ? templateText.discard
                : ""}
          </span>
          {asking !== null ? (
            <>
              <button
                type="button"
                className="destroy template-confirm"
                disabled={busy}
                onClick={() => (asking === "delete" ? void remove() : toList())}
              >
                {asking === "delete" ? templateText.deleteConfirm : templateText.discardConfirm}
              </button>
              <button ref={cancel} type="button" className="template-keep" onClick={() => setAsking(null)}>
                {recipeText.cancel}
              </button>
            </>
          ) : opened !== null ? (
            <>
              {kept !== null && (
                <>
                  <button
                    type="button"
                    className="automation-delete"
                    disabled={busy}
                    onClick={() => setAsking("delete")}
                  >
                    {templateText.deleteConfirm}
                  </button>
                  <button
                    type="button"
                    className="automation-run"
                    disabled={busy || !unchanged}
                    onClick={() => void runNow()}
                  >
                    {text.runNow}
                  </button>
                </>
              )}
              <button
                type="button"
                className="primary automation-save"
                disabled={busy || !canSave}
                onClick={() => void save()}
              >
                {strings.changes.saveTemplateButton}
              </button>
              <button type="button" className="package-back" disabled={busy} onClick={back}>
                {templateText.back}
              </button>
            </>
          ) : (
            <>
              {anyOn && (
                <button type="button" className="automation-stop" disabled={busy} onClick={() => void stopAll()}>
                  {text.stopAll}
                </button>
              )}
              <button
                type="button"
                className="automation-new"
                disabled={busy || !view.kept || tables === null}
                onClick={() => open(text.create, blankForm(today))}
              >
                {text.create}
              </button>
              <button type="button" className="mass-close" disabled={busy} onClick={onClose}>
                {massEditText.close}
              </button>
            </>
          )}
        </footer>
      </div>
    </div>,
    document.body,
  );
}

interface AutomationRowProps {
  automation: Automation;
  tables: Tables | null;
  busy: boolean;
  onToggle: () => void;
  onOpen: () => void;
}

/** One of the career's: the box that starts and stops it, and the button that opens it, with its next and last day. */
function AutomationRow({ automation, tables, busy, onToggle, onOpen }: AutomationRowProps) {
  const { name, on, over, next, runs } = automation;
  const [last] = runs;
  const nextDay = nextText(automation);
  return (
    <li className={on && !over ? undefined : "off"} data-automation={automation.id}>
      <label className="automation-switch">
        <input type="checkbox" checked={on} disabled={busy} aria-label={`${text.on}: ${name}`} onChange={onToggle} />
        {on ? text.on : text.off}
      </label>
      <button type="button" className="automation-open" disabled={busy || tables === null} onClick={onOpen}>
        <strong>{name}</strong>
        <span>{on && (next === undefined ? nextDay : text.next(nextDay))}</span>
        <span className="muted">{tables && automationLine(automation, tables)}</span>
        <span className="muted">{last && `${formatDate(last.date)}: ${runText(last)}`}</span>
      </button>
    </li>
  );
}
