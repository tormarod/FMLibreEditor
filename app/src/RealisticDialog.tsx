// The realistic career mode (see realistic.ts), opened from the settings menu. The dialog has two faces: the rules this
// career is played by, what is not to be seen and what is not to be changed; and the report of what the editor changed
// in the career, to look at or to copy.

import { useEffect, useId, useRef, useState } from "react";
import { createPortal } from "react-dom";
import { describeError, formatDate, formatDateTime, formatNumber } from "./format";
import { strings } from "./i18n";
import { diagnosticsText, massEditText, realisticText as text, recipeText } from "./labels";
import { Fact } from "./ProfileParts";
import { CHANGE_GROUPS, realisticCareer, setRealistic } from "./realistic";
import type { ChangeGroup, Moment, RealisticRules, RealisticView } from "./types";
import { useModal } from "./useModal";

/** The rules of what is shown, in the order they are listed in. */
const SEEN = ["hidePotential", "hideHidden", "ranges", "scoutedOnly"] as const;

const FACES = ["rules", "report"] as const;
type Face = (typeof FACES)[number];

/** How long the button says Copied. */
const COPIED_MS = 2000;

/** Whether only what the scouts know is shown: there is no such rule where their reports are not read. */
const asksScouts = ({ scouts }: RealisticView, { scoutedOnly }: RealisticRules) => scouts !== null && scoutedOnly;

const same = (a: RealisticRules, b: RealisticRules) =>
  a.on === b.on &&
  SEEN.every((rule) => a[rule] === b[rule]) &&
  CHANGE_GROUPS.every((group) => a.closed.includes(group) === b.closed.includes(group));

/** The game's day of a moment, or the time it was where the day was not known. */
const dayOf = (moment: Moment) => (moment.day === null ? formatDateTime(moment.at) : formatDate(moment.day));

interface RealisticDialogProps {
  /** The career's name, for the report that is copied; null while it has none. */
  career: string | null;
  /** Called once other rules were kept: the lists go by them when the game is read again. */
  onSaved: () => void;
  /** Shows the changes themselves. */
  onChanges: () => void;
  onClose: () => void;
}

export function RealisticDialog({ career, onSaved, onChanges, onClose }: RealisticDialogProps) {
  const titleId = useId();
  const aboutId = useId();
  const dialog = useRef<HTMLDivElement>(null);
  const alive = useRef(true);
  const [face, setFace] = useState<Face>("rules");
  const [view, setView] = useState<RealisticView | null>(null);
  const [rules, setRules] = useState<RealisticRules | null>(null);
  const [busy, setBusy] = useState(false);
  const [copied, setCopied] = useState(false);
  const [failure, setFailure] = useState<string | null>(null);

  useModal(dialog, !busy, onClose);

  // Focus comes to the dialog, and goes back to what had it once it closes.
  useEffect(() => {
    alive.current = true;
    const before = document.activeElement;
    dialog.current?.focus();
    realisticCareer().then(
      (read) => {
        if (alive.current) {
          setView(read);
          setRules(read.rules);
        }
      },
      (e) => alive.current && setFailure(describeError(e)),
    );
    return () => {
      alive.current = false;
      if (before instanceof HTMLElement && before.isConnected) {
        before.focus();
      }
    };
  }, []);

  useEffect(() => {
    if (copied) {
      const timer = window.setTimeout(() => setCopied(false), COPIED_MS);
      return () => window.clearTimeout(timer);
    }
  }, [copied]);

  const save = async () => {
    if (busy || rules === null) {
      return;
    }
    setBusy(true);
    setFailure(null);
    try {
      await setRealistic(rules);
      onSaved();
    } catch (e) {
      if (alive.current) {
        setFailure(describeError(e));
        setBusy(false);
      }
    }
  };

  const copy = async () => {
    if (view === null) {
      return;
    }
    setFailure(null);
    try {
      await navigator.clipboard.writeText(reportText(view, career));
      setCopied(true);
    } catch (e) {
      setFailure(diagnosticsText.failed(describeError(e)));
    }
  };

  const unchanged = view === null || rules === null || same(view.rules, rules);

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
        className="modal move-dialog realistic-dialog"
        data-face={face}
        role="dialog"
        aria-modal="true"
        aria-labelledby={titleId}
        aria-describedby={aboutId}
        aria-busy={busy || undefined}
        tabIndex={-1}
      >
        <header className="modal-head realistic-head">
          <div>
            <h2 id={titleId}>{text.title}</h2>
            <p id={aboutId} className="mass-scope-note">
              {text.about}
            </p>
          </div>
          <div className="scout-segmented" role="group" aria-label={text.title}>
            {FACES.map((one) => (
              <button key={one} type="button" data-face={one} aria-pressed={face === one} onClick={() => setFace(one)}>
                {text.faces[one]}
              </button>
            ))}
          </div>
        </header>

        <div className="modal-body">
          {view !== null &&
            rules !== null &&
            (face === "rules" ? (
              <Rules view={view} rules={rules} busy={busy} onRules={setRules} />
            ) : (
              <Report view={view} />
            ))}
        </div>

        {failure !== null && (
          <div className="banner move-error" role="alert">
            {failure}
          </div>
        )}

        <footer className="modal-foot">
          <span className="move-foot-note" />
          {face === "rules" ? (
            <>
              <button
                type="button"
                className="primary realistic-save"
                disabled={busy || unchanged || !view?.kept}
                onClick={() => void save()}
              >
                {strings.changes.saveTemplateButton}
              </button>
              <button type="button" disabled={busy} onClick={onClose}>
                {unchanged ? massEditText.close : recipeText.cancel}
              </button>
            </>
          ) : (
            <>
              <button type="button" className="realistic-copy" disabled={view === null} onClick={() => void copy()}>
                {copied ? diagnosticsText.copied : text.report.copy}
              </button>
              <button type="button" className="realistic-changes" onClick={onChanges}>
                {text.report.open}
              </button>
              <button type="button" onClick={onClose}>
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

interface RulesProps {
  view: RealisticView;
  rules: RealisticRules;
  busy: boolean;
  onRules: (rules: RealisticRules) => void;
}

/** The box that switches the mode on, and the rules under it, which wait while it is off. */
function Rules({ view, rules, busy, onRules }: RulesProps) {
  const seeId = useId();
  const changeId = useId();
  const noteId = useId();
  const { scouts, kept } = view;
  const scouted = asksScouts(view, rules);
  const change = (group: ChangeGroup, open: boolean) =>
    onRules({ ...rules, closed: CHANGE_GROUPS.filter((one) => (one === group ? !open : rules.closed.includes(one))) });
  return (
    <>
      {!kept && <p className="muted package-note">{describeError({ code: "career.none", params: {}, message: "" })}</p>}
      <label className="freeze-toggle realistic-on">
        <input
          type="checkbox"
          checked={rules.on}
          disabled={busy || !kept}
          onChange={(event) => onRules({ ...rules, on: event.currentTarget.checked })}
        />
        {text.on}
      </label>
      <fieldset className="realistic-rules" disabled={busy || !rules.on} aria-labelledby={seeId}>
        <h3 id={seeId}>{text.see}</h3>
        {SEEN.filter((rule) => rule !== "scoutedOnly" || scouts !== null).map((rule) => (
          <label key={rule} className="freeze-toggle" data-rule={rule}>
            <input
              type="checkbox"
              checked={rules[rule]}
              onChange={(event) => onRules({ ...rules, [rule]: event.currentTarget.checked })}
            />
            <span>
              {text.rules[rule]}
              {rule === "scoutedOnly" && scouts !== null && (
                <span className="realistic-hint">{text.scouted(scouts)}</span>
              )}
            </span>
          </label>
        ))}
      </fieldset>
      <fieldset
        className="realistic-rules"
        disabled={busy || !rules.on}
        aria-labelledby={changeId}
        aria-describedby={noteId}
      >
        <h3 id={changeId}>{text.change}</h3>
        <div className="realistic-groups">
          {CHANGE_GROUPS.map((group) => {
            // Abilities are closed, too, while only what the scouts know is shown.
            const forced = group === "abilities" && scouted;
            return (
              <label
                key={group}
                className="freeze-toggle"
                data-group={group}
                data-tip={forced ? text.forced : undefined}
              >
                <input
                  type="checkbox"
                  checked={!forced && !rules.closed.includes(group)}
                  disabled={forced}
                  onChange={(event) => change(group, event.currentTarget.checked)}
                />
                {text.groups[group]}
              </label>
            );
          })}
        </div>
        <p id={noteId} className="name-hint">
          {text.note}
        </p>
      </fieldset>
    </>
  );
}

/** What each fact of the report's head is, in the order they are said in. */
function factsOf(view: RealisticView): [label: string, value: string][] {
  const { rules, since, loosened, lastLoosened, runs, held } = view;
  const say = text.report;
  const on = rules.on ? (since === null ? text.state.on : say.since(dayOf(since))) : text.state.off;
  return [
    [text.title, on],
    [say.loosened, lastLoosened === null ? "0" : `${formatNumber(loosened)} · ${dayOf(lastLoosened)}`],
    [say.runs, formatNumber(runs)],
    [say.held, formatNumber(held)],
  ];
}

/** What the editor changed of every group, those it changed nothing of among them. */
function rowsOf(view: RealisticView) {
  return CHANGE_GROUPS.map((group) => {
    const found = view.groups.find((one) => one.group === group);
    const { changes = 0, undone = 0, subjects = 0, cleared = 0 } = found ?? {};
    return { group, changes: changes + cleared, undone, subjects, cleared };
  });
}

/** What the editor changed in the career: when the mode was switched on, and what was changed, group by group. */
function Report({ view }: { view: RealisticView }) {
  const facts = factsOf(view);
  const rows = rowsOf(view);
  const cleared = rows.reduce((sum, row) => sum + row.cleared, 0);
  const columns = text.report.columns;
  return (
    <>
      <div className="profile-split">
        {[facts.slice(0, 2), facts.slice(2)].map((half, at) => (
          <dl key={at} className="stats">
            {half.map(([label, value]) => (
              <Fact key={label} label={label}>
                {value}
              </Fact>
            ))}
          </dl>
        ))}
      </div>
      <table className="grid mass-grid realistic-report">
        <thead>
          <tr>
            <th>{columns.group}</th>
            <th className="num">{columns.changes}</th>
            <th className="num">{columns.undone}</th>
            <th className="num">{columns.subjects}</th>
          </tr>
        </thead>
        <tbody>
          {rows.map(({ group, changes, undone, subjects }) => (
            <tr key={group} data-group={group} className={changes + undone === 0 ? "muted" : undefined}>
              <td>{text.groups[group]}</td>
              <td className="num">{formatNumber(changes)}</td>
              <td className="num">{formatNumber(undone)}</td>
              <td className="num">{formatNumber(subjects)}</td>
            </tr>
          ))}
        </tbody>
      </table>
      {cleared > 0 && <p className="name-hint">{text.report.cleared(cleared)}</p>}
    </>
  );
}

/** The report as text, to paste where the career is shown: its rules first, then what was changed. */
function reportText(view: RealisticView, career: string | null): string {
  const { rules } = view;
  const say = text.report;
  const scouted = asksScouts(view, rules);
  const seen = SEEN.filter((rule) => (rule === "scoutedOnly" ? scouted : rules[rule]));
  const closed = CHANGE_GROUPS.filter((group) => rules.closed.includes(group) || (group === "abilities" && scouted));
  const lines = [
    [text.title, career].filter(Boolean).join(" · "),
    ...factsOf(view).map(([label, value]) => `${label}: ${value}`),
    ...(rules.on
      ? [
          ...seen.map((rule) => `✓ ${text.rules[rule]}`),
          ...closed.map((group) => `✓ ${say.closed}: ${text.groups[group]}`),
        ]
      : []),
    "",
    `${say.columns.group} · ${say.columns.changes} / ${say.columns.undone} / ${say.columns.subjects}`,
    ...rowsOf(view).map(
      ({ group, changes, undone, subjects }) =>
        `${text.groups[group]}: ${[changes, undone, subjects].map((count) => formatNumber(count)).join(" / ")}`,
    ),
    "FMLibreEditor",
  ];
  return lines.join("\n");
}
