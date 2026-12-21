import { useCallback, useEffect, useState } from "react";

import type { EffectiveTheme, ThemePreference } from "../types";

const STORAGE_KEY = "lumen.theme";
const CYCLE: ThemePreference[] = ["system", "light", "dark"];

const LABELS: Record<ThemePreference, string> = {
  system: "Follow system",
  light: "Light",
  dark: "Dark",
};

function readPreference(): ThemePreference {
  try {
    const stored = window.localStorage.getItem(STORAGE_KEY);
    if (stored === "system" || stored === "light" || stored === "dark") {
      return stored;
    }
  } catch {
    // localStorage can be unavailable in locked-down webviews.
  }
  return "system";
}

function readSystemTheme(): EffectiveTheme {
  return window.matchMedia("(prefers-color-scheme: dark)").matches ? "dark" : "light";
}

export interface ThemeController {
  preference: ThemePreference;
  effectiveTheme: EffectiveTheme;
  label: string;
  nextLabel: string;
  cycleTheme: () => void;
  setPreference: (next: ThemePreference) => void;
}

/**
 * Follows the Windows app theme by default. The small control in the search
 * bar cycles through System → Light → Dark and persists the override.
 */
export function useTheme(): ThemeController {
  const [preference, setPreferenceState] = useState<ThemePreference>(readPreference);
  const [systemTheme, setSystemTheme] = useState<EffectiveTheme>(readSystemTheme);

  useEffect(() => {
    const media = window.matchMedia("(prefers-color-scheme: dark)");
    const handleChange = (event: MediaQueryListEvent) => {
      setSystemTheme(event.matches ? "dark" : "light");
    };
    media.addEventListener("change", handleChange);
    return () => media.removeEventListener("change", handleChange);
  }, []);

  const effectiveTheme: EffectiveTheme =
    preference === "system" ? systemTheme : preference;

  useEffect(() => {
    const root = document.documentElement;
    root.dataset.theme = effectiveTheme;
    root.style.colorScheme = effectiveTheme;
  }, [effectiveTheme]);

  const setPreference = useCallback((next: ThemePreference) => {
    setPreferenceState(next);
    try {
      window.localStorage.setItem(STORAGE_KEY, next);
    } catch {
      // The theme still changes for this session if storage is blocked.
    }
  }, []);

  const cycleTheme = useCallback(() => {
    setPreference(CYCLE[(CYCLE.indexOf(preference) + 1) % CYCLE.length]);
  }, [preference, setPreference]);

  const nextPreference = CYCLE[(CYCLE.indexOf(preference) + 1) % CYCLE.length];

  return {
    preference,
    effectiveTheme,
    label: LABELS[preference],
    nextLabel: LABELS[nextPreference],
    cycleTheme,
    setPreference,
  };
}
