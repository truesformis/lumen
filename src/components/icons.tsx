import type { AppGlyph } from "../types";

interface IconProps {
  className?: string;
}

const stroke = {
  fill: "none",
  stroke: "currentColor",
  strokeWidth: 1.9,
  strokeLinecap: "round" as const,
  strokeLinejoin: "round" as const,
};

function Svg({
  className,
  children,
  strokeWidth,
}: IconProps & { children: React.ReactNode; strokeWidth?: number }) {
  return (
    <svg
      viewBox="0 0 24 24"
      className={className}
      aria-hidden="true"
      focusable="false"
      {...stroke}
      strokeWidth={strokeWidth ?? stroke.strokeWidth}
    >
      {children}
    </svg>
  );
}

export function SearchIcon({ className }: IconProps) {
  return (
    <Svg className={className} strokeWidth={2.1}>
      <circle cx="10.8" cy="10.8" r="6.6" />
      <path d="m15.75 15.75 4.5 4.5" />
    </Svg>
  );
}

export function CloseIcon({ className }: IconProps) {
  return (
    <Svg className={className} strokeWidth={2.4}>
      <path d="M6.5 6.5 17.5 17.5M17.5 6.5 6.5 17.5" />
    </Svg>
  );
}

export function SparkleIcon({ className }: IconProps) {
  return (
    <svg
      viewBox="0 0 24 24"
      className={className}
      aria-hidden="true"
      focusable="false"
      fill="currentColor"
    >
      <path d="M11 3.2c.45 4.9 3.45 7.9 8.35 8.35v1.1c-4.9.45-7.9 3.45-8.35 8.35h-1.1c-.45-4.9-3.45-7.9-8.35-8.35v-1.1c4.9-.45 7.9-3.45 8.35-8.35h1.1Z" />
      <path d="M18.8 3.1c.15 1.75 1.2 2.8 2.95 2.95v.6c-1.75.15-2.8 1.2-2.95 2.95h-.6C18.05 7.85 17 6.8 15.25 6.65v-.6c1.75-.15 2.8-1.2 2.95-2.95h.6Z" />
    </svg>
  );
}

export function SystemThemeIcon({ className }: IconProps) {
  return (
    <Svg className={className}>
      <circle cx="12" cy="12" r="8.2" />
      <path d="M12 3.8a8.2 8.2 0 0 1 0 16.4Z" fill="currentColor" stroke="none" />
    </Svg>
  );
}

export function SunIcon({ className }: IconProps) {
  return (
    <Svg className={className}>
      <circle cx="12" cy="12" r="4" />
      <path d="M12 2.8v2.1M12 19.1v2.1M2.8 12h2.1M19.1 12h2.1M5.5 5.5l1.5 1.5M17 17l1.5 1.5M18.5 5.5 17 7M7 17l-1.5 1.5" />
    </Svg>
  );
}

export function MoonIcon({ className }: IconProps) {
  return (
    <Svg className={className}>
      <path d="M20.4 14.4A8.7 8.7 0 0 1 9.6 3.6a8.7 8.7 0 1 0 10.8 10.8Z" />
    </Svg>
  );
}

export function InfoIcon({ className }: IconProps) {
  return (
    <Svg className={className}>
      <circle cx="12" cy="12" r="8.6" />
      <path d="M12 11v5" />
      <circle cx="12" cy="7.9" r="0.9" fill="currentColor" stroke="none" />
    </Svg>
  );
}

export function AlertIcon({ className }: IconProps) {
  return (
    <Svg className={className}>
      <path d="M12 3.8 21 19.4H3L12 3.8Z" />
      <path d="M12 9.7v4.4" />
      <circle cx="12" cy="16.6" r="0.9" fill="currentColor" stroke="none" />
    </Svg>
  );
}

export function GitBranchIcon({ className }: IconProps) {
  return (
    <Svg className={className} strokeWidth={2.1}>
      <circle cx="6.8" cy="5.8" r="2.1" />
      <circle cx="6.8" cy="18.2" r="2.1" />
      <circle cx="17.2" cy="8.2" r="2.1" />
      <path d="M6.8 7.9v8.2M17.2 10.3c0 3.3-4.2 3.2-8.4 4.3" />
    </Svg>
  );
}

export function PlayIcon({ className }: IconProps) {
  return (
    <svg
      viewBox="0 0 24 24"
      className={className}
      aria-hidden="true"
      focusable="false"
      fill="currentColor"
    >
      <path d="M8.2 5.9c0-.85.93-1.37 1.66-.93l9.1 5.6c.7.43.7 1.45 0 1.88l-9.1 5.6c-.73.44-1.66-.08-1.66-.93V5.9Z" />
    </svg>
  );
}

export function AppGlyphIcon({ name, className }: IconProps & { name: AppGlyph }) {
  switch (name) {
    case "notepad":
      return (
        <Svg className={className} strokeWidth={1.8}>
          <path d="M6.8 3.4h7.3l4 4v13.2H6.8V3.4Z" />
          <path d="M14.1 3.4v4h4" />
          <path d="M9.5 11.6h5.4M9.5 15h5.4M9.5 18.4h3.4" />
        </Svg>
      );
    case "calculator":
      return (
        <Svg className={className} strokeWidth={1.8}>
          <rect x="5.3" y="3.3" width="13.4" height="17.4" rx="2.8" />
          <path d="M8.4 7.6h7.2" />
          <circle cx="8.7" cy="12" r="0.95" fill="currentColor" stroke="none" />
          <circle cx="12" cy="12" r="0.95" fill="currentColor" stroke="none" />
          <circle cx="15.3" cy="12" r="0.95" fill="currentColor" stroke="none" />
          <circle cx="8.7" cy="15.8" r="0.95" fill="currentColor" stroke="none" />
          <circle cx="12" cy="15.8" r="0.95" fill="currentColor" stroke="none" />
          <circle cx="15.3" cy="15.8" r="0.95" fill="currentColor" stroke="none" />
        </Svg>
      );
    case "folder":
      return (
        <Svg className={className} strokeWidth={1.8}>
          <path d="M3.3 7.6a2 2 0 0 1 2-2h4.2l2 2.2h7.2a2 2 0 0 1 2 2v8.2a2 2 0 0 1-2 2H5.3a2 2 0 0 1-2-2V7.6Z" />
        </Svg>
      );
    case "gear":
      return (
        <Svg className={className} strokeWidth={1.65}>
          <circle cx="12" cy="12" r="3.1" />
          <path d="M19.1 14.6a1.6 1.6 0 0 0 .32 1.77l.06.06a1.95 1.95 0 1 1-2.76 2.76l-.06-.06a1.6 1.6 0 0 0-1.77-.32 1.6 1.6 0 0 0-.97 1.47v.17a1.95 1.95 0 1 1-3.9 0v-.09a1.6 1.6 0 0 0-1.05-1.47 1.6 1.6 0 0 0-1.77.32l-.06.06a1.95 1.95 0 1 1-2.76-2.76l.06-.06a1.6 1.6 0 0 0 .32-1.77 1.6 1.6 0 0 0-1.47-.97H3.1a1.95 1.95 0 1 1 0-3.9h.09a1.6 1.6 0 0 0 1.47-1.05 1.6 1.6 0 0 0-.32-1.77l-.06-.06a1.95 1.95 0 1 1 2.76-2.76l.06.06a1.6 1.6 0 0 0 1.77.32h.08a1.6 1.6 0 0 0 .97-1.47V3.1a1.95 1.95 0 1 1 3.9 0v.09a1.6 1.6 0 0 0 .97 1.47 1.6 1.6 0 0 0 1.77-.32l.06-.06a1.95 1.95 0 1 1 2.76 2.76l-.06.06a1.6 1.6 0 0 0-.32 1.77v.08a1.6 1.6 0 0 0 1.47.97h.17a1.95 1.95 0 1 1 0 3.9h-.09a1.6 1.6 0 0 0-1.47.97Z" />
        </Svg>
      );
    case "terminal":
      return (
        <Svg className={className} strokeWidth={2.1}>
          <path d="m4.8 7.8 4.1 4.2-4.1 4.2" />
          <path d="M11.4 16.2h7.8" />
        </Svg>
      );
    case "palette":
      return (
        <Svg className={className} strokeWidth={1.8}>
          <path d="M12 3.4a8.6 8.6 0 1 0 0 17.2c1.25 0 2-.82 2-1.9 0-.82-.42-1.35-.42-2.1 0-.96.8-1.68 1.85-1.68h1.55a3.68 3.68 0 0 0 3.68-3.7c0-4.2-3.72-7.82-8.66-7.82Z" />
          <circle cx="7.8" cy="11.2" r="0.95" fill="currentColor" stroke="none" />
          <circle cx="10.2" cy="7.6" r="0.95" fill="currentColor" stroke="none" />
          <circle cx="14.2" cy="7.3" r="0.95" fill="currentColor" stroke="none" />
          <circle cx="16.9" cy="10.1" r="0.95" fill="currentColor" stroke="none" />
        </Svg>
      );
    case "scissors":
      return (
        <Svg className={className} strokeWidth={1.9}>
          <circle cx="6.1" cy="7.1" r="2.4" />
          <circle cx="6.1" cy="16.9" r="2.4" />
          <path d="M8.1 8.2 18.9 16.4M8.1 15.8 18.9 7.6" />
        </Svg>
      );
    case "pulse":
      return (
        <Svg className={className} strokeWidth={2.15}>
          <path d="M3 12h3.9l2.25-5.5 4.15 11 2.35-5.5H21" />
        </Svg>
      );
    case "bag":
      return (
        <Svg className={className} strokeWidth={1.85}>
          <path d="M5.8 8.4h12.4l1.1 11.7H4.7L5.8 8.4Z" />
          <path d="M9 8.6V7.1a3 3 0 0 1 6 0v1.5" />
        </Svg>
      );
    case "sliders":
      return (
        <Svg className={className} strokeWidth={1.9}>
          <path d="M8 3.6v5.6M8 14.2v6.2M16 3.6v2.6M16 11.2v9.2" />
          <circle cx="8" cy="11.8" r="2.3" />
          <circle cx="16" cy="8.8" r="2.3" />
        </Svg>
      );
    case "photos":
      return (
        <Svg className={className} strokeWidth={1.8}>
          <rect x="3.3" y="4.8" width="17.4" height="14.4" rx="2.7" />
          <circle cx="8.5" cy="9.8" r="1.5" />
          <path d="m4.6 16.7 4.4-3.8 3.3 2.9 2.4-2 4.7 4" />
        </Svg>
      );
  }
}

export function ClipboardIcon({ className }: IconProps) {
  return (
    <Svg className={className} strokeWidth={1.75}>
      <rect x="5.2" y="4.6" width="13.6" height="16.2" rx="2.6" />
      <path d="M9 4.9V4.2a1.2 1.2 0 0 1 1.2-1.2h3.6A1.2 1.2 0 0 1 15 4.2v.7" />
      <path d="M8.8 10.4h6.4M8.8 14h6.4M8.8 17.4h3.8" />
    </Svg>
  );
}

export function PinIcon({ className, filled = false }: IconProps & { filled?: boolean }) {
  return (
    <Svg className={className} strokeWidth={1.8}>
      <path
        d="M9.2 3.8h5.6l-.7 4.6 3 3.2v1.6h-4.7V20l-.4 1-.4-1v-6.8H6.9v-1.6l3-3.2-.7-4.6Z"
        fill={filled ? "currentColor" : "none"}
      />
    </Svg>
  );
}

export function TrashIcon({ className }: IconProps) {
  return (
    <Svg className={className} strokeWidth={1.8}>
      <path d="M4.8 7h14.4M9.4 7V4.9h5.2V7M6.6 7l.8 12.3a1.4 1.4 0 0 0 1.4 1.3h6.4a1.4 1.4 0 0 0 1.4-1.3L17.4 7" />
      <path d="M10.2 10.8v5.8M13.8 10.8v5.8" />
    </Svg>
  );
}

export function CopyIcon({ className }: IconProps) {
  return (
    <Svg className={className} strokeWidth={1.8}>
      <rect x="8.6" y="8.6" width="11" height="11.4" rx="2.4" />
      <path d="M15.4 8.6V6.6a2.2 2.2 0 0 0-2.2-2.2H6.6a2.2 2.2 0 0 0-2.2 2.2v6.6a2.2 2.2 0 0 0 2.2 2.2h2" />
    </Svg>
  );
}

export function GlobeIcon({ className }: IconProps) {
  return (
    <Svg className={className} strokeWidth={1.75}>
      <circle cx="12" cy="12" r="8.4" />
      <path d="M3.8 12h16.4M12 3.6c2.3 2.3 3.4 5.1 3.4 8.4s-1.1 6.1-3.4 8.4c-2.3-2.3-3.4-5.1-3.4-8.4s1.1-6.1 3.4-8.4Z" />
    </Svg>
  );
}

export function RefreshIcon({ className }: IconProps) {
  return (
    <Svg className={className} strokeWidth={1.9}>
      <path d="M19.4 12a7.4 7.4 0 1 1-2.2-5.3" />
      <path d="M19.6 4.4v4.2h-4.2" />
    </Svg>
  );
}

export function CheckIcon({ className }: IconProps) {
  return (
    <Svg className={className} strokeWidth={2.2}>
      <path d="m5 12.6 4.4 4.4L19 7.2" />
    </Svg>
  );
}

export function ArrowRightIcon({ className }: IconProps) {
  return (
    <Svg className={className} strokeWidth={2.1}>
      <path d="M4.8 12h14.2M13.2 6.2 19 12l-5.8 5.8" />
    </Svg>
  );
}
