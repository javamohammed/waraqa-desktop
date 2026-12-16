<#
.SYNOPSIS
    Fetches pinned ONNX Runtime (v1.32.0) and PDFium (chromium/8206) Windows x64 shared libraries
    into libs/windows-x64/ for local development and Tauri bundling.
#>
param(
    [string]$OrtVersion = "1.32.0",
    [string]$PdfiumTag = "chromium/8206"
)

$ErrorActionPreference = "Stop"
$ProgressPreference = "SilentlyContinue"
$RepoRoot = Split-Path -Parent $PSScriptRoot
$OutDir = Join-Path $RepoRoot "libs\windows-x64"
$TmpDir = Join-Path $env:TEMP "waraqa-native-libs-win"

New-Item -ItemType Directory -Force -Path $OutDir | Out-Null
if (Test-Path $TmpDir) { Remove-Item -Recurse -Force $TmpDir }
New-Item -ItemType Directory -Force -Path $TmpDir | Out-Null

# 1. ONNX Runtime (CPU, Windows x64)
$OrtDll = Join-Path $OutDir "onnxruntime.dll"
if (-not (Test-Path $OrtDll)) {
    $OrtUrl = "https://github.com/microsoft/onnxruntime/releases/download/v$OrtVersion/onnxruntime-win-x64-$OrtVersion.zip"
    $OrtZip = Join-Path $TmpDir "onnxruntime.zip"
    Write-Host "Downloading ONNX Runtime v$OrtVersion (Windows x64)..."
    & curl.exe -fL --retry 3 $OrtUrl -o $OrtZip
    if ($LASTEXITCODE -ne 0) { throw "Failed to download ONNX Runtime" }
    Expand-Archive -Path $OrtZip -DestinationPath (Join-Path $TmpDir "ort") -Force
    $FoundOrt = Get-ChildItem -Path (Join-Path $TmpDir "ort") -Recurse -Filter "onnxruntime.dll" | Select-Object -First 1
    if (-not $FoundOrt) { throw "onnxruntime.dll not found inside archive" }
    Copy-Item $FoundOrt.FullName -Destination $OrtDll -Force
    $ProvidersDll = Join-Path $FoundOrt.DirectoryName "onnxruntime_providers_shared.dll"
    if (Test-Path $ProvidersDll) {
        Copy-Item $ProvidersDll -Destination (Join-Path $OutDir "onnxruntime_providers_shared.dll") -Force
    }
    Write-Host "Saved: $OrtDll"
} else {
    Write-Host "Already present: $OrtDll"
}

# 2. PDFium (Windows x64)
$PdfiumDll = Join-Path $OutDir "pdfium.dll"
if (-not (Test-Path $PdfiumDll)) {
    $PdfiumUrl = "https://github.com/bblanchon/pdfium-binaries/releases/download/$PdfiumTag/pdfium-win-x64.tgz"
    $PdfiumTgz = Join-Path $TmpDir "pdfium.tgz"
    $PdfiumExtract = Join-Path $TmpDir "pdfium"
    New-Item -ItemType Directory -Force -Path $PdfiumExtract | Out-Null
    Write-Host "Downloading PDFium $PdfiumTag (Windows x64)..."
    & curl.exe -fL --retry 3 $PdfiumUrl -o $PdfiumTgz
    if ($LASTEXITCODE -ne 0) { throw "Failed to download PDFium" }
    tar -xzf $PdfiumTgz -C $PdfiumExtract
    $FoundPdfium = Get-ChildItem -Path $PdfiumExtract -Recurse -Filter "pdfium.dll" | Select-Object -First 1
    if (-not $FoundPdfium) { throw "pdfium.dll not found inside archive" }
    Copy-Item $FoundPdfium.FullName -Destination $PdfiumDll -Force
    Write-Host "Saved: $PdfiumDll"
} else {
    Write-Host "Already present: $PdfiumDll"
}

Remove-Item -Recurse -Force $TmpDir

# 3. Stage native DLLs into Tauri bundle resources for installer packaging
$TauriNativeDir = Join-Path $RepoRoot "apps\desktop\src-tauri\resources\native"
New-Item -ItemType Directory -Force -Path $TauriNativeDir | Out-Null
Copy-Item (Join-Path $OutDir "*.dll") -Destination $TauriNativeDir -Force

Write-Host "Done! Native libraries ready in $OutDir and staged into $TauriNativeDir"
