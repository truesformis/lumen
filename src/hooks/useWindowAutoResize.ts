import { useEffect, useRef, type RefObject } from "react";

import { isTauriRuntime, resizeWindow } from "../services/windowService";

/** Keep in sync with `MIN_HEIGHT` and `MAX_HEIGHT` in window/mod.rs. */
const MIN_HEIGHT = 64;
const MAX_HEIGHT = 760;

/**
 * Keeps the native window exactly as tall as the React panel. Layout changes
 * are batched in one animation frame and identical heights are never sent to
 * the backend. While `suspended` is true (search debounce timer or an
 * in-flight search) the observer stays idle; when it becomes false the final
 * layout is measured once and applied with a single resize call.
 */
export function useWindowAutoResize(
  ref: RefObject<HTMLElement | null>,
  active: boolean,
  suspended: boolean,
): void {
  const lastHeightRef = useRef(0);

  // A hidden window is reset to the idle height by the backend, so the next
  // open must send its height again even when it matches the previous layout.
  useEffect(() => {
    if (!active) {
      lastHeightRef.current = 0;
    }
  }, [active]);

  useEffect(() => {
    if (!active || !isTauriRuntime() || suspended) {
      return;
    }

    const element = ref.current;
    if (!element) {
      return;
    }

    let frame = 0;

    const sendHeight = () => {
      frame = 0;
      // offsetHeight is the layout height and ignores the opening scale
      // transform, unlike getBoundingClientRect during the entrance animation.
      const raw = Math.ceil(element.offsetHeight);
      if (raw <= 0) {
        return;
      }
      const nextHeight = Math.min(MAX_HEIGHT, Math.max(MIN_HEIGHT, raw));
      if (nextHeight === lastHeightRef.current) {
        return;
      }
      lastHeightRef.current = nextHeight;
      void resizeWindow(nextHeight);
    };

    const schedule = () => {
      if (frame === 0) {
        frame = window.requestAnimationFrame(sendHeight);
      }
    };

    const observer = new ResizeObserver(schedule);
    observer.observe(element);
    schedule();

    return () => {
      if (frame !== 0) {
        window.cancelAnimationFrame(frame);
      }
      observer.disconnect();
    };
  }, [ref, active, suspended]);
}
