// What the lists of things the user keeps to share (templates and packages) offer for each: Copy, Export and the cross
// that deletes it; and the note of what an export wrote.

import { useEffect, useState } from "react";
import { exportText, templateText as text } from "./labels";
import type { ExportReport } from "./types";

/** How long Copy says Copied. */
const COPIED_MS = 2_000;

/** The name of what was copied last, for as long as its button says so. */
export function useCopied(): [string | null, (name: string) => void] {
  const [copied, setCopied] = useState<string | null>(null);
  useEffect(() => {
    if (copied === null) {
      return;
    }
    const timer = window.setTimeout(() => setCopied(null), COPIED_MS);
    return () => window.clearTimeout(timer);
  }, [copied]);
  return [copied, setCopied];
}

interface KeptActionsProps {
  name: string;
  /** The name of what was copied a moment ago. */
  copied: string | null;
  busy: boolean;
  onCopy: (name: string) => void;
  onExport: (name: string) => void;
  /** Called to ask whether to delete it. */
  onDelete: (name: string) => void;
}

export function KeptActions({ name, copied, busy, onCopy, onExport, onDelete }: KeptActionsProps) {
  return (
    <>
      <button type="button" className="link-button template-copy" disabled={busy} onClick={() => onCopy(name)}>
        {copied === name ? text.copied : text.copy}
      </button>
      <button type="button" className="link-button template-export" disabled={busy} onClick={() => onExport(name)}>
        {exportText.export}
      </button>
      <button
        type="button"
        className="icon-button template-delete"
        aria-label={text.delete(name)}
        disabled={busy}
        onClick={() => onDelete(name)}
      >
        <svg viewBox="0 0 20 20" aria-hidden="true">
          <path d="m5 5 10 10M15 5 5 15" />
        </svg>
      </button>
    </>
  );
}

/** What an export wrote and where, with the button that shows the file in its folder. */
export function ExportedNote({ report, busy, onShow }: { report: ExportReport; busy: boolean; onShow: () => void }) {
  return (
    <>
      <p>{text.exported(report.file)}</p>
      <p className="export-folder">{exportText.folder(report.folder)}</p>
      <button type="button" data-tip={exportText.showTitle} disabled={busy} onClick={onShow}>
        {exportText.show}
      </button>
    </>
  );
}
