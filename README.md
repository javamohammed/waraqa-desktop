<div align="center">
  <a href="https://javamohammed.github.io/waraqa-desktop/">
    <img src="docs/assets/logo.png" alt="Waraqa Logo" width="96" height="96" />
  </a>

  <h1>ورقة — Waraqa Desktop</h1>

  <p>
    <strong>استوديو مكتبي مفتوح المصدر بلغة Rust لتحويل الكتب والملفات العربية المصوّرة إلى مستندات قابلة للتعديل والبحث — محلياً 100% دون إنترنت.</strong>
  </p>
  <p>
    <em>Free, open-source, 100% offline Arabic Book OCR desktop studio in Rust &amp; Tauri v2, powered by <a href="https://huggingface.co/ieasybooks-org/waraqa">Waraqa ONNX</a>.</em>
  </p>

  <p>
    <a href="https://apps.microsoft.com/detail/9NRZGZVFF83W">
      <img src="https://img.shields.io/badge/Microsoft%20Store-Available%20Now-0067b8?style=for-the-badge&logo=microsoft&logoColor=white" alt="Available on Microsoft Store" />
    </a>
    <a href="https://github.com/javamohammed/waraqa-desktop/releases/latest">
      <img src="https://img.shields.io/github/v/release/javamohammed/waraqa-desktop?style=for-the-badge&color=14533f&label=Release" alt="Latest Release" />
    </a>
    <a href="LICENSE">
      <img src="https://img.shields.io/badge/License-Apache--2.0-b45309?style=for-the-badge" alt="Apache-2.0 License" />
    </a>
    <img src="https://img.shields.io/badge/Built%20with-Rust%20%2B%20Tauri%20v2-1c1917?style=for-the-badge&logo=rust&logoColor=white" alt="Rust + Tauri v2" />
    <img src="https://img.shields.io/badge/Platform-Windows%20%7C%20Linux-0f766e?style=for-the-badge" alt="Windows and Linux" />
    <img src="https://img.shields.io/badge/Privacy-100%25%20Offline-166534?style=for-the-badge" alt="100% Offline" />
  </p>

  <p>
    <a href="https://javamohammed.github.io/waraqa-desktop/"><strong>الموقع الرسمي</strong></a>
    &nbsp;•&nbsp;
    <a href="https://github.com/javamohammed/waraqa-desktop/releases/latest"><strong>تحميل أحدث إصدار</strong></a>
    &nbsp;•&nbsp;
    <a href="https://apps.microsoft.com/detail/9NRZGZVFF83W"><strong>Microsoft Store</strong></a>
    &nbsp;•&nbsp;
    <a href="#english-overview"><strong>English</strong></a>
    &nbsp;•&nbsp;
    <a href="https://github.com/javamohammed/waraqa-desktop/issues"><strong>الإبلاغ عن مشكلة</strong></a>
  </p>

  <br />

  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/assets/screenshot-dark-ar.png" />
    <source media="(prefers-color-scheme: light)" srcset="docs/assets/screenshot-convert-ar.png" />
    <img src="docs/assets/screenshot-convert-ar.png" alt="واجهة تطبيق ورقة للتحويل الضوئي للكتب العربية" width="92%" />
  </picture>
</div>

---

<div dir="rtl">

## لماذا تطبيق «ورقة»؟

صُمّم **ورقة** خصيصاً للكتب والمستندات العربية المصوّرة — **الحديثة والتراثية** — ليعمل بالكامل على المعالج المركزي العادي (`CPU`) دون الحاجة إلى بطاقة رسوميات (`GPU`) أو تثبيت `Python` أو رفع ملفاتك إلى أي خادم خارجي.

| الميزة | التفاصيل |
| :--- | :--- |
| **دقة عالية للتراث والعربية المعاصرة** | يحافظ على التشكيل الكامل، والتفريق الدقيق بين (`ي / ى` و`ة / ه`)، والرموز القرآنية والتراثية (`﴾ ﴿ ﷺ`). |
| **الوضع الكامل للكتب التراثية** | تحليل تخطيط بـ 20 فئة لتمييز **المتن**، **الشرح**، **الهوامش**، **العناوين**، **الحواشي**، **الجداول**، وربط **شطري الأبيات الشعرية** تلقائياً. |
| **جاهز للكتب الضخمة** | تصيير سريع عبر `PDFium`، معالجة متوازية، اختيار نطاقات الصفحات، فصل الصفحات المزدوجة تلقائياً (`RTL`)، وإيقاف/استئناف وحفظ تدريجي (`Checkpoint`). |
| **مراجعة جنباً إلى جنب** | معاينة صورة الصفحة المصوّرة بجوار النص المستخرج مع تعديل مباشر وإعادة التصدير بضغطة زر. |
| **خصوصية تامة دون إنترنت** | تشغيل محلي 100% عبر `ONNX Runtime` مع تحقق إلزامي ببصمة `SHA-256` لجميع أوزان النماذج، ودعم الاستيراد المحلي من مجلد بدون إنترنت. |
| **واجهة ثنائية اللغة ومظهران** | واجهة عربية أصيلة (`RTL`) وإنجليزية (`LTR`)، مع تبديل فوري بين الوضع الفاتح والوضع الداكن، وسحب وإفلات للملفات. |

---

## لقطات من واجهة التطبيق

</div>

<table>
  <tr>
    <td align="center" width="50%">
      <img src="docs/assets/screenshot-convert-ar.png" alt="الوضع الفاتح — التحويل والطابور" />
      <br />
      <strong>الوضع الفاتح — طابور التحويل والإعدادات</strong>
    </td>
    <td align="center" width="50%">
      <img src="docs/assets/screenshot-dark-ar.png" alt="الوضع الداكن — التحويل والطابور" />
      <br />
      <strong>الوضع الداكن — واجهة مريحة للعمل الطويل</strong>
    </td>
  </tr>
  <tr>
    <td align="center" colspan="2">
      <img src="docs/assets/screenshot-models-ar.png" alt="إدارة النماذج السبعة وتشخيص المكتبات الأصلية" width="84%" />
      <br />
      <strong>إدارة نماذج Waraqa السبعة مع التحقق بـ SHA-256 والاستيراد المحلي دون إنترنت</strong>
    </td>
  </tr>
</table>

---

<div dir="rtl">

## صيغ التصدير الثمانية المدعومة أصلياً (RTL)

تُبنى جميع المخرجات بلغة **Rust الخالصة** دون أي اعتماديات خارجية، مع ضبط كامل لاتجاه الكتابة العربي (`RTL`):

| الصيغة | الامتداد | المزايا الرئيسية |
| :--- | :---: | :--- |
| **مستند Word** | `.docx` | اتجاه عربي أصيل (`bidi` و`rtl`)، تدفق طبيعي للفقرات، وتنسيق مميّز للعناوين والشعر والحواشي |
| **كتاب إلكتروني EPUB 3** | `.epub` | دعم كامل لتقليب الصفحات من اليمين لليسار (`rtl`) مع فهرس تلقائي وتنسيق قراءة عربي |
| **PDF قابل للبحث** | `.pdf` | يحافظ على صور الصفحات الأصلية مع طبقة نص عربي شفافة دقيقة للبحث والنسخ في Chrome وEdge وAcrobat |
| **ماركداون** | `.md` | عناوين، فواصل صفحات، واقتباسات منظّمة جاهزة لـ Obsidian وNotion وأنظمة التوثيق |
| **صفحة ويب عربية** | `.html` | ملف مستقل جاهز للعرض والطباعة مع فهرس جانبي تلقائي وخطوط عربية واضحة |
| **نص عادي** | `.txt` | نص نظيف مرتّب بترتيب القراءة الطبيعي مع خيار فواصل الصفحات |
| **بيانات مهيكلة** | `.json` | شجرة مستند كاملة (`Document AST`) تشمل الإحداثيات والأدوار الدلالية ونسب الثقة |
| **أسطر JSON** | `.jsonl` | سطر مستقل لكل صفحة لتسهيل الفهرسة وبناء مجموعات البيانات والتدريب |

---

## التحميل والتثبيت

### ويندوز (`Windows 10 / 11 x64`)

مكتبتا `ONNX Runtime` و`PDFium` مدمجتان داخل جميع الحزم ولا تتطلبان أي إعداد إضافي:

| الطريقة | الوصف | الرابط / الأمر |
| :--- | :--- | :--- |
| **Microsoft Store (موصى به)** | حزمة `MSIX` موقّعة رسمياً من مايكروسوفت بدون أي تحذير SmartScreen ومع تحديثات تلقائية | [التثبيت من Microsoft Store (`9NRZGZVFF83W`)](https://apps.microsoft.com/detail/9NRZGZVFF83W) |
| **Winget** | التثبيت والتحديث السريع من سطر الأوامر *(قيد موافقة المشرفين في [#508628](https://github.com/microsoft/winget-pkgs/pull/508628))* | `winget install Waraqa.Desktop` |
| **مثبّت ويندوز (NSIS)** | مثبّت سريع بواجهة عربية وإنجليزية | [تحميل `.exe` من أحدث إصدار](https://github.com/javamohammed/waraqa-desktop/releases/latest) |
| **حزمة MSI / نسخة محمولة** | مثبّت `.msi` أو نسخة `.zip` تعمل مباشرة دون تثبيت | [جميع ملفات الإصدار + `SHA256SUMS.txt`](https://github.com/javamohammed/waraqa-desktop/releases/latest) |

> **ملاحظة حول Windows SmartScreen:** التثبيت عبر **Microsoft Store** موقّع رسمياً من مايكروسوفت دون أي تنبيهات. أما عند تشغيل المثبّت المباشر من GitHub إن ظهر تنبيه SmartScreen، اضغط **مزيد من المعلومات (More info)** ثم **التشغيل على أي حال (Run anyway)**، ويمكنك التحقق من سلامة أي ملف بمقارنة بصمته في `SHA256SUMS.txt`.

### لينكس (`Linux x64`)

تتوفر حزم جاهزة لكل من **AppImage** و**Debian / Ubuntu (`.deb`)** و**Fedora / RHEL (`.rpm`)** في صفحة [GitHub Releases](https://github.com/javamohammed/waraqa-desktop/releases/latest):

</div>

```bash
chmod +x Waraqa_*_amd64.AppImage
./Waraqa_*_amd64.AppImage
```

---

<div dir="rtl">

## نماذج Waraqa المدعومة

يدعم التطبيق جميع نماذج مشروع [ieasybooks-org/waraqa](https://huggingface.co/ieasybooks-org/waraqa) ويحفظها محلياً مع فحص إلزامي ببصمة `SHA-256`:

| النموذج | الحجم | الوظيفة |
| :--- | :---: | :--- |
| `v1.onnx` | ~23 MB | قراءة النصوص العربية بدقة عالية (`FP16`) |
| `v1-int8.onnx` | ~14 MB | قراءة النصوص العربية بسرعة أعلى واستهلاك أقل للذاكرة (`INT8`) |
| `lines.onnx` | ~4.6 MB | كشف الأسطر النصية (`DBNet`) |
| `layout.onnx` | ~164 MB | تحليل تخطيط الكتب التراثية والحديثة (20 فئة) |
| `couplets.onnx` | ~7.3 MB | كشف وربط شطري الأبيات الشعرية |
| `tables.onnx` | ~7.4 MB | تحليل بنية الجداول |
| `english.onnx` | ~7.5 MB | قراءة النصوص الإنجليزية المختلطة |

---

## أداة سطر الأوامر (`waraqa-cli`)

يمكنك تشغيل «ورقة» مباشرة من الطرفية لأتمتة تحويل مكتبات الكتب:

</div>

```bash
# فحص حالة المكتبات الأصلية والنظام
waraqa-cli info

# تحميل حزمة الكتب الكاملة مع التحقق بـ SHA-256
waraqa-cli models download --mode full

# تحويل كتاب PDF مصوّر إلى جميع الصيغ الثمانية بالتوازي
waraqa-cli ocr-pdf book.pdf \
  --mode full \
  --pages "1-20" \
  --workers 2 \
  --page-breaks \
  --formats all \
  --out-dir out/
```

---

<details>
<summary><strong>هيكل المشروع والبناء من المصدر (Workspace &amp; Build from Source)</strong></summary>

### هيكل Cargo Workspace

```text
.
├── crates/
│   ├── ocr-core/     # نواة OCR، مدير النماذج (SHA-256)، محلل layout/couplets، وشجرة Document AST
│   ├── pdf-engine/   # تصيير PDF عبر PDFium، فصل الصفحات RTL، والمعالجة المتوازية مع Checkpoint
│   ├── exporters/    # المصدّرات الثمانية (TXT, MD, HTML, DOCX, EPUB 3, Searchable PDF, JSON, JSONL)
│   └── cli/          # أداة سطر الأوامر waraqa-cli
├── apps/
│   └── desktop/      # تطبيق سطح المكتب (Tauri v2 + React + TypeScript + Vite)
├── packaging/        # ملفات حزم Winget وMicrosoft Store (MSIX)
├── scripts/          # جلب ONNX Runtime وPDFium وبناء النسخ المحمولة وحزم MSIX
├── docs/             # صفحة الهبوط العربية (GitHub Pages) ولقطات الشاشة
└── .github/workflows/release.yml  # بناء وتغليف تلقائي لويندوز ولينكس عبر GitHub Actions
```

### 1. جلب وتجهيز المكتبات الأصلية (`ONNX Runtime` + `PDFium`)

- **Windows:**
  ```powershell
  powershell -ExecutionPolicy Bypass -File scripts\fetch-native-libs.ps1
  ```
- **Linux (Ubuntu / Debian):**
  ```bash
  sudo apt-get install -y libwebkit2gtk-4.1-dev libappindicator3-dev librsvg2-dev patchelf libssl-dev pkg-config
  bash scripts/fetch-native-libs.sh
  ```

### 2. بناء حزم التوزيع النهائية

```bash
cd apps/desktop
npm install
npm run tauri build
```

- لبناء النسخة المحمولة وحزمة Microsoft Store (`MSIX`) على ويندوز:
  ```powershell
  cargo build --release -p waraqa-cli
  powershell -ExecutionPolicy Bypass -File scripts\package-portable-win.ps1
  powershell -ExecutionPolicy Bypass -File scripts\package-msix-win.ps1
  ```

### 3. الفحص والاختبار

```bash
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

</details>

---

## English Overview

**Waraqa Desktop** is a free, open-source, cross-platform desktop application built in **Rust** and **Tauri v2** for **100% offline Arabic OCR** on modern and classical (*turath*) scanned PDF books and images—running entirely on CPU via `ONNX Runtime` and `PDFium`.

* **Full Book & Fast Modes:** Supports all [ieasybooks-org/waraqa](https://huggingface.co/ieasybooks-org/waraqa) ONNX models (`v1`, `v1-int8`, `lines`, `layout` with 20 heritage classes, `couplets` for Arabic poetry, `tables`, and `english`).
* **8 Native RTL Exporters (pure Rust):** `.docx`, `.epub` (EPUB 3 RTL), `.pdf` (Searchable PDF with visually ordered invisible text layer), `.md`, `.html`, `.txt`, `.json`, and `.jsonl`.
* **Built for Large Books:** Multi-threaded PDFium rendering, flexible page ranges, automatic RTL double-page spread splitting, pause/resume/cancel, and append-only JSONL checkpoints.
* **Reproducible Builds:** Official Windows (`.exe`, `.msi`, portable `.zip`) and Linux (`.AppImage`, `.deb`, `.rpm`) releases are built automatically via [GitHub Actions](.github/workflows/release.yml) with `SHA256SUMS.txt`.

---

## Privacy Policy

This program will not transfer any information to other networked systems unless specifically requested by the user or the person installing or operating it.

* **100% Offline Processing:** All PDF rendering, layout analysis, OCR recognition, and document export happen locally on the user's device. No documents, extracted text, analytics, or telemetry are ever transmitted.
* **User-Requested Model Downloads:** Network requests occur only when the user explicitly clicks download in the Models tab (or runs `waraqa-cli models download`) to fetch open-source ONNX weights from Hugging Face (`ieasybooks-org/waraqa`), verified with pinned `SHA-256` checksums.

---

<div align="center">
  <p>
    مرخّص بموجب رخصة <a href="LICENSE">Apache-2.0</a> · يعتمد على نماذج <a href="https://huggingface.co/ieasybooks-org/waraqa">ieasybooks-org/waraqa</a> و<a href="https://v2.tauri.app/">Tauri v2</a> و<a href="https://onnxruntime.ai/">ONNX Runtime</a> و<a href="https://pdfium.googlesource.com/pdfium/">PDFium</a>.
  </p>
</div>
