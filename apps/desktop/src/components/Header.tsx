import { STRINGS } from "../i18n";
import type { ActiveTab, Lang, SystemStatus, Theme } from "../types";

interface HeaderProps {
  lang: Lang;
  theme: Theme;
  activeTab: ActiveTab;
  status: SystemStatus | null;
  completedDocsCount: number;
  installedModelsCount: number;
  totalModelsCount: number;
  onSelectTab: (tab: ActiveTab) => void;
  onToggleTheme: () => void;
  onToggleLang: () => void;
}

export function Header({
  lang,
  theme,
  activeTab,
  status,
  completedDocsCount,
  installedModelsCount,
  totalModelsCount,
  onSelectTab,
  onToggleTheme,
  onToggleLang,
}: HeaderProps) {
  const t = STRINGS[lang];

  return (
    <header className="topbar">
      <div className="brand">
        <div className="brand-mark">و</div>
        <div>
          <h1>
            {t.appName} <span className="version-tag">v{status?.version ?? "0.1.0"}</span>
          </h1>
          <p className="brand-sub">{t.appSub}</p>
        </div>
      </div>

      <nav className="main-nav">
        <button
          className={`nav-btn ${activeTab === "convert" ? "active" : ""}`}
          onClick={() => onSelectTab("convert")}
        >
          {t.tabConvert}
        </button>
        <button
          className={`nav-btn ${activeTab === "review" ? "active" : ""}`}
          onClick={() => onSelectTab("review")}
        >
          {t.tabReview}
          {completedDocsCount > 0 && <span className="count-badge">{completedDocsCount}</span>}
        </button>
        <button
          className={`nav-btn ${activeTab === "models" ? "active" : ""}`}
          onClick={() => onSelectTab("models")}
        >
          {t.tabModels}
          <span className="count-badge">
            {installedModelsCount}/{totalModelsCount}
          </span>
        </button>
      </nav>

      <div className="topbar-right">
        <div className="status-pills">
          <span className={`pill ${status?.ort_found ? "ok" : "warn"}`}>
            ONNX {status?.ort_found ? t.ready : t.missing}
          </span>
          <span className={`pill ${status?.pdfium_found ? "ok" : "warn"}`}>
            PDFium {status?.pdfium_found ? t.ready : t.missing}
          </span>
        </div>

        <button className="btn btn-secondary btn-sm" onClick={onToggleTheme}>
          {theme === "light" ? t.themeDark : t.themeLight}
        </button>
        <button className="btn btn-secondary btn-sm" onClick={onToggleLang}>
          {lang === "ar" ? "EN" : "عربي"}
        </button>
      </div>
    </header>
  );
}
