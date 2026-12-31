// Scenarios and packages, in one dialog with three faces: the lists of the scenarios the app comes with and of the
// packages the user keeps, one of them with everything it would change (see `PackageView`), and the box another's
// package is pasted into or read into from a file.

import { useCallback, useEffect, useId, useRef, useState } from "react";
import { createPortal } from "react-dom";
import { call } from "./api";
import {
  changeLog,
  deletePackage,
  exportPackage,
  packageOfChanges,
  packages,
  readPackage,
  scenarios,
  sharedPackage,
} from "./editing";
import { describeError } from "./format";
import { ImportBox } from "./ImportBox";
import { ExportedNote, KeptActions, useCopied } from "./KeptActions";
import { massEditText, packageText as text, recipeText, templateText } from "./labels";
import { packageLine } from "./packageWords";
import { PackageView, useFieldTables, type Opened } from "./PackageView";
import type { ExportReport, Package, ScenarioAsks } from "./types";
import { useModal } from "./useModal";
import { usePlaces } from "./WhomPicker";

/** What heads the dialog: the name of what is open, and a line about it. */
function heading(opened: Opened | null, importing: boolean): { title: string; about?: string } {
  if (opened === null) {
    return { title: importing ? text.importTitle : text.title };
  }
  switch (opened.kind) {
    case "scenario":
      return { title: text.names[opened.asks.scenario], about: text.notes[opened.asks.scenario] };
    case "template":
      return { title: text.fromTemplate, about: text.fromTemplateNote };
    case "changes":
      return { title: text.myChanges, about: text.fromChangesTitle };
    case "package":
      return { title: opened.package.name || text.importTitle, about: opened.package.about };
  }
}

export function PackagesDialog({ onClose }: { onClose: () => void }) {
  const titleId = useId();
  const aboutId = useId();
  const dialog = useRef<HTMLDivElement>(null);
  const cancel = useRef<HTMLButtonElement>(null);
  const alive = useRef(true);
  const [offered, setOffered] = useState<ScenarioAsks[]>([]);
  const [kept, setKept] = useState<Package[] | null>(null);
  const [opened, setOpened] = useState<Opened | null>(null);
  const [importing, setImporting] = useState(false);
  const [pasted, setPasted] = useState("");
  // The name of the package that is asked about before it is deleted.
  const [deleting, setDeleting] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const [copied, setCopied] = useCopied();
  const [report, setReport] = useState<ExportReport | null>(null);
  const [error, setError] = useState<string | null>(null);
  const showError = useCallback((e: unknown) => setError(describeError(e)), []);
  const places = usePlaces(showError);
  const tables = useFieldTables(showError);
  const inList = opened === null && !importing;

  const toList = () => {
    setOpened(null);
    setImporting(false);
    setPasted("");
    setError(null);
  };
  const open = (next: Opened) => {
    setOpened(next);
    setImporting(false);
    setReport(null);
    setError(null);
  };

  // Escape takes a question back, then goes back to the lists, then closes.
  useModal(dialog, !busy, deleting !== null ? () => setDeleting(null) : inList ? onClose : toList);

  // Focus comes to the dialog, and goes back to what had it once it closes.
  useEffect(() => {
    alive.current = true;
    const before = document.activeElement;
    return () => {
      alive.current = false;
      if (before instanceof HTMLElement && before.isConnected) {
        before.focus();
      }
    };
  }, []);

  useEffect(() => {
    let current = true;
    const failed = (e: unknown) => current && showError(e);
    scenarios().then((read) => current && setOffered(read), failed);
    packages().then((read) => current && setKept(read), failed);
    return () => {
      current = false;
    };
  }, [showError]);

  // Each face starts on what is filled in first, and at its top.
  useEffect(() => {
    const box = dialog.current;
    ((importing && box?.querySelector<HTMLElement>("textarea")) || box)?.focus();
  }, [importing, opened]);

  // A question starts on its safe answer; a button that went takes focus with it, which comes back to the dialog.
  useEffect(() => {
    if (deleting !== null) {
      cancel.current?.focus();
    } else if (!busy && (document.activeElement === document.body || document.activeElement === null)) {
      dialog.current?.focus();
    }
  }, [deleting, busy, kept]);

  /** Runs one call at a time; what it throws is shown. */
  const run = async (task: () => Promise<void>) => {
    if (busy) {
      return;
    }
    setBusy(true);
    setError(null);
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

  const copy = (name: string) =>
    run(async () => {
      await navigator.clipboard.writeText(await sharedPackage(name));
      setCopied(name);
    });

  const write = (name: string) =>
    run(async () => {
      setReport(null);
      const done = await exportPackage(name);
      if (alive.current) {
        setReport(done);
      }
    });

  const show = () =>
    run(async () => {
      if (report !== null) {
        await call("show_export", { path: report.path });
      }
    });

  const remove = (name: string) =>
    run(async () => {
      setDeleting(null);
      const left = await deletePackage(name);
      if (alive.current) {
        setKept(left);
        setReport(null);
      }
    });

  const read = () =>
    run(async () => {
      const found = await readPackage(pasted);
      if (alive.current) {
        open({ kind: "package", package: found, kept: false });
      }
    });

  /** A package of every change of this career by the user's own hand that was not undone, and that the save has. */
  const fromChanges = () =>
    run(async () => {
      const log = await changeLog();
      const own = log.filter(({ origin }) => origin?.kind !== "automation");
      const ids = own.filter((change) => change.undoneAt === null && change.inGame !== false).map(({ id }) => id);
      const made = await packageOfChanges(ids);
      if (alive.current) {
        open({ kind: "changes", made });
      }
    });

  const { title, about } = heading(opened, importing);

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
        className="modal mass-dialog packages-dialog"
        data-face={opened !== null ? "package" : importing ? "import" : "list"}
        role="dialog"
        aria-modal="true"
        aria-labelledby={titleId}
        aria-describedby={about ? aboutId : undefined}
        aria-busy={busy || undefined}
        tabIndex={-1}
      >
        <header className="modal-head">
          <h2 id={titleId}>{title}</h2>
          {about && (
            <p id={aboutId} className="mass-scope-note">
              {about}
            </p>
          )}
        </header>

        {opened !== null ? (
          <PackageView
            opened={opened}
            title={title}
            places={places}
            tables={tables}
            kept={kept ?? []}
            busy={busy}
            run={run}
            onKept={setKept}
            onBack={toList}
          />
        ) : importing ? (
          <div className="modal-body">
            <ImportBox
              placeholder={text.paste}
              value={pasted}
              busy={busy}
              onChange={setPasted}
              onFile={(file) => run(async () => setPasted(await file.text()))}
            />
          </div>
        ) : (
          <div className="modal-body">
            <section className="package-list">
              <h3>{text.scenarios}</h3>
              <ul>
                {offered.map((asks) => (
                  <li key={asks.scenario} data-scenario={asks.scenario}>
                    <button
                      type="button"
                      className="package-open"
                      disabled={busy}
                      onClick={() => open({ kind: "scenario", asks })}
                    >
                      <strong>{text.names[asks.scenario]}</strong>
                      <span>{text.notes[asks.scenario]}</span>
                    </button>
                  </li>
                ))}
                <li data-scenario="template">
                  <button type="button" className="package-open" disabled={busy} onClick={() => open({ kind: "template" })}>
                    <strong>{text.fromTemplate}</strong>
                    <span>{text.fromTemplateNote}</span>
                  </button>
                </li>
              </ul>
            </section>
            <section className="package-list">
              <h3>{text.mine}</h3>
              {kept !== null && kept.length === 0 && <p className="muted package-note">{text.empty}</p>}
              {kept !== null && kept.length > 0 && (
                <ul>
                  {kept.map((one) => (
                    <li key={one.name} data-name={one.name}>
                      <button
                        type="button"
                        className="package-open"
                        disabled={busy}
                        onClick={() => open({ kind: "package", package: one, kept: true })}
                      >
                        <strong>{one.name}</strong>
                        <span>{one.about || (tables && packageLine(one.parts, tables))}</span>
                      </button>
                      <span className="package-actions">
                        <KeptActions
                          name={one.name}
                          copied={copied}
                          busy={busy}
                          onCopy={(name) => void copy(name)}
                          onExport={(name) => void write(name)}
                          onDelete={setDeleting}
                        />
                      </span>
                    </li>
                  ))}
                </ul>
              )}
            </section>
          </div>
        )}

        {opened === null && (
          // What Export wrote: a live region that is always there.
          <div className="mass-result" role="status" aria-live="polite">
            {inList && report !== null && <ExportedNote report={report} busy={busy} onShow={() => void show()} />}
          </div>
        )}
        {error !== null && (
          <div className="banner mass-error" role="alert">
            {error}
          </div>
        )}

        {opened === null && (
          <footer className="modal-foot">
            <span className="mass-foot-note">{deleting !== null ? templateText.confirmDelete(deleting) : ""}</span>
            {deleting !== null ? (
              <>
                <button type="button" className="destroy template-confirm" onClick={() => void remove(deleting)}>
                  {templateText.deleteConfirm}
                </button>
                <button ref={cancel} type="button" className="template-keep" onClick={() => setDeleting(null)}>
                  {recipeText.cancel}
                </button>
              </>
            ) : importing ? (
              <>
                <button
                  type="button"
                  className="primary package-read"
                  disabled={busy || pasted.trim() === ""}
                  onClick={() => void read()}
                >
                  {templateText.read}
                </button>
                <button type="button" className="package-back" disabled={busy} onClick={toList}>
                  {templateText.back}
                </button>
              </>
            ) : (
              <>
                <button
                  type="button"
                  className="package-from-changes"
                  data-tip={text.fromChangesTitle}
                  disabled={busy}
                  onClick={() => void fromChanges()}
                >
                  {text.fromChanges}
                </button>
                <button
                  type="button"
                  className="package-import-open"
                  disabled={busy}
                  onClick={() => {
                    setError(null);
                    setReport(null);
                    setImporting(true);
                  }}
                >
                  {templateText.import}
                </button>
                <button type="button" className="mass-close" disabled={busy} onClick={onClose}>
                  {massEditText.close}
                </button>
              </>
            )}
          </footer>
        )}
      </div>
    </div>,
    document.body,
  );
}
