import { memo } from "react";

import { useI18n } from "../i18n";
import type { IndexStatus } from "../types";
import { SparkleIcon } from "./icons";

function Kbd({ children }: { children: React.ReactNode }) {
  return <kbd className="kbd">{children}</kbd>;
}

/**
 * Quiet idle row. It explains what Lumen can find and the single footer hint.
 * Visual only: keyboard navigation stays active on the results.
 */
export const EmptyState = memo(function EmptyState({
  indexStatus,
}: {
  indexStatus?: IndexStatus;
}) {
  const { t } = useI18n();
  const indexingHint =
    indexStatus?.indexing && indexStatus.phase !== "idle"
      ? `Indexing files${indexStatus.filesIndexed > 0 ? ` · ${indexStatus.filesIndexed.toLocaleString()} items` : "…"}`
      : null;

  return (
    <div className="empty-state flex h-14 items-center justify-between gap-4 px-5">
      <div className="flex min-w-0 items-center gap-2.5">
        <SparkleIcon className="h-[15px] w-[15px] shrink-0 text-[var(--accent)] opacity-90" />
        <div className="flex min-w-0 flex-col gap-[2px]">
          <span className="empty-caption truncate text-[13px] font-medium leading-[16px] tracking-[-0.004em] text-[var(--text-secondary)]">
            Apps, files, folders and the web
          </span>
          {indexingHint && (
            <span className="empty-indexing truncate text-[10.5px] font-medium leading-[13px] text-[var(--text-tertiary)]">
              {indexingHint}
            </span>
          )}
        </div>
      </div>

      <div className="empty-hints flex shrink-0 items-center gap-1.5 text-[11.5px] font-medium text-[var(--text-tertiary)]">
        <Kbd>CTRL + SPACE</Kbd>
        <span>{t("footer.preview")}</span>
      </div>
    </div>
  );
});
