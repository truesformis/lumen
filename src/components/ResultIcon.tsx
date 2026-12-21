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
    </span>
  );
});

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
