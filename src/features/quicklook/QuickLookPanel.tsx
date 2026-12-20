import { motion } from "framer-motion";

import { CloseIcon } from "../../components/icons";
import { EASE_OUT } from "../../lib/motion";
import type { DisplayResult } from "../../types";
import { joinMeta, previewSummary } from "./format";
import { AudioPreview } from "./previews/AudioPreview";
import { DocxPreview } from "./previews/DocxPreview";
import { FolderPreview } from "./previews/FolderPreview";
import { ImagePreview } from "./previews/ImagePreview";
import { PdfPreview } from "./previews/PdfPreview";
import { TextPreview } from "./previews/TextPreview";
import { UnsupportedPreview } from "./previews/UnsupportedPreview";
import { VideoPreview } from "./previews/VideoPreview";
import { QuickLookErrorState, QuickLookLoading } from "./QuickLookStates";
import type { QuickLookState } from "./useQuickLook";

interface QuickLookPanelProps {
  state: QuickLookState;
  onClose: () => void;
  onOpen: (target: DisplayResult) => void;
  onReveal: (target: DisplayResult) => void;
}

/**
 * Inline Quick Look surface. It expands below the result list while the search
 * bar and action bar stay in place, preserving Lumen's Spotlight-like flow.
 */
export function QuickLookPanel({
  state,
  onClose,
  onOpen,
  onReveal,
}: QuickLookPanelProps) {
  const { target } = state;
  const preview = state.status === "ready" ? state.preview : null;
  const title = preview?.name ?? target.title;
  const meta = preview
    ? previewSummary(preview)
    : joinMeta([
        target.meta,
        state.status === "error" ? "Preview unavailable" : "Preparing preview…",
      ]);

  let body;
  if (state.status === "loading") {
    body = <QuickLookLoading target={target} />;
  } else if (state.status === "error") {
    body = (
      <QuickLookErrorState
        target={target}
        error={state.error}
        onOpen={onOpen}
        onReveal={onReveal}
      />
    );
  } else {
    const { data } = state.preview;
    switch (data.type) {
      case "image":
        body = <ImagePreview preview={state.preview} data={data} />;
        break;
      case "pdf":
        body = <PdfPreview preview={state.preview} data={data} />;
        break;
      case "video":
        body = <VideoPreview preview={state.preview} data={data} />;
        break;
      case "audio":
        body = <AudioPreview preview={state.preview} data={data} />;
        break;
      case "text":
        body = <TextPreview preview={state.preview} data={data} />;
        break;
      case "docx":
        body = <DocxPreview preview={state.preview} data={data} />;
        break;
      case "folder":
        body = <FolderPreview preview={state.preview} data={data} />;
        break;
      case "unsupported":
        body = (
          <UnsupportedPreview
            preview={state.preview}
            target={target}
            onOpen={onOpen}
            onReveal={onReveal}
          />
        );
        break;
    }
  }

  const bodyKey =
    state.status === "ready"
      ? `ready:${state.preview.path}`
      : `${state.status}:${target.id}:${state.status === "error" ? state.error.code : ""}`;

  return (
    <section
      className="quicklook-panel"
      aria-label={`Quick Look preview of ${title}`}
    >
      <div className="quicklook-header">
        <div className="min-w-0 flex-1">
          <div
            className="quicklook-title"
            title={preview?.path ?? target.realPath ?? target.title}
          >
            {title}
          </div>
          <div className="quicklook-meta" title={meta}>
            {meta}
          </div>
        </div>
        <button
          type="button"
          tabIndex={-1}
          className="quicklook-close"
          aria-label="Close preview"
          title="Close preview (Esc)"
          onMouseDown={(event) => event.preventDefault()}
          onClick={onClose}
        >
          <CloseIcon className="h-[11px] w-[11px]" />
        </button>
      </div>
      <motion.div
        key={bodyKey}
        initial={{ opacity: 0 }}
        animate={{ opacity: 1 }}
        transition={{ duration: 0.14, ease: EASE_OUT }}
      >
        {body}
      </motion.div>
    </section>
  );
}
