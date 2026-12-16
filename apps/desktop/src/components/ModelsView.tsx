import { STRINGS } from "../i18n";
import {
  formatBytes,
  type ArtifactStatus,
  type DownloadProgress,
  type Lang,
  type SystemStatus,
} from "../types";

interface ModelsViewProps {
  lang: Lang;
  status: SystemStatus | null;
  models: ArtifactStatus[];
  downloading: boolean;
  downloadProgress: DownloadProgress | null;
  onDownloadArtifacts: (artifactIds: string[]) => void;
  onImportOfflineDir: () => void;
  onOpenModelsDir: (dir: string) => void;
}

export function ModelsView({
  lang,
  status,
  models,
  downloading,
  downloadProgress,
  onDownloadArtifacts,
  onImportOfflineDir,
  onOpenModelsDir,
}: ModelsViewProps) {
  const t = STRINGS[lang];
  const dlPct =
    downloadProgress && downloadProgress.total_bytes > 0
      ? Math.round((downloadProgress.downloaded_bytes / downloadProgress.total_bytes) * 100)
      : 0;

  return (
    <div className="models-layout">
      <div className="panel">
        <div className="panel-header">
          <div>
            <h2>{t.modelsManagerTitle}</h2>
            <p className="brand-sub">{t.modelsManagerSub}</p>
          </div>
          {status?.models_dir && (
            <button
              className="btn btn-secondary btn-sm"
              onClick={() => onOpenModelsDir(status.models_dir)}
            >
              {t.openFolder}
            </button>
          )}
        </div>

        <div className="panel-body settings-stack">
          <div className="bundle-actions">
            <button
              className="btn btn-secondary"
              disabled={downloading}
              onClick={() => onDownloadArtifacts(["v1", "lines"])}
            >
              {t.downloadFastBundle}
            </button>
            <button
              className="btn btn-primary"
              disabled={downloading}
              onClick={() => onDownloadArtifacts(["v1", "lines", "layout", "couplets"])}
            >
              {t.downloadFullBundle}
            </button>
            <button
              className="btn btn-accent"
              disabled={downloading}
              onClick={() => onDownloadArtifacts(["all"])}
            >
              {t.downloadAllBundle}
            </button>
            <button
              className="btn btn-secondary"
              disabled={downloading}
              onClick={onImportOfflineDir}
            >
              {t.importOffline}
            </button>
          </div>

          {downloadProgress && (
            <div className="progress-card">
              <div className="progress-bar">
                <div className="progress-fill" style={{ width: `${dlPct}%` }} />
              </div>
              <div className="progress-stats">
                <span>
                  {downloadProgress.filename} — {dlPct}%
                </span>
                <span>
                  {formatBytes(downloadProgress.downloaded_bytes)} /{" "}
                  {formatBytes(downloadProgress.total_bytes)}
                </span>
              </div>
            </div>
          )}

          <div className="models-grid">
            {models.map((m) => (
              <div key={m.filename} className="model-card">
                <div className="model-card-top">
                  <strong dir="ltr">{m.filename}</strong>
                  <span className={`pill ${m.verified_size ? "ok" : "warn"}`}>
                    {m.verified_size ? t.installed : t.notInstalled}
                  </span>
                </div>
                <p className="model-desc">{m.label_ar}</p>
                <div className="model-card-footer">
                  <span className="muted small">{formatBytes(m.expected_bytes)}</span>
                  {!m.verified_size && (
                    <button
                      className="btn btn-primary btn-sm"
                      disabled={downloading}
                      onClick={() => onDownloadArtifacts([m.filename])}
                    >
                      {t.downloadOne}
                    </button>
                  )}
                </div>
              </div>
            ))}
          </div>
        </div>
      </div>

      <div className="panel">
        <div className="panel-header">
          <h2>{t.runtimeDiag}</h2>
        </div>
        <div className="panel-body diag-list">
          <div className="diag-row">
            <strong>Models Cache</strong>
            <code dir="ltr">{status?.models_dir ?? "-"}</code>
          </div>
          <div className="diag-row">
            <strong>ONNX Runtime</strong>
            <code dir="ltr">{status?.ort_path ?? "Not found"}</code>
          </div>
          <div className="diag-row">
            <strong>PDFium</strong>
            <code dir="ltr">{status?.pdfium_path ?? "Not found"}</code>
          </div>
          <div className="diag-row">
            <strong>OCR Core</strong>
            <code dir="ltr">{status?.ocr_core ?? "-"}</code>
          </div>
          <div className="diag-row">
            <strong>PDF Engine</strong>
            <code dir="ltr">{status?.pdf_engine ?? "-"}</code>
          </div>
        </div>
      </div>
    </div>
  );
}
