import { memo, useId, useState } from "react";

import type {
  ResultIconSpec,
  TileIconSpec,
  WebProviderId,
} from "../types";
import { AppGlyphIcon, GitBranchIcon, PlayIcon } from "./icons";

/** 32×32 icon slot used by every result row. */
export const ResultIcon = memo(function ResultIcon({
  spec,
  imageSrc,
  faviconUrl,
}: {
  spec: ResultIconSpec;
  imageSrc?: string | null;
  faviconUrl?: string | null;
}) {
  if (spec.type === "tile" && imageSrc) {
    return (
      <span
        className="result-icon-frame relative z-10 flex h-8 w-8 shrink-0 items-center justify-center"
        aria-hidden="true"
      >
        <img
          src={imageSrc}
          alt=""
          draggable={false}
          className="h-8 w-8 object-contain drop-shadow-[0_2px_4px_rgba(0,0,0,0.22)]"
        />
      </span>
    );
  }

  return (
    <span
      className="result-icon-frame relative z-10 flex h-8 w-8 shrink-0 items-center justify-center"
      aria-hidden="true"
    >
      {spec.type === "tile" && <TileArt spec={spec} />}
      {spec.type === "document" && (
        <DocumentArt accent={spec.accent} accentSoft={spec.accentSoft} />
      )}
      {spec.type === "folder" && <FolderArt />}
      {spec.type === "web" && faviconUrl && (
        <FaviconArt provider={spec.provider} url={faviconUrl} />
      )}
      {spec.type === "web" && !faviconUrl && <WebArt provider={spec.provider} />}
      {spec.type === "command" && <CommandArt name={spec.icon} />}
    </span>
  );
});

function CommandArt({ name }: { name: string }) {
  return (
    <span className="tile-art command-art">
      <svg
        viewBox="0 0 24 24"
        className="h-[18px] w-[18px]"
        fill="none"
        stroke="currentColor"
        strokeWidth="1.9"
        strokeLinecap="round"
        strokeLinejoin="round"
        aria-hidden="true"
      >
        {commandGlyph(name)}
      </svg>
    </span>
  );
}

function commandGlyph(name: string) {
  switch (name) {
    case "power":
      return (
        <>
          <path d="M12 3v9" />
          <path d="M7.5 6.3a8 8 0 1 0 9 0" />
        </>
      );
    case "restart":
      return (
        <>
          <path d="M20 11a8 8 0 1 0-2.3 6.3" />
          <path d="M20 4v7h-7" />
        </>
      );
    case "lock":
      return (
        <>
          <rect x="4" y="11" width="16" height="10" rx="2" />
          <path d="M8 11V8a4 4 0 0 1 8 0v3" />
        </>
      );
    case "moon":
      return <path d="M20 14.5A8.5 8.5 0 0 1 9.5 4a8.5 8.5 0 1 0 10.5 10.5Z" />;
    case "trash":
      return (
        <>
          <path d="M4 7h16" />
          <path d="M9 7V4h6v3" />
          <path d="M6 7l1 13h10l1-13" />
          <path d="M10 11v6M14 11v6" />
        </>
      );
    case "volume":
      return (
        <>
          <path d="M4 9v6h4l5 4V5L8 9H4Z" />
          <path d="M16 9a4 4 0 0 1 0 6" />
          <path d="M18.5 6.5a8 8 0 0 1 0 11" />
        </>
      );
    case "settings":
      return (
        <>
          <circle cx="12" cy="12" r="3" />
          <path d="M12 2v3M12 19v3M4.9 4.9 7 7M17 17l2.1 2.1M2 12h3M19 12h3M4.9 19.1 7 17M17 7l2.1-2.1" />
        </>
      );
    case "window":
      return (
        <>
          <rect x="3" y="4" width="18" height="16" rx="2" />
          <path d="M3 9h18" />
        </>
      );
    case "battery":
      return (
        <>
          <rect x="2" y="7" width="16" height="10" rx="2" />
          <path d="M22 11v2M6 10v4M10 10v4" />
        </>
      );
    case "memory":
      return (
        <>
          <rect x="6" y="6" width="12" height="12" rx="2" />
          <path d="M9 2v4M15 2v4M9 18v4M15 18v4M2 9h4M2 15h4M18 9h4M18 15h4" />
        </>
      );
    case "disk":
      return (
        <>
          <rect x="3" y="5" width="18" height="14" rx="2" />
          <path d="M3 15h18M7 18h.01M11 18h.01" />
        </>
      );
    case "cpu":
      return (
        <>
          <rect x="7" y="7" width="10" height="10" rx="2" />
          <rect x="10" y="10" width="4" height="4" />
          <path d="M9 4v3M15 4v3M9 17v3M15 17v3M4 9h3M4 15h3M17 9h3M17 15h3" />
        </>
      );
    case "extension":
      return (
        <>
          <rect x="4" y="4" width="6" height="6" rx="1" />
          <rect x="14" y="4" width="6" height="6" rx="1" />
          <rect x="4" y="14" width="6" height="6" rx="1" />
          <rect x="14" y="14" width="6" height="6" rx="1" />
        </>
      );
    case "info":
      return (
        <>
          <circle cx="12" cy="12" r="9" />
          <path d="M12 11v6M12 7.5h.01" />
        </>
      );
    default:
      return (
        <>
          <path d="M4 6l6 6-6 6" />
          <path d="M12 18h8" />
        </>
      );
  }
}

function TileArt({ spec }: { spec: TileIconSpec }) {
  return (
    <span
      className="tile-art"
      style={{
        background: `linear-gradient(145deg, ${spec.from} 0%, ${spec.to} 100%)`,
        color: spec.foreground ?? "#ffffff",
      }}
    >
      <AppGlyphIcon name={spec.glyph} className="h-[18px] w-[18px]" />
    </span>
  );
}

function DocumentArt({
  accent,
  accentSoft,
}: {
  accent: string;
  accentSoft: string;
}) {
  return (
    <svg
      viewBox="0 0 32 32"
      className="h-8 w-8 drop-shadow-[0_2px_4px_rgba(0,0,0,0.22)]"
      aria-hidden="true"
    >
      <path
        d="M7.4 2.8h11.2l6.4 6.4v16.9a2.5 2.5 0 0 1-2.5 2.5H9.3a2.5 2.5 0 0 1-2.5-2.5V5.3a2.5 2.5 0 0 1 2.6-2.5Z"
        fill="#fcfcfe"
        stroke="rgba(15, 23, 42, 0.14)"
        strokeWidth="0.7"
      />
      <path
        d="M18.6 2.8v4.7a1.7 1.7 0 0 0 1.7 1.7h4.7"
        fill={accentSoft}
        stroke="rgba(15, 23, 42, 0.12)"
        strokeWidth="0.7"
      />
      <rect x="9.8" y="12.2" width="12" height="2.1" rx="1.05" fill={accent} />
      <rect
        x="9.8"
        y="16.4"
        width="8.6"
        height="1.5"
        rx="0.75"
        fill={accent}
        opacity="0.48"
      />
      <rect
        x="9.8"
        y="19.8"
        width="11.2"
        height="1.5"
        rx="0.75"
        fill={accent}
        opacity="0.32"
      />
      <rect
        x="9.8"
        y="23.2"
        width="7"
        height="1.5"
        rx="0.75"
        fill={accent}
        opacity="0.32"
      />
    </svg>
  );
}

function FolderArt() {
  const rawId = useId();
  const id = `folder-${rawId.replace(/[^a-zA-Z0-9_-]/g, "")}`;

  return (
    <svg
      viewBox="0 0 36 36"
      className="h-[34px] w-[34px] drop-shadow-[0_2px_4px_rgba(0,0,0,0.24)]"
      aria-hidden="true"
    >
      <defs>
        <linearGradient id={`${id}-back`} x1="0" y1="0" x2="0" y2="1">
          <stop offset="0" stopColor="#93d2ff" />
          <stop offset="1" stopColor="#4aa3f6" />
        </linearGradient>
        <linearGradient id={`${id}-front`} x1="0" y1="0" x2="0" y2="1">
          <stop offset="0" stopColor="#78c8ff" />
          <stop offset="1" stopColor="#1e82ea" />
        </linearGradient>
      </defs>
      <path
        d="M3.1 9.3a3.1 3.1 0 0 1 3.1-3.1h7.1c.9 0 1.7.38 2.3 1.06l1.72 2.04h12.4a3.1 3.1 0 0 1 3.1 3.1v3.1H3.1V9.3Z"
        fill={`url(#${id}-back)`}
      />
      <path
        d="M3.1 13.1h29.8v12.8a3.3 3.3 0 0 1-3.3 3.3H6.4a3.3 3.3 0 0 1-3.3-3.3V13.1Z"
        fill={`url(#${id}-front)`}
      />
      <path
        d="M3.8 13.7h28.4"
        stroke="#ffffff"
        strokeOpacity="0.34"
        strokeWidth="1"
        strokeLinecap="round"
      />
    </svg>
  );
}

function FaviconArt({ provider, url }: { provider: WebProviderId; url: string }) {
  const [failed, setFailed] = useState(false);
  if (!failed) {
    return (
      <span className="web-favicon-frame">
        <img
          src={url}
          alt=""
          draggable={false}
          className="web-favicon"
          onError={() => setFailed(true)}
        />
      </span>
    );
  }
  return <WebArt provider={provider} faviconUrl={null} />;
}

function WebArt({
  provider,
  faviconUrl,
}: {
  provider: WebProviderId;
  faviconUrl?: string | null;
}) {
  if (faviconUrl) {
    return <FaviconArt provider={provider} url={faviconUrl} />;
  }
  switch (provider) {
    case "google":
      return (
        <span className="tile-art tile-art--google">
          <span className="google-mark">G</span>
        </span>
      );
    case "youtube":
      return (
        <span className="tile-art tile-art--youtube">
          <PlayIcon className="h-[17px] w-[17px] translate-x-[0.5px]" />
        </span>
      );
    case "wikipedia":
      return (
        <span className="tile-art tile-art--wikipedia">
          <span className="wiki-mark">W</span>
        </span>
      );
    case "github":
      return (
        <span className="tile-art tile-art--github">
          <GitBranchIcon className="h-[18px] w-[18px]" />
        </span>
      );
  }
}
