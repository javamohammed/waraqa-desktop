import { FORMAT_LABELS_EN, STRINGS } from "../i18n";
import {
  formatBytes,
  type ConversionSettings,
  type FormatDescriptor,
  type Lang,
  type PipelineProgress,
  type QueueItem,
} from "../types";

interface ConvertViewProps {
  lang: Lang;
  queue: QueueItem[];
  settings: ConversionSettings;
  formats: FormatDescriptor[];
  modelsReadyForMode: boolean;
  isDragging: boolean;
  running: boolean;
  paused: boolean;
  activeJobId: string | null;
  progress: PipelineProgress | null;
  onAddFiles: () => void;
  onClearDone: () => void;
  onRemoveItem: (id: string) => void;
  onOpenInReviewer: (id: string) => void;
  onUpdateSettings: (patch: Partial<ConversionSettings>) => void;
  onToggleFormat: (fmtId: string) => void;
  onPickOutputDir: () => void;
  onOpenOutputDir: (dir: string) => void;
  onStartQueue: () => void;
  onControl: (action: "pause" | "resume" | "cancel") => void;
  onGoToModels: () => void;
}

export function ConvertView({
  lang,
  queue,
  settings,
  formats,
  modelsReadyForMode,
  isDragging,
  running,
  paused,
  activeJobId,
  progress,
  onAddFiles,
  onClearDone,
  onRemoveItem,
  onOpenInReviewer,
  onUpdateSettings,
  onToggleFormat,
  onPickOutputDir,
  onOpenOutputDir,
  onStartQueue,
  onControl,
  onGoToModels,
}: ConvertViewProps) {
  const t = STRINGS[lang];
  const pendingCount = queue.filter((q) => q.status === "pending" || q.status === "cancelled" || q.status === "error").length;
  const doneCount = queue.filter((q) => q.status === "done").length;
  const hasOutputDir = settings.outputDir.trim().length > 0;
  const hasFormats = settings.selectedFormats.length > 0;

  const progressPct =
    progress && progress.total_pages > 0
      ? Math.round((progress.completed_pages / progress.total_pages) * 100)
      : 0;

  function statusLabel(status: QueueItem["status"]) {
    switch (status) {
      case "pending":
        return t.statusPending;
      case "running":
        return t.statusRunning;
      case "done":
        return t.statusDone;
      case "cancelled":
        return t.statusCancelled;
      case "error":
        return t.statusError;
    }
  }

  return (
    <div className="convert-layout">
      {/* Left/Right Column 1: Dropzone + Batch Queue */}
      <div className="panel">
        <div className="panel-header">
          <h2>
            {t.queueTitle} ({queue.length})
          </h2>
          <div className="row-gap">
            <button className="btn btn-primary btn-sm" onClick={onAddFiles} disabled={running}>
              + {t.addFiles}
            </button>
            {doneCount > 0 && (
              <button className="btn btn-secondary btn-sm" onClick={onClearDone} disabled={running}>
                {t.clearDone}
              </button>
            )}
          </div>
        </div>

        <div className="panel-body">
          <div
            className={`dropzone ${isDragging ? "dragging" : ""}`}
            onClick={() => !running && onAddFiles()}
          >
            <div className="dropzone-icon">📄</div>
            <strong>{t.dropTitle}</strong>
            <span className="muted">{t.dropSub}</span>
          </div>

          {queue.length === 0 ? (
            <div className="empty-inline">{t.queueEmpty}</div>
          ) : (
            <div className="queue-list">
              {queue.map((item) => (
                <div
                  key={item.id}
                  className={`queue-item ${item.id === activeJobId ? "active" : ""}`}
                >
                  {item.inspection.preview_data_url ? (
                    <img
                      className="queue-thumb"
                      src={item.inspection.preview_data_url}
                      alt={item.inspection.file_name}
                    />
                  ) : (
                    <div className="queue-thumb placeholder">PDF</div>
                  )}

                  <div className="queue-meta">
                    <div className="queue-title-row">
                      <strong className="truncate">{item.inspection.file_name}</strong>
                      <span className={`badge badge-${item.status}`}>{statusLabel(item.status)}</span>
                    </div>
                    <div className="muted small">
                      {item.inspection.is_pdf
                        ? `PDF · ${item.inspection.page_count} ${t.pagesUnit}`
                        : "Image"}{" "}
                      · {formatBytes(item.inspection.file_size_bytes)}
                      {item.result && (
                        <>
                          {" "}
                          · {(item.result.elapsed_ms / 1000).toFixed(1)}s
                          {item.result.exported_files.length > 0 &&
                            ` · ${item.result.exported_files.length} files`}
                        </>
                      )}
                    </div>
                    {item.error && <div className="error-inline">{item.error}</div>}
                  </div>

                  <div className="queue-actions">
                    {item.result && (
                      <button
                        className="btn btn-primary btn-sm"
                        onClick={() => onOpenInReviewer(item.id)}
                      >
                        {t.openReview}
                      </button>
                    )}
                    <button
                      className="btn btn-secondary btn-sm"
                      onClick={() => onRemoveItem(item.id)}
                      disabled={running && item.id === activeJobId}
                    >
                      {t.remove}
                    </button>
                  </div>
                </div>
              ))}
            </div>
          )}
        </div>
      </div>

      {/* Column 2: Settings, Export Formats & Live Progress */}
      <div className="panel">
        <div className="panel-header">
          <h2>{t.settingsTitle}</h2>
        </div>

        <div className="panel-body settings-stack">
          {!modelsReadyForMode && (
            <div className="banner warn-banner">
              <span>{t.modelsMissingWarn}</span>
              <button className="btn btn-secondary btn-sm" onClick={onGoToModels}>
                {t.tabModels}
              </button>
            </div>
          )}

          <div className="controls-grid">
            <label className="field span-2">
              <span>{t.pipelineMode}</span>
              <select
                value={settings.pipelineMode}
                onChange={(e) =>
                  onUpdateSettings({ pipelineMode: e.target.value as "full" | "fast" })
                }
                disabled={running}
              >
                <option value="full">{t.modeFull}</option>
                <option value="fast">{t.modeFast}</option>
              </select>
            </label>

            <label className="field span-2">
              <span>{t.modelVariant}</span>
              <select
                value={settings.variant}
                onChange={(e) =>
                  onUpdateSettings({ variant: e.target.value as "v1" | "v1-int8" })
                }
                disabled={running}
              >
                <option value="v1">{t.variantFp16}</option>
                <option value="v1-int8">{t.variantInt8}</option>
              </select>
            </label>

            <label className="field">
              <span>{t.pageRange}</span>
              <input
                type="text"
                value={settings.pagesRange}
                onChange={(e) => onUpdateSettings({ pagesRange: e.target.value })}
                disabled={running}
                placeholder="all / 1-10, 15"
                dir="ltr"
              />
            </label>

            <label className="field">
              <span>{t.dpiLabel}</span>
              <select
                value={settings.dpi}
                onChange={(e) => onUpdateSettings({ dpi: Number(e.target.value) })}
                disabled={running}
              >
                <option value={150}>150 DPI</option>
                <option value={200}>200 DPI</option>
                <option value={250}>250 DPI</option>
                <option value={300}>300 DPI</option>
              </select>
            </label>

            <label className="field">
              <span>{t.splitSpreads}</span>
              <select
                value={settings.splitSpreads}
                onChange={(e) =>
                  onUpdateSettings({
                    splitSpreads: e.target.value as "off" | "auto" | "always",
                  })
                }
                disabled={running}
              >
                <option value="off">{t.splitOff}</option>
                <option value="auto">{t.splitAuto}</option>
                <option value="always">{t.splitAlways}</option>
              </select>
            </label>

            <label className="field">
              <span>{t.workers}</span>
              <select
                value={settings.workers}
                onChange={(e) => onUpdateSettings({ workers: Number(e.target.value) })}
                disabled={running}
              >
                <option value={1}>1</option>
                <option value={2}>2</option>
                <option value={3}>3</option>
                <option value={4}>4</option>
              </select>
            </label>
          </div>

          <div className="toggles-grid">
            <label className="checkbox-field">
              <input
                type="checkbox"
                checked={settings.autoOrient}
                onChange={(e) => onUpdateSettings({ autoOrient: e.target.checked })}
                disabled={running}
              />
              <span>{t.autoOrient}</span>
            </label>
            <label className="checkbox-field">
              <input
                type="checkbox"
                checked={settings.useCheckpoint}
                onChange={(e) => onUpdateSettings({ useCheckpoint: e.target.checked })}
                disabled={running}
              />
              <span>{t.useCheckpoint}</span>
            </label>
            <label className="checkbox-field">
              <input
                type="checkbox"
                checked={settings.includePageBreaks}
                onChange={(e) => onUpdateSettings({ includePageBreaks: e.target.checked })}
                disabled={running}
              />
              <span>{t.pageBreaks}</span>
            </label>
            <label className="checkbox-field">
              <input
                type="checkbox"
                checked={settings.includeHeadersFooters}
                onChange={(e) => onUpdateSettings({ includeHeadersFooters: e.target.checked })}
                disabled={running}
              />
              <span>{t.includeHeaders}</span>
            </label>
          </div>

          <div className="formats-box">
            <span className="section-label">{t.formatsTitle}</span>
            <div className="formats-grid">
              {formats.map((f) => {
                const checked = settings.selectedFormats.includes(f.id);
                return (
                  <label key={f.id} className={`format-chip ${checked ? "selected" : ""}`}>
                    <input
                      type="checkbox"
                      checked={checked}
                      onChange={() => onToggleFormat(f.id)}
                      disabled={running}
                    />
                    <span>{lang === "ar" ? f.label_ar : FORMAT_LABELS_EN[f.id] ?? f.id}</span>
                  </label>
                );
              })}
            </div>
          </div>

          <div className="field">
            <span>{t.outputDirLabel}</span>
            <div className="folder-row">
              <input
                type="text"
                className={!hasOutputDir ? "input-required" : ""}
                value={settings.outputDir}
                onChange={(e) => onUpdateSettings({ outputDir: e.target.value })}
                disabled={running}
                dir="ltr"
                placeholder="C:\Users\...\waraqa-out"
                required
              />
              <button
                className={`btn btn-sm ${!hasOutputDir ? "btn-primary" : "btn-secondary"}`}
                onClick={onPickOutputDir}
                disabled={running}
              >
                {t.chooseFolder}
              </button>
              {hasOutputDir && (
                <button
                  className="btn btn-secondary btn-sm"
                  onClick={() => onOpenOutputDir(settings.outputDir)}
                >
                  {t.openFolder}
                </button>
              )}
            </div>
            {!hasOutputDir && <span className="required-hint">{t.outputDirRequiredHint}</span>}
            {!hasFormats && <span className="required-hint">{t.formatsRequiredHint}</span>}
          </div>

          <div className="run-bar">
            <button
              className="btn btn-accent btn-lg"
              onClick={onStartQueue}
              disabled={
                running ||
                pendingCount === 0 ||
                !modelsReadyForMode ||
                !hasOutputDir ||
                !hasFormats
              }
            >
              {running ? t.runningQueue : `${t.startQueue} (${pendingCount})`}
            </button>

            {running && (
              <>
                <button
                  className="btn btn-secondary"
                  onClick={() => onControl(paused ? "resume" : "pause")}
                >
                  {paused ? t.resume : t.pause}
                </button>
                <button className="btn btn-danger" onClick={() => onControl("cancel")}>
                  {t.cancel}
                </button>
              </>
            )}
          </div>

          {progress && (
            <div className="progress-card">
              <div className="progress-bar">
                <div className="progress-fill" style={{ width: `${progressPct}%` }} />
              </div>
              <div className="progress-stats">
                <span>
                  {progress.completed_pages} / {progress.total_pages} {t.pagesUnit} ({progressPct}%)
                </span>
                <span>
                  {progress.pages_per_minute > 0
                    ? `${progress.pages_per_minute.toFixed(1)} ${t.pagesUnit}/min`
                    : ""}
                  {progress.eta_seconds !== null && progress.eta_seconds > 0
                    ? ` · ETA ~${Math.ceil(progress.eta_seconds)}s`
                    : ""}
                </span>
              </div>
            </div>
          )}
        </div>
      </div>
    </div>
  );
}
