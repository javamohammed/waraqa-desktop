# دليل نشر تطبيق «ورقة» (Waraqa) للعموم

كل ملفات التراخيص، وصفحة الهبوط، ومسار البناء التلقائي لنظامي ويندوز ولينكس، وقوالب Winget أصبحت جاهزة داخل هذا المستودع. اتبع هذه الخطوات القصيرة للنشر الفوري:

---

## الخطوة 1: إنشاء المستودع على GitHub ورفع الكود
1. أنشئ مستودعاً عاماً جديداً (Public) على [github.com/new](https://github.com/new) باسم `waraqa-desktop` (لا تضف README أو LICENSE لأنهما موجودان مسبقاً).
2. نفّذ الأوامر التالية في PowerShell داخل مجلد المشروع:
   ```powershell
   cd e:\_AI\Antigravity\arabic-ocr
   git remote add origin https://github.com/<USERNAME>/waraqa-desktop.git
   git push -u origin main
   ```

---

## الخطوة 2: إطلاق الإصدار الأول تلقائياً لويندوز ولينكس (`v0.1.0`)
```powershell
git tag v0.1.0
git push origin v0.1.0
```
* سيبدأ مسار [release.yml](.github/workflows/release.yml) في GitHub Actions تلقائياً:
  1. يفحص `cargo fmt` و`cargo clippy -D warnings` وجميع الاختبارات الآلية (`20` اختباراً).
  2. يبني حزم **ويندوز x64** (`Waraqa_0.1.0_x64-setup.exe` · `Waraqa_0.1.0_x64_en-US.msi` · `waraqa-v0.1.0-windows-x64-portable.zip` · `waraqa-cli.exe`).
  3. يبني حزم **لينكس x64** (`.AppImage` · `.deb` · `.rpm` · `waraqa-cli`).
  4. يولّد ملف البصمات الأمنية `SHA256SUMS.txt` وينشر تلقائياً صفحة **GitHub Release عامة** بروابط تحميل مباشرة.

---

## الخطوة 3: تفعيل الموقع التعريفي المجاني (GitHub Pages)
1. افتح مستودعك على GitHub ← **Settings** ← **Pages**.
2. تحت **Build and deployment** اختر:
   * Source: `Deploy from a branch`
   * Branch: `main` — Folder: `/docs`
3. اضغط **Save**؛ خلال دقيقة سيصبح موقع التحميل العربي متاحاً على:
   `https://<USERNAME>.github.io/waraqa-desktop/`
   *(تربط الصفحة [docs/index.html](docs/index.html) أزرار التحميل تلقائياً بأحدث إصدار على GitHub Releases دون أي تعديل يدوي).*

---

## الخطوة 4: تفعيل التوقيع الرقمي المجاني من SignPath Foundation (لإزالة تحذير SmartScreen)
تمت تهيئة **سياسة التوقيع** في `README.md` وربط `signpath/github-action-submit-signing-request@v3` تلقائياً داخل `.github/workflows/release.yml`:
1. بعد رفع المستودع العام على GitHub، قدّم طلباً مجانياً في [SignPath Foundation](https://signpath.org/foundation).
2. بعد الموافقة، أضف القيم التالية في إعدادات المستودع على GitHub (**Settings → Secrets and variables → Actions**):
   * **Secret:** `SIGNPATH_API_TOKEN`
   * **Variables:**
     * `SIGNPATH_ORGANIZATION_ID`
     * `SIGNPATH_PROJECT_SLUG`
     * `SIGNPATH_POLICY_SLUG` *(اختياري — الافتراضي `release-signing`)*
3. بمجرد إضافة هذه القيم، سيقوم كل إصدار جديد (`git tag v0.1.1 && git push origin v0.1.1`) بتوقيع ملفات `.exe` و`.msi` و`.zip` تلقائياً قبل نشرها في GitHub Releases.

---

## الخطوة 5: النشر في مدير حزم ويندوز (`winget`) — اختياري
1. بعد نشر `v0.1.0`، انسخ بصمة `SHA-256` لملف `Waraqa_0.1.0_x64-setup.exe` من `SHA256SUMS.txt`.
2. حدّث `<OWNER>/<REPO>` و`<SHA256_FROM_SHA256SUMS_TXT>` في الملفات داخل [packaging/winget/](packaging/winget/).
3. ارفع Pull Request إلى `microsoft/winget-pkgs` ليصبح التثبيت ممكناً عبر:
   ```powershell
   winget install Waraqa.Desktop
   ```
