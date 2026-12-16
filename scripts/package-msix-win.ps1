<#
.SYNOPSIS
    Packages Waraqa Desktop into a Microsoft Store-ready unsigned .msix package.
.DESCRIPTION
    Generates the required MSIX tile/logo PNG assets from apps/desktop/src-tauri/icons/icon.png,
    stages waraqa-desktop.exe + native ONNX Runtime & PDFium DLLs + AppxManifest.xml,
    and invokes Windows SDK makeappx.exe to create dist-releases/Waraqa_<version>_x64.msix.
#>
[CmdletBinding()]
param(
    [string]$Version = "0.1.0.0",
    [string]$OutDir = "dist-releases"
)

$ErrorActionPreference = "Stop"
$RepoRoot = (Resolve-Path (Join-Path $PSScriptRoot "..")).Path
$DesktopExe = Join-Path $RepoRoot "target\release\waraqa-desktop.exe"
$NativeDir = Join-Path $RepoRoot "apps\desktop\src-tauri\resources\native"
$IconSrc = Join-Path $RepoRoot "apps\desktop\src-tauri\icons\icon.png"
$ManifestSrc = Join-Path $RepoRoot "packaging\msix\AppxManifest.xml"

foreach ($required in @($DesktopExe, $IconSrc, $ManifestSrc)) {
    if (-not (Test-Path $required)) {
        throw "Required file missing: $required"
    }
}

$MakeAppx = Get-ChildItem "C:\Program Files (x86)\Windows Kits\10\bin" -Recurse -Filter "makeappx.exe" -ErrorAction SilentlyContinue |
    Where-Object { $_.FullName -like "*\x64\makeappx.exe" } |
    Sort-Object FullName -Descending |
    Select-Object -First 1 -ExpandProperty FullName

if (-not $MakeAppx) {
    throw "Windows SDK makeappx.exe (x64) not found under C:\Program Files (x86)\Windows Kits\10\bin."
}

$OutFullDir = Join-Path $RepoRoot $OutDir
New-Item -ItemType Directory -Force -Path $OutFullDir | Out-Null

$StageDir = Join-Path $OutFullDir "msix-stage-x64"
if (Test-Path $StageDir) {
    Remove-Item -Recurse -Force $StageDir
}
$AssetsDir = Join-Path $StageDir "Assets"
New-Item -ItemType Directory -Force -Path $AssetsDir | Out-Null

# 1. Copy executable, native DLLs, and manifest (with version updated if needed)
Copy-Item $DesktopExe (Join-Path $StageDir "waraqa-desktop.exe")
foreach ($dll in @("onnxruntime.dll", "onnxruntime_providers_shared.dll", "pdfium.dll")) {
    $dllPath = Join-Path $NativeDir $dll
    if (Test-Path $dllPath) {
        Copy-Item $dllPath (Join-Path $StageDir $dll)
    }
}

$ManifestXml = Get-Content -Raw -Encoding UTF8 $ManifestSrc
$ManifestXml = $ManifestXml -creplace '(\s)Version="[^"]+"', "`$1Version=`"$Version`""
$Utf8NoBom = New-Object System.Text.UTF8Encoding($false)
[System.IO.File]::WriteAllText((Join-Path $StageDir "AppxManifest.xml"), $ManifestXml, $Utf8NoBom)

# 2. Generate crisp MSIX visual assets via .NET System.Drawing
Add-Type -AssemblyName System.Drawing

function New-CenteredTilePng {
    param(
        [string]$SourcePath,
        [string]$DestPath,
        [int]$Width,
        [int]$Height,
        [double]$IconRatio = 0.72,
        [string]$BgHex = "#14533f",
        [switch]$Transparent
    )
    $src = [System.Drawing.Image]::FromFile($SourcePath)
    $bmp = New-Object System.Drawing.Bitmap($Width, $Height, [System.Drawing.Imaging.PixelFormat]::Format32bppArgb)
    $g = [System.Drawing.Graphics]::FromImage($bmp)
    $g.SmoothingMode = [System.Drawing.Drawing2D.SmoothingMode]::HighQuality
    $g.InterpolationMode = [System.Drawing.Drawing2D.InterpolationMode]::HighQualityBicubic
    $g.PixelOffsetMode = [System.Drawing.Drawing2D.PixelOffsetMode]::HighQuality

    if ($Transparent) {
        $g.Clear([System.Drawing.Color]::Transparent)
    } else {
        $bgColor = [System.Drawing.ColorTranslator]::FromHtml($BgHex)
        $g.Clear($bgColor)
    }

    $minDim = [Math]::Min($Width, $Height)
    $targetSize = [int][Math]::Round($minDim * $IconRatio)
    $x = [int][Math]::Floor(($Width - $targetSize) / 2.0)
    $y = [int][Math]::Floor(($Height - $targetSize) / 2.0)
    $g.DrawImage($src, $x, $y, $targetSize, $targetSize)

    $bmp.Save($DestPath, [System.Drawing.Imaging.ImageFormat]::Png)
    $g.Dispose()
    $bmp.Dispose()
    $src.Dispose()
}

# Standard Store / MSIX required assets (100% and 200% scales + unplated taskbar icons)
New-CenteredTilePng -SourcePath $IconSrc -DestPath (Join-Path $AssetsDir "StoreLogo.png") -Width 50 -Height 50 -IconRatio 0.84
New-CenteredTilePng -SourcePath $IconSrc -DestPath (Join-Path $AssetsDir "StoreLogo.scale-200.png") -Width 100 -Height 100 -IconRatio 0.84
New-CenteredTilePng -SourcePath $IconSrc -DestPath (Join-Path $AssetsDir "Square44x44Logo.png") -Width 44 -Height 44 -IconRatio 0.84
New-CenteredTilePng -SourcePath $IconSrc -DestPath (Join-Path $AssetsDir "Square44x44Logo.scale-200.png") -Width 88 -Height 88 -IconRatio 0.84
New-CenteredTilePng -SourcePath $IconSrc -DestPath (Join-Path $AssetsDir "Square44x44Logo.targetsize-48_altform-unplated.png") -Width 48 -Height 48 -IconRatio 0.92 -Transparent
New-CenteredTilePng -SourcePath $IconSrc -DestPath (Join-Path $AssetsDir "Square44x44Logo.targetsize-256_altform-unplated.png") -Width 256 -Height 256 -IconRatio 0.92 -Transparent
New-CenteredTilePng -SourcePath $IconSrc -DestPath (Join-Path $AssetsDir "Square150x150Logo.png") -Width 150 -Height 150 -IconRatio 0.66
New-CenteredTilePng -SourcePath $IconSrc -DestPath (Join-Path $AssetsDir "Square150x150Logo.scale-200.png") -Width 300 -Height 300 -IconRatio 0.66
New-CenteredTilePng -SourcePath $IconSrc -DestPath (Join-Path $AssetsDir "Wide310x150Logo.png") -Width 310 -Height 150 -IconRatio 0.64
New-CenteredTilePng -SourcePath $IconSrc -DestPath (Join-Path $AssetsDir "Wide310x150Logo.scale-200.png") -Width 620 -Height 300 -IconRatio 0.64
New-CenteredTilePng -SourcePath $IconSrc -DestPath (Join-Path $AssetsDir "SplashScreen.png") -Width 620 -Height 300 -IconRatio 0.56

# Also export a 300x300 Store Listing Logo PNG next to the MSIX for Partner Center upload
$StoreListingLogo = Join-Path $OutFullDir "Waraqa_StoreLogo_300x300.png"
New-CenteredTilePng -SourcePath $IconSrc -DestPath $StoreListingLogo -Width 300 -Height 300 -IconRatio 0.86

# 3. Generate a single unified resources.pri via makepri.exe (without split .scale-200.pri)
$MakePri = Join-Path (Split-Path $MakeAppx -Parent) "makepri.exe"
if (Test-Path $MakePri) {
    $PriConfig = Join-Path $OutFullDir "priconfig.xml"
    & $MakePri createconfig /cf $PriConfig /dq en-US /o | Out-Null
    if ($LASTEXITCODE -ne 0) {
        throw "makepri createconfig failed with exit code $LASTEXITCODE"
    }
    # Disable split resource packages so all scale assets live in a single resources.pri
    $PriXml = Get-Content -Raw -Encoding UTF8 $PriConfig
    $PriXml = [regex]::Replace($PriXml, '(?s)<packaging>.*?</packaging>', '')
    [System.IO.File]::WriteAllText($PriConfig, $PriXml, $Utf8NoBom)

    & $MakePri new /pr $StageDir /cf $PriConfig /mn (Join-Path $StageDir "AppxManifest.xml") /of (Join-Path $StageDir "resources.pri") /o
    if ($LASTEXITCODE -ne 0) {
        throw "makepri new failed with exit code $LASTEXITCODE"
    }
    Remove-Item -Force $PriConfig -ErrorAction SilentlyContinue
}

# 4. Pack MSIX using makeappx.exe
$MsixOut = Join-Path $OutFullDir "Waraqa_${Version}_x64.msix"
Write-Host "Packing MSIX using $MakeAppx ..."
& $MakeAppx pack /v /o /d $StageDir /p $MsixOut
if ($LASTEXITCODE -ne 0) {
    throw "makeappx.exe failed with exit code $LASTEXITCODE"
}

$MsixItem = Get-Item $MsixOut
Write-Host ("Created MSIX: {0} ({1:N2} MB)" -f $MsixItem.FullName, ($MsixItem.Length / 1MB))
Write-Host ("Created Store Logo: {0}" -f $StoreListingLogo)
