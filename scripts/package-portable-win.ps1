<#
.SYNOPSIS
    Packages a self-contained portable Windows x64 ZIP archive for Waraqa (ورقة)
    containing waraqa-desktop.exe, waraqa-cli.exe, ONNX Runtime, and PDFium DLLs.
#>
param(
    [string]$Version = "0.1.0"
)

$ErrorActionPreference = "Stop"
$RepoRoot = Split-Path -Parent $PSScriptRoot
$ReleaseDir = Join-Path $RepoRoot "target\release"
$NativeDir = Join-Path $RepoRoot "libs\windows-x64"
$DistDir = Join-Path $RepoRoot "dist-releases"
$StageDir = Join-Path $DistDir "waraqa-v$Version-windows-x64-portable"
$ZipPath = "$StageDir.zip"

$DesktopExe = Join-Path $ReleaseDir "waraqa-desktop.exe"
$CliExe = Join-Path $ReleaseDir "waraqa-cli.exe"
if (-not (Test-Path $DesktopExe)) { throw "Missing $DesktopExe — build desktop first." }
if (-not (Test-Path $CliExe)) { throw "Missing $CliExe — build CLI first." }
if (-not (Test-Path (Join-Path $NativeDir "onnxruntime.dll"))) { throw "Missing native DLLs — run scripts/fetch-native-libs.ps1 first." }

if (Test-Path $StageDir) { Remove-Item -Recurse -Force $StageDir }
if (Test-Path $ZipPath) { Remove-Item -Force $ZipPath }
New-Item -ItemType Directory -Force -Path $StageDir | Out-Null

Copy-Item $DesktopExe -Destination $StageDir -Force
Copy-Item $CliExe -Destination $StageDir -Force
Copy-Item (Join-Path $NativeDir "*.dll") -Destination $StageDir -Force

$ReadmeContent = @"
ورقة (Waraqa) v$Version — النسخة المحمولة لويندوز (Windows x64 Portable)
======================================================================

التشغيل الفوري:
1. انقر مرتين على waraqa-desktop.exe لفتح التطبيق الرسومي مباشرة.
2. لا حاجة لأي تثبيت إضافي (مكتبتا ONNX Runtime و PDFium مدمجتان بجوار البرنامج).
3. عند التشغيل الأول، افتح تبويب «إدارة النماذج» لتحميل نماذج Waraqa (أو استيرادها محلياً دون إنترنت).

أداة سطر الأوامر (CLI):
  waraqa-cli.exe info
  waraqa-cli.exe models download --mode full
  waraqa-cli.exe ocr-pdf book.pdf --mode full --formats all --out-dir out
"@
[System.IO.File]::WriteAllText((Join-Path $StageDir "README-AR.txt"), $ReadmeContent, [System.Text.UTF8Encoding]::new($true))

Compress-Archive -Path "$StageDir\*" -DestinationPath $ZipPath -CompressionLevel Optimal
Remove-Item -Recurse -Force $StageDir

$ZipInfo = Get-Item $ZipPath
Write-Host ("Created portable archive: {0} ({1:N2} MB)" -f $ZipInfo.FullName, ($ZipInfo.Length / 1MB))
