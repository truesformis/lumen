import { useEffect, type RefObject } from "react";

import { isTauriRuntime, resizeWindow } from "../services/windowService";

/**
 * Keeps the native window exactly as tall as the React panel. One animation
 * frame batches layout changes, and the observer stays idle while hidden, so
 * there is no polling and no CPU cost in the background.
 */
export function useWindowAutoResize(
  ref: RefObject<HTMLElement | null>,
  active: boolean,
): void {
  useEffect(() => {
    if (!active || !isTauriRuntime()) {
      return;
    }

    const element = ref.current;
    if (!element) {
      return;
    }

    let frame = 0;
    let lastHeight = 0;

    const sendHeight = () => {
      frame = 0;
      // offsetHeight is the layout height and ignores the opening scale
      // transform, unlike getBoundingClientRect during the entrance animation.
      const nextHeight = Math.ceil(element.offsetHeight);
      if (nextHeight <= 0 || Math.abs(nextHeight - lastHeight) < 1) {
        return;
      }
      lastHeight = nextHeight;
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
  }, [ref, active]);
}
