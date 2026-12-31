// The box something another user shared is pasted into, or read into from a file: a template or a package. Nothing is
// read out of it here; the dialog around it has the button for that.

import { useRef } from "react";
import { templateText as text } from "./labels";

interface ImportBoxProps {
  /** What the box says while it is empty. */
  placeholder: string;
  value: string;
  busy: boolean;
  onChange: (value: string) => void;
  /** Reads a file that was chosen, whose contents then go into the box. */
  onFile: (file: File) => Promise<void>;
}

export function ImportBox({ placeholder, value, busy, onChange, onFile }: ImportBoxProps) {
  const file = useRef<HTMLInputElement>(null);
  return (
    <div className="template-import">
      <textarea
        name="text"
        rows={10}
        placeholder={placeholder}
        aria-label={placeholder}
        spellCheck={false}
        value={value}
        disabled={busy}
        onChange={(e) => onChange(e.currentTarget.value)}
      />
      <input
        ref={file}
        type="file"
        accept=".json,application/json"
        hidden
        onChange={(e) => {
          const input = e.currentTarget;
          const chosen = input.files?.[0];
          if (chosen) {
            // The same file can be chosen again, say once it was mended.
            void onFile(chosen).finally(() => (input.value = ""));
          }
        }}
      />
      <button type="button" className="template-file" disabled={busy} onClick={() => file.current?.click()}>
        {text.chooseFile}
      </button>
    </div>
  );
}
