# ورقة (Waraqa Desktop OCR)

تطبيق مكتبي مفتوح المصدر بلغة **Rust** (يعمل على **Windows** و **Linux**) لتحويل ملفات PDF العربية المصورة (الحديثة والتراثية) إلى صيغ متعددة بالاعتماد على نموذج **[Waraqa](https://huggingface.co/ieasybooks-org/waraqa)** محلياً بالكامل (100% Offline على المعالج المركزي CPU دون الحاجة لـ GPU أو Python).

## المميزات الرئيسية

* **الوضع الكامل للكتب + الوضع السريع:**
  * يدعم جميع نماذج Waraqa (`v1.onnx` FP16، `v1-int8.onnx` INT8، `lines.onnx`، `layout.onnx` بـ 20 فئة للكتب التراثية: المتن، الشرح، الهوامش، العناوين، الحواشي، الجداول، و`couplets.onnx` لربط شطري الأبيات الشعرية).
* **معالجة متوازية آمنة للكتب الضخمة:**
  * تصيير PDF عالي الدقة عبر `PDFium`، نطاقات صفحات مرنة (`1-10, 15`)، فصل الصفحات المزدوجة تلقائياً بترتيب القراءة العربي (`RTL`)، إيقاف مؤقت/استئناف/إلغاء، وحفظ التقدم التدريجي (`JSONL Checkpoint`).
* **تصدير أصلي لـ 8 صيغ عربية (RTL) بلغة Rust الخالصة:**
  * `TXT (.txt)` · `Markdown (.md)` · `HTML (.html)` · `Word (.docx)` (مع `<w:bidi/>` و`<w:rtl/>` وتدفق طبيعي للفقرات) · `EPUB 3 (.epub)` (`page-progression-direction="rtl"` وفهرس تلقائي) · `Searchable PDF (.pdf)` (بطبقة نص عربي شفاف متوافق بصرياً مع Chrome/Edge/Acrobat) · `JSON` · `JSONL`.
* **واجهة سطح مكتب حديثة (`Tauri v2`):**
  * سحب وإفلات أصلي، طابور معالجة دفعية، مراجعة وتعديل النص العربي جنباً إلى جنب مع الصفحة المصورة، إدارة كاملة للنماذج مع الاستيراد المحلي دون إنترنت، وتبديل فوري بين العربية/الإنجليزية والوضع الفاتح/الداكن.

## هيكل المشروع (Cargo Workspace)

```text
.
├── crates/
│   ├── ocr-core/     # نواة OCR، مدير النماذج SHA-256، محلل layout/couplets، وشجرة Document AST
│   ├── pdf-engine/   # قراءة وتصيير PDF عبر PDFium، فصل الصفحات RTL، والمعالجة المتوازية مع Checkpoint
│   ├── exporters/    # المصدّرات الثمانية (TXT, MD, HTML, DOCX, EPUB 3, Searchable PDF, JSON/JSONL)
│   └── cli/          # أداة سطر الأوامر waraqa-cli
├── apps/
│   └── desktop/      # تطبيق سطح المكتب (Tauri v2 + React + TypeScript + Vite)
├── scripts/          # جلب وتجهيز ONNX Runtime وPDFium لويندوز ولينكس وبناء النسخة المحمولة
└── .github/workflows/release.yml  # بناء وتغليف تلقائي لويندوز ولينكس عبر GitHub Actions
```

## البناء والتغليف المحلي

### 1. جلب وتجهيز المكتبات الأصلية (`ONNX Runtime` + `PDFium`)
- **Windows:**
  ```powershell
  powershell -ExecutionPolicy Bypass -File scripts\fetch-native-libs.ps1
  ```
- **Linux:**
  ```bash
  sudo apt-get install -y libwebkit2gtk-4.1-dev libappindicator3-dev librsvg2-dev patchelf libssl-dev pkg-config
  bash scripts/fetch-native-libs.sh
  ```

### 2. بناء حزم التوزيع النهائية
- **مثبّتات سطح المكتب (`.exe` NSIS + `.msi` على ويندوز، و`.AppImage` / `.deb` / `.rpm` على لينكس):**
  ```bash
  cd apps/desktop
  npm install
  npm run tauri build
  ```
- **النسخة المحمولة لويندوز (Portable `.zip`):**
  ```powershell
  cargo build --release -p waraqa-cli
  powershell -ExecutionPolicy Bypass -File scripts\package-portable-win.ps1
  ```

### 3. استخدام أداة سطر الأوامر (`waraqa-cli`)
```bash
waraqa-cli info
waraqa-cli models download --mode full
waraqa-cli ocr-pdf book.pdf --mode full --pages "1-20" --workers 2 --page-breaks --formats all --out-dir out/
```

### 4. الفحص والاختبار
```bash
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

---

## سياسة توقيع الكود والخصوصية (Code Signing Policy & Privacy)

> Free code signing on Windows is provided by [SignPath.io](https://signpath.io/), certificate by [SignPath Foundation](https://signpath.org/).

* **الخصوصية (Privacy Policy):** يعمل تطبيق **ورقة** محلياً بنسبة 100% على جهاز المستخدم، ولا يرسل أي ملفات أو نصوص أو بيانات تتبع (Zero Telemetry) إلى أي خادم خارجي. الاتصال الشبكي الوحيد يكون بناءً على طلب المستخدم الصريح لتحميل أوزان نموذج `ieasybooks-org/waraqa` من Hugging Face مع التحقق الإلزامي ببصمة `SHA-256`.
* **بناء الإصدارات (Trusted Build System):** تُبنى جميع الإصدارات الرسمية آلياً من الكود المصدري المفتوح عبر GitHub Actions ([.github/workflows/release.yml](.github/workflows/release.yml)) ولا تُرفع أي ملفات تنفيذية مبنية محلياً.
* **أدوار الفريق (Team Roles):** يتولى مالك المستودع (Committer / Maintainer) مراجعة الكود واعتماد وسوم الإصدارات (`v*`) وطلبات التوقيع عبر SignPath.

