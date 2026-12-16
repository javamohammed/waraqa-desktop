import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { FORMAT_LABELS_EN, ROLE_LABELS, STRINGS } from "../i18n";
import {
  formatBytes,
  type ConversionSettings,
  type ExportedFile,
  type FormatDescriptor,
  type Lang,
  type PageSummaryDto,
  type QueueItem,
} from "../types";

interface ReviewViewProps {
  lang: Lang;
  completedItems: QueueItem[];
  activeDocId: string | null;
  settings: ConversionSettings;
  formats: FormatDescriptor[];
  onSelectDoc: (id: string) => void;
  onToggleFormat: (fmtId: string) => void;
  onPickOutputDir: () => void;
  onOpenOutputDir: (path: string) => void;
  onPageUpdated: (jobId: string, updated: PageSummaryDto) => void;
  onExportSuccess: (jobId: string, files: ExportedFile[]) => void;
  onNotify: (msg: string) => void;
  onError: (err: string) => void;
}

export function ReviewView({
  lang,
  completedItems,
  activeDocId,
  settings,
  formats,
  onSelectDoc,
  onToggleFormat,
  onPickOutputDir,
  onOpenOutputDir,
  onPageUpdated,
  onExportSuccess,
  onNotify,
  onError,
}: ReviewViewProps) {
  const t = STRINGS[lang];
  const activeItem =
    completedItems.find((i) => i.id === activeDocId) ?? completedItems[0] ?? null;
  const doc = activeItem?.result ?? null;

  const [pagePos, setPagePos] = useState(0);
  const [previewUrl, setPreviewUrl] = useState<string | null>(null);
  const [zoom, setZoom] = useState(100);
  const [editorMode, setEditorMode] = useState<"edit" | "markdown">("edit");
  const [draftText, setDraftText] = useState("");
  const [dirty, setDirty] = useState(false);
  const [bookTitle, setBookTitle] = useState("");
  const [bookAuthor, setBookAuthor] = useState("");
  const [exporting, setExporting] = useState(false);

  const currentPage = doc?.pages[pagePos] ?? null;

  useEffect(() => {
    setPagePos(0);
    if (activeItem && doc) {
      const stem = activeItem.inspection.file_name.replace(/\.[^.]+$/, "");
      setBookTitle(doc.title ?? stem);
      setBookAuthor(doc.author ?? "");
    }
  }, [activeItem?.id]);

  useEffect(() => {
    if (!currentPage) {
      setDraftText("");
      setDirty(false);
      return;
    }
    setDraftText(currentPage.plain_text);
    setDirty(false);
  }, [activeItem?.id, currentPage?.page_index, currentPage?.plain_text]);

  useEffect(() => {
    if (!activeItem || !currentPage) {
      setPreviewUrl(null);
      return;
    }
    invoke<string | null>("get_page_preview", {
      filePath: activeItem.inspection.path,
      pageIndex: currentPage.page_index,
    })
      .then((url) => setPreviewUrl(url ?? activeItem.inspection.preview_data_url))
      .catch(() => setPreviewUrl(activeItem.inspection.preview_data_url));
  }, [activeItem?.id, currentPage?.page_index]);

  if (!activeItem || !doc) {
    return (
      <div className="panel empty-panel">
        <div className="empty-state">{t.reviewEmpty}</div>
      </div>
    );
  }

  async function handleSavePageEdits() {
    if (!doc || !currentPage) return;
    try {
      const updated = await invoke<PageSummaryDto>("update_page_text", {
        jobId: doc.job_id,
        pageIndex: currentPage.page_index,
        newText: draftText,
      });
      onPageUpdated(doc.job_id, updated);
      setDirty(false);
      onNotify(
        lang === "ar"
          ? `تم حفظ تعديلات صفحة ${currentPage.page_index + 1} داخل الوثيقة.`
          : `Saved edits for page ${currentPage.page_index + 1}.`
      );
    } catch (e) {
      onError(String(e));
    }
  }

  async function handleCopy() {
    if (!currentPage) return;
    const text = editorMode === "markdown" ? currentPage.markdown : draftText;
    await navigator.clipboard.writeText(text);
    onNotify(lang === "ar" ? "تم نسخ النص إلى الحافظة." : "Copied to clipboard.");
  }

  async function handleExport() {
    if (!activeItem || !doc) return;
    if (dirty && currentPage) {
      await handleSavePageEdits();
    }
    if (!settings.outputDir.trim()) {
      onPickOutputDir();
      return;
    }
    if (settings.selectedFormats.length === 0) {
      onError(lang === "ar" ? "اختر صيغة تصدير واحدة على الأقل." : "Select at least one export format.");
      return;
    }

    setExporting(true);
    try {
      const baseName = activeItem.inspection.file_name.replace(/\.[^.]+$/, "");
      const files = await invoke<ExportedFile[]>("export_job_document", {
        request: {
          job_id: doc.job_id,
          formats: settings.selectedFormats,
          output_dir: settings.outputDir,
          base_name: baseName,
          include_page_breaks: settings.includePageBreaks,
          include_headers_footers: settings.includeHeadersFooters,
          book_title: bookTitle.trim() || null,
          book_author: bookAuthor.trim() || null,
        },
      });
      onExportSuccess(doc.job_id, files);
      onNotify(
        lang === "ar"
          ? `تم تصدير ${files.length} ملف بنجاح إلى ${settings.outputDir}`
          : `Exported ${files.length} files to ${settings.outputDir}`
      );
    } catch (e) {
      onError(String(e));
    } finally {
      setExporting(false);
    }
  }

  const roleEntries = currentPage ? Object.entries(currentPage.role_counts) : [];

  return (
    <div className="review-layout">
      {/* Top Bar: Document Selector + Book Metadata + Multi-Format Export */}
      <div className="panel review-toolbar">
        <div className="review-meta-grid">
          <label className="field">
            <span>{t.selectDoc}</span>
            <select value={activeItem.id} onChange={(e) => onSelectDoc(e.target.value)}>
              {completedItems.map((item) => (
                <option key={item.id} value={item.id}>
                  {item.inspection.file_name} ({item.result?.pages.length ?? 0} {t.pagesUnit})
                </option>
              ))}
            </select>
          </label>

          <label className="field">
            <span>{t.bookTitle}</span>
            <input
              type="text"
              value={bookTitle}
              onChange={(e) => setBookTitle(e.target.value)}
            />
          </label>

          <label className="field">
            <span>{t.bookAuthor}</span>
            <input
              type="text"
              value={bookAuthor}
              onChange={(e) => setBookAuthor(e.target.value)}
            />
          </label>

          <div className="field">
            <span>{t.outputDirLabel}</span>
            <div className="folder-row">
              <input type="text" value={settings.outputDir} readOnly dir="ltr" />
              <button className="btn btn-secondary btn-sm" onClick={onPickOutputDir}>
                {t.chooseFolder}
              </button>
            </div>
          </div>
        </div>

        <div className="review-export-bar">
          <div className="formats-inline">
            {formats.map((f) => {
              const checked = settings.selectedFormats.includes(f.id);
              return (
                <label key={f.id} className={`format-chip compact ${checked ? "selected" : ""}`}>
                  <input
                    type="checkbox"
                    checked={checked}
                    onChange={() => onToggleFormat(f.id)}
                  />
                  <span>{lang === "ar" ? f.label_ar : FORMAT_LABELS_EN[f.id] ?? f.id}</span>
                </label>
              );
            })}
          </div>

          <div className="row-gap">
            <button
              className="btn btn-primary"
              onClick={handleExport}
              disabled={exporting || settings.selectedFormats.length === 0}
            >
              {exporting ? t.exporting : t.exportNow}
            </button>
            {settings.outputDir && (
              <button
                className="btn btn-secondary"
                onClick={() => onOpenOutputDir(settings.outputDir)}
              >
                {t.openFolder}
              </button>
            )}
          </div>
        </div>

        {doc.exported_files.length > 0 && (
          <div className="exported-chips">
            <strong>{t.exportedFilesTitle}:</strong>
            {doc.exported_files.map((ef) => (
              <span key={ef.path} className="pill ok">
                .{ef.format} ({formatBytes(ef.size_bytes)})
              </span>
            ))}
          </div>
        )}
      </div>

      {/* Main Split Workspace */}
      <div className="workspace">
        {/* Original Scan Panel */}
        <div className="panel">
          <div className="panel-header">
            <h2>{t.originalScan}</h2>
            <div className="row-gap">
              <button
                className="btn btn-secondary btn-sm"
                onClick={() => setZoom((z) => Math.max(50, z - 20))}
              >
                -
              </button>
              <span className="small muted">{zoom}%</span>
              <button
                className="btn btn-secondary btn-sm"
                onClick={() => setZoom((z) => Math.min(200, z + 20))}
              >
                +
              </button>

              {doc.pages.length > 1 && (
                <div className="pager">
                  <button
                    className="btn btn-secondary btn-sm"
                    disabled={pagePos <= 0}
                    onClick={() => setPagePos((p) => Math.max(0, p - 1))}
                  >
                    {t.prevPage}
                  </button>
                  <span className="small">
                    {pagePos + 1} / {doc.pages.length}
                  </span>
                  <button
                    className="btn btn-secondary btn-sm"
                    disabled={pagePos >= doc.pages.length - 1}
                    onClick={() => setPagePos((p) => Math.min(doc.pages.length - 1, p + 1))}
                  >
                    {t.nextPage}
                  </button>
                </div>
              )}
            </div>
          </div>
          <div className="preview-canvas">
            {previewUrl ? (
              <img
                src={previewUrl}
                alt={t.originalScan}
                style={{ width: `${zoom}%`, maxWidth: "none" }}
              />
            ) : (
              <div className="empty-state">{t.originalScan}</div>
            )}
          </div>
        </div>

        {/* Editable Arabic Text & Markdown Panel */}
        <div className="panel">
          <div className="panel-header">
            <div className="tabs">
              <button
                className={`tab ${editorMode === "edit" ? "active" : ""}`}
                onClick={() => setEditorMode("edit")}
              >
                {t.editorTab}
              </button>
              <button
                className={`tab ${editorMode === "markdown" ? "active" : ""}`}
                onClick={() => setEditorMode("markdown")}
              >
                {t.markdownTab}
              </button>
            </div>

            <div className="row-gap">
              {currentPage && (
                <span className="metric-badge">
                  {currentPage.lines_count} {t.linesUnit} · {t.confLabel}{" "}
                  {(currentPage.mean_confidence * 100).toFixed(1)}%
                </span>
              )}
              {dirty && (
                <button className="btn btn-accent btn-sm" onClick={handleSavePageEdits}>
                  {t.saveEdits}
                </button>
              )}
              <button className="btn btn-secondary btn-sm" onClick={handleCopy}>
                {t.copyText}
              </button>
            </div>
          </div>

          {roleEntries.length > 0 && (
            <div className="role-strip">
              {roleEntries.map(([role, count]) => (
                <span key={role} className="role-pill">
                  {ROLE_LABELS[lang][role] ?? role}: {count}
                </span>
              ))}
            </div>
          )}

          {editorMode === "edit" ? (
            <textarea
              className="arabic-editor"
              dir="rtl"
              value={draftText}
              onChange={(e) => {
                setDraftText(e.target.value);
                setDirty(true);
              }}
            />
          ) : (
            <pre className="markdown-preview" dir="rtl">
              {currentPage?.markdown ?? ""}
            </pre>
          )}
        </div>
      </div>
    </div>
  );
}
