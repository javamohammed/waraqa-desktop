import { useEffect, useMemo, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { getCurrentWebview } from "@tauri-apps/api/webview";
import { open } from "@tauri-apps/plugin-dialog";
import { ConvertView } from "./components/ConvertView";
import { Header } from "./components/Header";
import { ModelsView } from "./components/ModelsView";
import { ReviewView } from "./components/ReviewView";
import type {
  ActiveTab,
  ArtifactStatus,
  ConversionSettings,
  DocumentJobResponse,
  DownloadProgress,
  ExportedFile,
  FileInspection,
  ImportModelsResult,
  Lang,
  PageSummaryDto,
  PipelineProgress,
  QueueItem,
  SystemStatus,
  Theme,
} from "./types";

const SUPPORTED_EXTS = new Set(["pdf", "png", "jpg", "jpeg", "tif", "tiff", "webp", "bmp"]);

function isSupportedFile(path: string): boolean {
  const ext = path.split(".").pop()?.toLowerCase() ?? "";
  return SUPPORTED_EXTS.has(ext);
}

export default function App() {
  const [lang, setLang] = useState<Lang>("ar");
  const [theme, setTheme] = useState<Theme>("light");
  const [activeTab, setActiveTab] = useState<ActiveTab>("convert");

  const [status, setStatus] = useState<SystemStatus | null>(null);
  const [models, setModels] = useState<ArtifactStatus[]>([]);
  const [downloading, setDownloading] = useState(false);
  const [downloadProgress, setDownloadProgress] = useState<DownloadProgress | null>(null);

  const [queue, setQueue] = useState<QueueItem[]>([]);
  const [activeReviewDocId, setActiveReviewDocId] = useState<string | null>(null);
  const [isDragging, setIsDragging] = useState(false);

  const [settings, setSettings] = useState<ConversionSettings>({
    pagesRange: "all",
    dpi: 250,
    variant: "v1",
    pipelineMode: "full",
    splitSpreads: "off",
    workers: 2,
    autoOrient: true,
    useCheckpoint: true,
    includePageBreaks: true,
    includeHeadersFooters: false,
    selectedFormats: ["md", "docx", "epub", "searchable-pdf"],
    outputDir: window.localStorage.getItem("waraqa.outputDir") ?? "",
  });

  const [running, setRunning] = useState(false);
  const [paused, setPaused] = useState(false);
  const [activeJobId, setActiveJobId] = useState<string | null>(null);
  const [progress, setProgress] = useState<PipelineProgress | null>(null);
  const cancelBatchRef = useRef(false);

  const [error, setError] = useState<string | null>(null);
  const [notice, setNotice] = useState<string | null>(null);

  useEffect(() => {
    document.documentElement.lang = lang;
    document.documentElement.dir = lang === "ar" ? "rtl" : "ltr";
  }, [lang]);

  useEffect(() => {
    document.documentElement.dataset.theme = theme;
  }, [theme]);

  useEffect(() => {
    invoke<SystemStatus>("get_system_status").then(setStatus).catch((e) => setError(String(e)));
    invoke<ArtifactStatus[]>("get_models_status").then(setModels).catch((e) => setError(String(e)));

    const unlistenDownload = listen<DownloadProgress>("model-download-progress", (ev) => {
      setDownloadProgress(ev.payload);
    });
    const unlistenProgress = listen<PipelineProgress>("ocr-progress", (ev) => {
      setProgress(ev.payload);
    });

    const unlistenDrop = getCurrentWebview().onDragDropEvent((ev) => {
      if (ev.payload.type === "over" || ev.payload.type === "enter") {
        setIsDragging(true);
      } else if (ev.payload.type === "leave") {
        setIsDragging(false);
      } else if (ev.payload.type === "drop") {
        setIsDragging(false);
        const paths = ev.payload.paths.filter(isSupportedFile);
        if (paths.length > 0) {
          void enqueuePaths(paths);
        }
      }
    });

    return () => {
      unlistenDownload.then((f) => f());
      unlistenProgress.then((f) => f());
      unlistenDrop.then((f) => f());
    };
  }, []);

  const installedModelsCount = useMemo(
    () => models.filter((m) => m.verified_size).length,
    [models]
  );

  const modelsReadyForMode = useMemo(() => {
    const reader = settings.variant === "v1" ? "v1.onnx" : "v1-int8.onnx";
    const required =
      settings.pipelineMode === "full"
        ? [reader, "lines.onnx", "layout.onnx", "couplets.onnx"]
        : [reader, "lines.onnx"];
    return required.every((name) => models.some((m) => m.filename === name && m.verified_size));
  }, [models, settings.variant, settings.pipelineMode]);

  const completedItems = useMemo(
    () => queue.filter((q) => q.result && q.result.pages.length > 0),
    [queue]
  );

  async function enqueuePaths(paths: string[]) {
    setError(null);
    const inspected: QueueItem[] = [];
    for (const filePath of paths) {
      try {
        const info = await invoke<FileInspection>("inspect_input_file", { filePath });
        inspected.push({
          id: `${Date.now()}-${Math.random().toString(36).slice(2, 8)}`,
          inspection: info,
          status: "pending",
        });
      } catch (e) {
        setError(String(e));
      }
    }
    if (inspected.length > 0) {
      setQueue((prev) => [...prev, ...inspected]);
      setActiveTab("convert");
    }
  }

  async function handleAddFiles() {
    const selected = await open({
      multiple: true,
      title: lang === "ar" ? "اختر ملفات PDF أو صوراً عربية" : "Select Arabic PDFs or Images",
      filters: [
        {
          name: "PDF & Images",
          extensions: ["pdf", "png", "jpg", "jpeg", "tif", "tiff", "webp", "bmp"],
        },
      ],
    });
    if (!selected) return;
    const paths = Array.isArray(selected) ? selected : [selected];
    await enqueuePaths(paths);
  }

  async function handlePickOutputDir() {
    const dir = await open({
      directory: true,
      multiple: false,
      title: lang === "ar" ? "اختر مجلد حفظ المخرجات" : "Select Output Folder",
    });
    if (dir && !Array.isArray(dir)) {
      window.localStorage.setItem("waraqa.outputDir", dir);
      setSettings((prev) => ({ ...prev, outputDir: dir }));
    }
  }

  async function handleOpenFolder(path: string) {
    try {
      await invoke("open_output_folder", { path });
    } catch (e) {
      setError(String(e));
    }
  }

  function handleToggleFormat(fmtId: string) {
    setSettings((prev) => {
      const exists = prev.selectedFormats.includes(fmtId);
      const next = exists
        ? prev.selectedFormats.filter((x) => x !== fmtId)
        : [...prev.selectedFormats, fmtId];
      return { ...prev, selectedFormats: next };
    });
  }

  async function handleStartQueue() {
    if (!settings.outputDir.trim()) {
      setError(
        lang === "ar"
          ? "اختيار مجلد حفظ المخرجات إجباري قبل بدء التحويل."
          : "Selecting an output folder is required before starting conversion."
      );
      return;
    }
    if (settings.selectedFormats.length === 0) {
      setError(
        lang === "ar"
          ? "يرجى اختيار صيغة تصدير واحدة على الأقل قبل بدء التحويل."
          : "Please select at least one export format before starting conversion."
      );
      return;
    }
    window.localStorage.setItem("waraqa.outputDir", settings.outputDir.trim());
    setError(null);
    setNotice(null);
    cancelBatchRef.current = false;
    setRunning(true);
    setPaused(false);

    const targets = queue.filter(
      (q) => q.status === "pending" || q.status === "cancelled" || q.status === "error"
    );

    let lastDoneId: string | null = null;
    for (const item of targets) {
      if (cancelBatchRef.current) break;

      setActiveJobId(item.id);
      setProgress(null);
      setQueue((prev) =>
        prev.map((q) => (q.id === item.id ? { ...q, status: "running", error: undefined } : q))
      );

      try {
        const res = await invoke<DocumentJobResponse>("run_document_job", {
          request: {
            job_id: item.id,
            file_path: item.inspection.path,
            pages: settings.pagesRange.trim() || "all",
            dpi: settings.dpi,
            variant: settings.variant,
            pipeline_mode: settings.pipelineMode,
            split_spreads: settings.splitSpreads,
            workers: settings.workers,
            auto_orient: settings.autoOrient,
            use_checkpoint: settings.useCheckpoint,
            auto_export_formats: settings.outputDir.trim() ? settings.selectedFormats : [],
            output_dir: settings.outputDir.trim() || null,
            include_page_breaks: settings.includePageBreaks,
            include_headers_footers: settings.includeHeadersFooters,
          },
        });

        setQueue((prev) =>
          prev.map((q) =>
            q.id === item.id
              ? { ...q, status: res.cancelled ? "cancelled" : "done", result: res }
              : q
          )
        );
        if (!res.cancelled) {
          lastDoneId = item.id;
        }
      } catch (e) {
        const msg = String(e);
        setQueue((prev) =>
          prev.map((q) => (q.id === item.id ? { ...q, status: "error", error: msg } : q))
        );
        setError(msg);
      }
    }

    setRunning(false);
    setPaused(false);
    setActiveJobId(null);
    if (lastDoneId) {
      setActiveReviewDocId(lastDoneId);
      setNotice(
        lang === "ar"
          ? "اكتملت معالجة الطابور بنجاح. يمكنك الآن المراجعة والتصدير."
          : "Batch queue finished. You can now review and export your documents."
      );
    }
  }

  async function handleControl(action: "pause" | "resume" | "cancel") {
    try {
      if (action === "cancel") cancelBatchRef.current = true;
      await invoke("control_ocr_job", { action });
      if (action === "pause") setPaused(true);
      if (action === "resume") setPaused(false);
    } catch (e) {
      setError(String(e));
    }
  }

  async function handleDownloadArtifacts(artifactIds: string[]) {
    setError(null);
    setNotice(null);
    setDownloading(true);
    try {
      const updated = await invoke<ArtifactStatus[]>("download_model_artifacts", {
        artifacts: artifactIds,
      });
      setModels(updated);
      setNotice(
        lang === "ar"
          ? "تم تحميل النماذج المطلوبة والتحقق من بصماتها SHA-256 بنجاح."
          : "Models downloaded and SHA-256 verified successfully."
      );
    } catch (e) {
      setError(String(e));
    } finally {
      setDownloading(false);
      setDownloadProgress(null);
    }
  }

  async function handleImportOfflineDir() {
    const dir = await open({
      directory: true,
      multiple: false,
      title:
        lang === "ar"
          ? "اختر المجلد المحلي الذي يحتوي على ملفات .onnx"
          : "Select Local Folder Containing .onnx Models",
    });
    if (!dir || Array.isArray(dir)) return;

    setError(null);
    setNotice(null);
    try {
      const res = await invoke<ImportModelsResult>("import_models_from_dir", {
        sourceDir: dir,
      });
      setModels(res.status);
      setNotice(
        res.imported.length > 0
          ? lang === "ar"
            ? `تم التحقق واستيراد ${res.imported.length} نموذج بنجاح: ${res.imported.join(", ")}`
            : `Verified and imported ${res.imported.length} model(s): ${res.imported.join(", ")}`
          : lang === "ar"
            ? "لم يتم العثور على ملفات نماذج Waraqa صالحة في المجلد المحدد."
            : "No valid Waraqa ONNX models found in the selected folder."
      );
    } catch (e) {
      setError(String(e));
    }
  }

  function handlePageUpdated(jobId: string, updated: PageSummaryDto) {
    setQueue((prev) =>
      prev.map((q) => {
        if (q.id !== jobId || !q.result) return q;
        return {
          ...q,
          result: {
            ...q.result,
            pages: q.result.pages.map((p) =>
              p.page_index === updated.page_index ? updated : p
            ),
          },
        };
      })
    );
  }

  function handleExportSuccess(jobId: string, files: ExportedFile[]) {
    setQueue((prev) =>
      prev.map((q) =>
        q.id === jobId && q.result
          ? { ...q, result: { ...q.result, exported_files: files } }
          : q
      )
    );
  }

  return (
    <div className="app-shell">
      <Header
        lang={lang}
        theme={theme}
        activeTab={activeTab}
        status={status}
        completedDocsCount={completedItems.length}
        installedModelsCount={installedModelsCount}
        totalModelsCount={models.length}
        onSelectTab={setActiveTab}
        onToggleTheme={() => setTheme((prev) => (prev === "light" ? "dark" : "light"))}
        onToggleLang={() => setLang((prev) => (prev === "ar" ? "en" : "ar"))}
      />

      {error && (
        <div className="banner error">
          <span>{error}</span>
          <button className="close-x" onClick={() => setError(null)}>
            ×
          </button>
        </div>
      )}
      {notice && (
        <div className="banner success">
          <span>{notice}</span>
          <button className="close-x" onClick={() => setNotice(null)}>
            ×
          </button>
        </div>
      )}

      <main className="main-area">
        {activeTab === "convert" && (
          <ConvertView
            lang={lang}
            queue={queue}
            settings={settings}
            formats={status?.formats ?? []}
            modelsReadyForMode={modelsReadyForMode}
            isDragging={isDragging}
            running={running}
            paused={paused}
            activeJobId={activeJobId}
            progress={progress}
            onAddFiles={handleAddFiles}
            onClearDone={() => {
              const doneIds = queue.filter((q) => q.status === "done").map((q) => q.id);
              for (const id of doneIds) {
                void invoke("remove_job_document", { jobId: id }).catch(() => {});
              }
              setQueue((prev) => prev.filter((q) => q.status !== "done"));
            }}
            onRemoveItem={(id) => {
              void invoke("remove_job_document", { jobId: id }).catch(() => {});
              setQueue((prev) => prev.filter((q) => q.id !== id));
            }}
            onOpenInReviewer={(id) => {
              setActiveReviewDocId(id);
              setActiveTab("review");
            }}
            onUpdateSettings={(patch) => setSettings((prev) => ({ ...prev, ...patch }))}
            onToggleFormat={handleToggleFormat}
            onPickOutputDir={handlePickOutputDir}
            onOpenOutputDir={handleOpenFolder}
            onStartQueue={handleStartQueue}
            onControl={handleControl}
            onGoToModels={() => setActiveTab("models")}
          />
        )}

        {activeTab === "review" && (
          <ReviewView
            lang={lang}
            completedItems={completedItems}
            activeDocId={activeReviewDocId}
            settings={settings}
            formats={status?.formats ?? []}
            onSelectDoc={setActiveReviewDocId}
            onToggleFormat={handleToggleFormat}
            onPickOutputDir={handlePickOutputDir}
            onOpenOutputDir={handleOpenFolder}
            onPageUpdated={handlePageUpdated}
            onExportSuccess={handleExportSuccess}
            onNotify={(msg) => {
              setError(null);
              setNotice(msg);
            }}
            onError={(err) => setError(err)}
          />
        )}

        {activeTab === "models" && (
          <ModelsView
            lang={lang}
            status={status}
            models={models}
            downloading={downloading}
            downloadProgress={downloadProgress}
            onDownloadArtifacts={handleDownloadArtifacts}
            onImportOfflineDir={handleImportOfflineDir}
            onOpenModelsDir={handleOpenFolder}
          />
        )}
      </main>
    </div>
  );
}
