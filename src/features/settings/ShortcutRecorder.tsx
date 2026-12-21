import { useEffect, useState } from "react";

import { useI18n } from "../../i18n";
import {
  listenToShortcutCapture,
  setShortcutRecorderActive,
} from "../../services/windowService";

interface ShortcutRecorderProps {
  value: string;
  label: string;
  optional?: boolean;
  disabled?: boolean;
  onCommit: (accelerator: string) => void;
}

const MODIFIER_KEYS = new Set([
  "Control",
  "Shift",
  "Alt",
  "Meta",
  "OS",
  "AltGraph",
  "CapsLock",
]);

const NAMED_CODES: Record<string, string> = {
  Space: "Space",
  Tab: "Tab",
  Enter: "Enter",
  Backspace: "Backspace",
  Delete: "Delete",
  Insert: "Insert",
  Home: "Home",
  End: "End",
  PageUp: "PageUp",
  PageDown: "PageDown",
  ArrowUp: "Up",
  ArrowDown: "Down",
  ArrowLeft: "Left",
  ArrowRight: "Right",
};

const NAMED_KEYS: Record<string, string> = {
  " ": "Space",
  Spacebar: "Space",
  Enter: "Enter",
  Tab: "Tab",
  Backspace: "Backspace",
  Delete: "Delete",
  Insert: "Insert",
  Home: "Home",
  End: "End",
  PageUp: "PageUp",
  PageDown: "PageDown",
  ArrowUp: "Up",
  ArrowDown: "Down",
  ArrowLeft: "Left",
  ArrowRight: "Right",
};

/** Translate a KeyboardEvent code (or key/keyCode as fallback) into an accelerator key token. */
function keyToken(code: string, key: string, keyCode: number): string | null {
  if (/^Key[A-Z]$/.test(code)) return code.slice(3);
  if (/^Digit[0-9]$/.test(code)) return code.slice(5);
  if (/^F([1-9]|1[0-9]|2[0-4])$/.test(code)) return code;
  if (NAMED_CODES[code]) return NAMED_CODES[code];
  // Some automation and remote-input paths report an empty code (and a key
  // value mapped to another layout character); fall back to keyCode first,
  // then to the printable key value, so recording still works.
  if (!code) {
    if (keyCode >= 65 && keyCode <= 90) return String.fromCharCode(keyCode);
    if (keyCode >= 48 && keyCode <= 57) return String.fromCharCode(keyCode);
    if (keyCode >= 112 && keyCode <= 135) return `F${keyCode - 111}`;
    if (/^[a-zA-Z]$/.test(key)) return key.toUpperCase();
    if (/^[0-9]$/.test(key)) return key;
    if (/^F([1-9]|1[0-9]|2[0-4])$/.test(key)) return key;
    if (NAMED_KEYS[key]) return NAMED_KEYS[key];
  }
  return null;
}

/**
 * Records a global shortcut. While recording, keystrokes are captured at the
 * window level so they never reach the search box or other controls.
 */
export function ShortcutRecorder({
  value,
  label,
  optional = false,
  disabled = false,
  onCommit,
}: ShortcutRecorderProps) {
  const { t } = useI18n();
  const [recording, setRecording] = useState(false);

  useEffect(() => {
    if (!recording) {
      return;
    }
    // Track held modifiers explicitly. On Windows, Chromium can report a
    // Ctrl+Alt+key press as AltGr and clear ctrlKey/altKey on the final key
    // event; the modifier keydown events still tell us what is held.
    const held = new Set<string>();
    let cancelled = false;
    let unlisten: (() => void) | undefined;
    // Alt+Space is a native system key and does not reach the page, so the
    // backend forwards it as an event while the recorder is active.
    void setShortcutRecorderActive(true);
    void listenToShortcutCapture((accelerator) => {
      if (cancelled || !accelerator) {
        return;
      }
      held.clear();
      setRecording(false);
      onCommit(accelerator);
    }).then((stop) => {
      if (cancelled) {
        stop();
      } else {
        unlisten = stop;
      }
    });
    const handleKeyDown = (event: KeyboardEvent) => {
      if (event.key === "Escape" && !event.ctrlKey && !event.altKey && !event.shiftKey) {
        event.preventDefault();
        event.stopPropagation();
        setRecording(false);
        return;
      }
      if (MODIFIER_KEYS.has(event.key)) {
        held.add(event.key);
        event.preventDefault();
        event.stopPropagation();
        return;
      }
      const token = keyToken(event.code, event.key, event.keyCode);
      event.preventDefault();
      event.stopPropagation();
      if (!token) {
        return;
      }
      if (event.repeat) {
        return;
      }
      const altGraph =
        held.has("AltGraph") ||
        (typeof event.getModifierState === "function" &&
          event.getModifierState("AltGraph"));
      const ctrl = event.ctrlKey || held.has("Control") || altGraph;
      const alt = event.altKey || held.has("Alt") || altGraph;
      const shift = event.shiftKey || held.has("Shift");
      const meta = event.metaKey || held.has("Meta") || held.has("OS");
      const parts: string[] = [];
      if (ctrl) parts.push("Ctrl");
      if (alt) parts.push("Alt");
      if (shift) parts.push("Shift");
      if (meta) parts.push("Super");
      const isFunctionKey = /^F([1-9]|1[0-9]|2[0-4])$/.test(token);
      // Plain typing keys need a modifier; function keys work alone.
      if (parts.length === 0 && !isFunctionKey) {
        held.clear();
        return;
      }
      held.clear();
      parts.push(token);
      setRecording(false);
      onCommit(parts.join("+"));
    };
    const handleKeyUp = (event: KeyboardEvent) => {
      if (MODIFIER_KEYS.has(event.key)) {
        held.delete(event.key);
      }
    };
    const handleBlur = () => held.clear();
    window.addEventListener("keydown", handleKeyDown, true);
    window.addEventListener("keyup", handleKeyUp, true);
    window.addEventListener("blur", handleBlur);
    return () => {
      cancelled = true;
      void setShortcutRecorderActive(false);
      if (unlisten) {
        unlisten();
      }
      window.removeEventListener("keydown", handleKeyDown, true);
      window.removeEventListener("keyup", handleKeyUp, true);
      window.removeEventListener("blur", handleBlur);
    };
  }, [recording, onCommit]);

  useEffect(() => {
    if (disabled) {
      setRecording(false);
    }
  }, [disabled]);

  return (
    <div className="shortcut-field">
      <kbd
        className={`shortcut-value${recording ? " is-recording" : ""}`}
        aria-label={label}
      >
        {recording
          ? t("general.shortcutRecording")
          : value || t("general.shortcutEmpty")}
      </kbd>
      <button
        type="button"
        className={`settings-button${recording ? " is-active" : ""}`}
        disabled={disabled}
        onMouseDown={(event) => event.preventDefault()}
        onClick={() => setRecording((current) => !current)}
      >
        {recording ? t("general.shortcutRecording") : t("general.shortcutRecord")}
      </button>
      {optional && value && (
        <button
          type="button"
          className="settings-link settings-link--danger"
          disabled={disabled}
          onMouseDown={(event) => event.preventDefault()}
          onClick={() => {
            setRecording(false);
            onCommit("");
          }}
        >
          {t("general.shortcutClear")}
        </button>
      )}
    </div>
  );
}
