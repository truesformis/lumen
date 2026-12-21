import type { ActionIconName } from "./actionModel";

interface ActionIconProps {
  name: ActionIconName;
  className?: string;
}

/** Small stroke icons used by the context menu and the action bar. */
export function ActionIcon({ name, className }: ActionIconProps) {
  const common = {
    viewBox: "0 0 24 24",
    className,
    "aria-hidden": true,
    focusable: false as const,
    fill: "none",
    stroke: "currentColor",
    strokeWidth: 1.8,
    strokeLinecap: "round" as const,
    strokeLinejoin: "round" as const,
  };
  switch (name) {
    case "open":
    case "launch":
      return (
        <svg {...common}>
          <path d="M14 4.5h5.5V10" />
          <path d="M19.5 4.5 11 13" />
          <path d="M18 13.5v4.2a1.8 1.8 0 0 1-1.8 1.8H6.3a1.8 1.8 0 0 1-1.8-1.8V7.8A1.8 1.8 0 0 1 6.3 6h4.2" />
        </svg>
      );
    case "openWith":
      return (
        <svg {...common}>
          <rect x="3.5" y="5" width="17" height="13.5" rx="2.2" />
          <path d="M3.5 9h17" />
          <path d="m10 12 2 2-2 2M14 16h2.5" />
        </svg>
      );
    case "reveal":
      return (
        <svg {...common}>
          <path d="M3.5 7.5a2 2 0 0 1 2-2h4l2 2h7a2 2 0 0 1 2 2v7.8a2 2 0 0 1-2 2h-13a2 2 0 0 1-2-2V7.5Z" />
          <path d="M8.5 13.2h7" />
        </svg>
      );
    case "folder":
      return (
        <svg {...common}>
          <path d="M3.5 7.5a2 2 0 0 1 2-2h4l2 2h7a2 2 0 0 1 2 2v7.8a2 2 0 0 1-2 2h-13a2 2 0 0 1-2-2V7.5Z" />
        </svg>
      );
    case "terminal":
      return (
        <svg {...common}>
          <rect x="3" y="4.5" width="18" height="15" rx="2.4" />
          <path d="m7.2 9.4 3 2.8-3 2.8M12.6 15h4.2" />
        </svg>
      );
    case "copy":
      return (
        <svg {...common}>
          <rect x="8.5" y="8.5" width="11" height="11" rx="2" />
          <path d="M15.5 8.5V6.7a2 2 0 0 0-2-2H6.7a2 2 0 0 0-2 2v6.8a2 2 0 0 0 2 2h1.8" />
        </svg>
      );
    case "cut":
      return (
        <svg {...common}>
          <circle cx="6.5" cy="7.2" r="2.3" />
          <circle cx="6.5" cy="16.8" r="2.3" />
          <path d="m8.5 8.2 10.2 8.1M8.5 15.8 18.7 7.7" />
        </svg>
      );
    case "paste":
      return (
        <svg {...common}>
          <rect x="5" y="5.5" width="14" height="15" rx="2.2" />
          <path d="M9 5.5V4.4a1.4 1.4 0 0 1 1.4-1.4h3.2A1.4 1.4 0 0 1 15 4.4v1.1" />
          <path d="M9 11h6M9 15h4.2" />
        </svg>
      );
    case "duplicate":
      return (
        <svg {...common}>
          <rect x="8.5" y="8.5" width="11" height="11" rx="2" />
          <path d="M15.5 8.5V6.7a2 2 0 0 0-2-2H6.7a2 2 0 0 0-2 2v6.8a2 2 0 0 0 2 2h1.8" />
          <path d="M14 12v4M12 14h4" />
        </svg>
      );
    case "rename":
      return (
        <svg {...common}>
          <path d="M4.5 19.5h15" />
          <path d="m6 15.8.6-3.1L15.7 3.6a1.6 1.6 0 0 1 2.3 0l1.4 1.4a1.6 1.6 0 0 1 0 2.3l-9.1 9.1-3.1.6" />
          <path d="m14.5 5.2 3.3 3.3" />
        </svg>
      );
    case "shortcut":
      return (
        <svg {...common}>
          <path d="M13 4.5h6.5V11" />
          <path d="M19.5 4.5 11 13" />
          <path d="M18.5 13.5v4.2a1.8 1.8 0 0 1-1.8 1.8H6.3a1.8 1.8 0 0 1-1.8-1.8V7.3a1.8 1.8 0 0 1 1.8-1.8h4.6" />
        </svg>
      );
    case "compress":
      return (
        <svg {...common}>
          <path d="M5 4.5h14v15H5z" />
          <path d="M10 4.8h2M10 7.6h2M10 10.4h2M10 13.2h2M10 16h2" />
          <path d="M9 19.5h4v-2.2h-2v-1.1h2" />
        </svg>
      );
    case "extract":
      return (
        <svg {...common}>
          <path d="M5 4.5h14v15H5z" />
          <path d="M10 5h2M10 7.8h2M10 10.6h2" />
          <path d="M12 12v5M9.8 14.8 12 17l2.2-2.2" />
        </svg>
      );
    case "copyPath":
      return (
        <svg {...common}>
          <path d="M9.5 7.2 7 9.7a3.4 3.4 0 0 0 0 4.8l1.4 1.4a3.4 3.4 0 0 0 4.8 0l2.3-2.3" />
          <path d="m14.5 16.8 2.5-2.5a3.4 3.4 0 0 0 0-4.8l-1.4-1.4a3.4 3.4 0 0 0-4.8 0L8.5 10.5" />
        </svg>
      );
    case "copyFilename":
      return (
        <svg {...common}>
          <path d="M6.5 3.8h7.2l3.8 3.8v12.6H6.5z" />
          <path d="M13.5 3.9v4h3.9" />
          <path d="M9.2 12.4h5.6M9.2 15.8h4.2" />
        </svg>
      );
    case "properties":
      return (
        <svg {...common}>
          <circle cx="12" cy="12" r="8.5" />
          <path d="M12 11v5.2" />
          <circle cx="12" cy="7.8" r="0.9" fill="currentColor" stroke="none" />
        </svg>
      );
    case "delete":
      return (
        <svg {...common}>
          <path d="M4.8 7h14.4M9.3 7V5.2a1.2 1.2 0 0 1 1.2-1.2h3a1.2 1.2 0 0 1 1.2 1.2V7" />
          <path d="m6.6 7 .8 12a1.8 1.8 0 0 0 1.8 1.6h5.6a1.8 1.8 0 0 0 1.8-1.6l.8-12" />
          <path d="M10.2 11v5.6M13.8 11v5.6" />
        </svg>
      );
    case "deletePermanent":
      return (
        <svg {...common}>
          <path d="M4.8 7h14.4M9.3 7V5.2a1.2 1.2 0 0 1 1.2-1.2h3a1.2 1.2 0 0 1 1.2 1.2V7" />
          <path d="m6.6 7 .8 12a1.8 1.8 0 0 0 1.8 1.6h5.6a1.8 1.8 0 0 0 1.8-1.6l.8-12" />
          <path d="m9.8 10.8 4.4 4.4M14.2 10.8l-4.4 4.4" />
        </svg>
      );
    case "admin":
      return (
        <svg {...common}>
          <path d="M12 3.4 5 6.2v5.4c0 4.2 2.8 7.5 7 8.9 4.2-1.4 7-4.7 7-8.9V6.2L12 3.4Z" />
          <path d="M12 8.4v4.2M12 15.8h.01" />
        </svg>
      );
    case "executable":
      return (
        <svg {...common}>
          <rect x="3.5" y="4.5" width="17" height="15" rx="2.4" />
          <path d="M9 9.5 6.8 12 9 14.5M15 9.5l2.2 2.5-2.2 2.5M13 8.5l-2 7" />
        </svg>
      );
  }
}
