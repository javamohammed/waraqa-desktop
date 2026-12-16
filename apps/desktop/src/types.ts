export type Lang = "ar" | "en";
export type Theme = "light" | "dark";
export type ActiveTab = "convert" | "review" | "models";

export interface FormatDescriptor {
  id: string;
  extension: string;
  label_ar: string;
}

export interface SystemStatus {
  app_name: string;
  version: string;
  ocr_core: string;
  pdf_engine: string;
  formats: FormatDescriptor[];
  models_dir: string;
  ort_found: boolean;
  ort_path: string | null;
  pdfium_found: boolean;
  pdfium_path: string | null;
}

export interface ArtifactStatus {
  artifact: string;
  filename: string;
  label_ar: string;
  expected_bytes: number;
  installed: boolean;
  verified_size: boolean;
  path: string;
}

export interface DownloadProgress {
  artifact: string;
  filename: string;
  downloaded_bytes: number;
  total_bytes: number;
}

export interface FileInspection {
  path: string;
  file_name: string;
  is_pdf: boolean;
  file_size_bytes: number;
  page_count: number;
  title: string | null;
  author: string | null;
  preview_data_url: string | null;
}

export interface PipelineProgress {
  completed_pages: number;
  total_pages: number;
  last_completed_page: number;
  elapsed_ms: number;
  pages_per_minute: number;
  eta_seconds: number | null;
  resumed_from_checkpoint: boolean;
}

export interface ExportedFile {
  format: string;
  path: string;
  size_bytes: number;
}

export interface PageSummaryDto {
  page_index: number;
  width: number;
  height: number;
  rotation: number;
  elapsed_ms: number;
  lines_count: number;
  regions_count: number;
  blocks_count: number;
  mean_confidence: number;
  plain_text: string;
  markdown: string;
  role_counts: Record<string, number>;
}

export interface DocumentJobResponse {
  job_id: string;
  file_path: string;
  title: string | null;
  author: string | null;
  total_source_pages: number;
  elapsed_ms: number;
  cancelled: boolean;
  resumed_pages_count: number;
  pages: PageSummaryDto[];
  exported_files: ExportedFile[];
}

export type QueueItemStatus = "pending" | "running" | "done" | "cancelled" | "error";

export interface QueueItem {
  id: string;
  inspection: FileInspection;
  status: QueueItemStatus;
  error?: string;
  result?: DocumentJobResponse;
}

export interface ConversionSettings {
  pagesRange: string;
  dpi: number;
  variant: "v1" | "v1-int8";
  pipelineMode: "full" | "fast";
  splitSpreads: "off" | "auto" | "always";
  workers: number;
  autoOrient: boolean;
  useCheckpoint: boolean;
  includePageBreaks: boolean;
  includeHeadersFooters: boolean;
  selectedFormats: string[];
  outputDir: string;
}

export interface ImportModelsResult {
  imported: string[];
  status: ArtifactStatus[];
}

export function formatBytes(bytes: number): string {
  if (bytes >= 1024 * 1024) {
    return `${(bytes / (1024 * 1024)).toFixed(2)} MB`;
  }
  return `${Math.max(1, Math.round(bytes / 1024))} KB`;
}
