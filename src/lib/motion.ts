import type { Transition } from "framer-motion";

/** Restrained ease-out curve used for opening and result entrances. */
export const EASE_OUT: [number, number, number, number] = [0.22, 1, 0.36, 1];

/** Short ease-in curve used for the closing animation. */
export const EASE_IN: [number, number, number, number] = [0.4, 0, 1, 1];

export const SHELL_OPEN_TRANSITION: Transition = {
  duration: 0.19,
  ease: EASE_OUT,
};

export const SHELL_CLOSE_TRANSITION: Transition = {
  duration: 0.12,
  ease: EASE_IN,
};

/** Shared layout transition for the sliding selection pill. */
export const SELECTION_SPRING: Transition = {
  type: "spring",
  stiffness: 620,
  damping: 44,
  mass: 0.55,
};
