import { ResultIcon } from "../../../components/ResultIcon";
import { iconForEntry } from "../../../lib/fileIcons";
import type { QuickLookFolderData, QuickLookPreview } from "../../../types";
import { formatBytes, formatDate } from "../format";

export function FolderPreview({
  preview,
  data,
}: {
  preview: QuickLookPreview;
  data: QuickLookFolderData;
}) {
  const hasNestedTotals =
    data.totalFiles !== data.fileCount ||
    data.totalFolders !== data.folderCount;

  return (
    <div className="ql-stage ql-folder-stage">
      <div className="ql-folder">
        <div className="ql-folder-path" title={preview.path}>
          {preview.path}
        </div>
        <div className="ql-chips ql-folder-chips">
          <span className="ql-chip">
            {data.fileCount} {data.fileCount === 1 ? "file" : "files"}
          </span>
          <span className="ql-chip">
            {data.folderCount}{" "}
            {data.folderCount === 1 ? "subfolder" : "subfolders"}
          </span>
          <span className="ql-chip" title="Total size of all nested items">
            Total {formatBytes(data.totalSize)}
          </span>
          <span className="ql-chip">Modified {formatDate(preview.modified)}</span>
        </div>
        {hasNestedTotals && (
          <div className="ql-folder-total">
            Including subfolders: {data.totalFiles}{" "}
            {data.totalFiles === 1 ? "file" : "files"} · {data.totalFolders}{" "}
            {data.totalFolders === 1 ? "folder" : "folders"}
          </div>
        )}
        <div className="ql-folder-list" role="list">
          {data.items.length === 0 ? (
            <div className="ql-empty-note ql-folder-empty">
              This folder is empty or not indexed yet.
            </div>
          ) : (
            data.items.map((item) => (
              <div
                key={`${item.kind}:${item.name}`}
                className="ql-folder-item"
                role="listitem"
              >
                <span className="ql-folder-item-icon">
                  <ResultIcon
                    spec={iconForEntry(
                      item.kind,
                      item.extension || item.category,
                    )}
                  />
                </span>
                <span className="ql-folder-item-name" title={item.name}>
                  {item.name}
                </span>
                <span className="ql-folder-item-meta">
                  {item.kind === "folder" ? "Folder" : formatBytes(item.size)}
                </span>
              </div>
            ))
          )}
        </div>
        {data.contentsLimited && data.items.length > 0 && (
          <div className="ql-folder-note">
            Showing the first {data.items.length} items
          </div>
        )}
      </div>
    </div>
  );
}
