# Construit l'installeur et la version portable de CueStar pour Windows.
# À lancer depuis la racine du dépôt MediaStar, après `cargo build --release -p cuestar` :
#   powershell -ExecutionPolicy Bypass -File apps\cuestar\packaging\windows\package.ps1
# libmpv-2.dll est pris dans mpv\ à la racine du dépôt (build « mpv-dev » de shinchiro),
# ou à l'endroit donné par -Mpv ; MediaInfo.dll (MediaInfo « DLL » 64 bits de mediaarea.net)
# dans le même dossier, ou à l'endroit donné par -MediaInfo. Inno Setup 6 doit être installé (ISCC.exe).
# Sortie NDI : Processing.NDI.Lib.x64.dll et le contrat de licence du NDI SDK, copiés du NDI SDK
# (Bin\x64 et dossier du SDK) dans ndi\ à la racine du dépôt, ou à l'endroit donné par -Ndi.
# La DLL est livrée à côté de cuestar.exe (installeur et version portable) si elle porte une
# signature valide de NDI et que la licence est là ; sinon le paquet est fait sans NDI.
param(
    [string]$Mpv = "mpv\libmpv-2.dll",
    [string]$MediaInfo = "mpv\MediaInfo.dll",
    [string]$Ndi = "ndi\Processing.NDI.Lib.x64.dll",
    # Ancien paramètre (installeur du NDI Runtime), ignoré : gardé pour l'ancien workflow.
    [string]$NdiRuntime = "",
    [string]$Out = "dist"
)
$ErrorActionPreference = "Stop"

$here = Split-Path -Parent $MyInvocation.MyCommand.Path
$app = Resolve-Path (Join-Path $here "..\..")
$version = (Select-String -Path (Join-Path $app "Cargo.toml") -Pattern '^version\s*=\s*"(.+)"' | Select-Object -First 1).Matches[0].Groups[1].Value
$exe = "target\release\cuestar.exe"
if (-not (Test-Path $exe)) { throw "Introuvable : $exe (lancer cargo build --release -p cuestar)" }
if (-not (Test-Path $Mpv)) { throw "Introuvable : $Mpv (copier libmpv-2.dll du build mpv-dev de shinchiro)" }
if (-not (Test-Path $MediaInfo)) { throw "Introuvable : $MediaInfo (MediaInfo DLL Windows x64 sur mediaarea.net)" }

New-Item -ItemType Directory -Force -Path $Out | Out-Null
$Out = (Resolve-Path $Out).Path
$stage = Join-Path $Out "stage-windows"
if (Test-Path $stage) { Remove-Item -Recurse -Force $stage }
New-Item -ItemType Directory -Force -Path (Join-Path $stage "licences") | Out-Null
Copy-Item $exe $stage
Copy-Item $Mpv (Join-Path $stage "libmpv-2.dll")
Copy-Item $MediaInfo (Join-Path $stage "MediaInfo.dll")
# Nom du build shinchiro utilisé (écrit par le workflow), cité dans les licences.
$build = Join-Path (Split-Path -Parent $Mpv) "mpv-build.txt"
if (Test-Path $build) { Copy-Item $build (Join-Path $stage "licences\mpv-build.txt") }
$miVersion = Join-Path (Split-Path -Parent $MediaInfo) "mediainfo-version.txt"
if (Test-Path $miVersion) { Copy-Item $miVersion (Join-Path $stage "licences\mediainfo-version.txt") }
Copy-Item (Join-Path $here "..\licences\*") (Join-Path $stage "licences") -Recurse

# Bibliothèque NDI : signée par NDI, avec son contrat de licence (obligatoire pour la livrer).
if (Test-Path $Ndi) {
    $sig = Get-AuthenticodeSignature -FilePath $Ndi
    $signer = if ($sig.SignerCertificate) { $sig.SignerCertificate.Subject } else { "" }
    $ndiLicences = @(Get-ChildItem -Path (Split-Path -Parent $Ndi) -File | Where-Object { $_.Name -match "licen[cs]e|EULA" })
    if ($sig.Status -ne "Valid" -or $signer -notmatch "NDI|Vizrt|NewTek") {
        Write-Warning "Bibliothèque NDI ignorée : signature $($sig.Status), signataire « $signer » (attendu : NDI / Vizrt / NewTek)"
    } elseif ($ndiLicences.Count -eq 0) {
        Write-Warning "Bibliothèque NDI ignorée : contrat de licence du NDI SDK absent à côté de $Ndi"
    } else {
        Copy-Item $Ndi (Join-Path $stage "Processing.NDI.Lib.x64.dll")
        New-Item -ItemType Directory -Force -Path (Join-Path $stage "licences\NDI") | Out-Null
        foreach ($l in $ndiLicences) { Copy-Item $l.FullName (Join-Path $stage "licences\NDI") }
        Write-Host "NDI livré (signé par : $signer)"
    }
} else {
    Write-Warning "Pas de bibliothèque NDI ($Ndi) : paquet sans NDI (l'utilisateur pourra installer NDI Tools)"
}

# Version portable : un zip à décompresser n'importe où.
$zip = Join-Path $Out "CueStar-$version-windows-x64-portable.zip"
if (Test-Path $zip) { Remove-Item -Force $zip }
Compress-Archive -Path (Join-Path $stage "*") -DestinationPath $zip
Write-Host "Créé : $zip"

# Installeur
$iscc = (Get-Command ISCC.exe -ErrorAction SilentlyContinue).Source
if (-not $iscc) {
    foreach ($p in @("${env:ProgramFiles(x86)}\Inno Setup 6\ISCC.exe", "$env:ProgramFiles\Inno Setup 6\ISCC.exe", "$env:LOCALAPPDATA\Programs\Inno Setup 6\ISCC.exe")) {
        if (Test-Path $p) { $iscc = $p; break }
    }
}
if (-not $iscc) { throw "Inno Setup 6 introuvable (winget install JRSoftware.InnoSetup)" }
$isccArgs = @("/DVersion=$version", "/DStage=$stage", "/DOutDir=$Out")
& $iscc @isccArgs (Join-Path $here "cuestar.iss")
if ($LASTEXITCODE -ne 0) { throw "ISCC a échoué ($LASTEXITCODE)" }
Write-Host "Créé : $Out\CueStar-$version-windows-x64-setup.exe"
