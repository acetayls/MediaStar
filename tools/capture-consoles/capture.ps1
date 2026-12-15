# Capture du dialogue entre un appareil (console, récepteur HF, processeur) et le PC, sans Wireshark.
#
# Utilise pktmon, intégré à Windows 10 (2004 et plus) et Windows 11 : rien à installer.
# Double-cliquer sur capture.bat (ou : powershell -ExecutionPolicy Bypass -File capture.ps1).
# Le script demande les droits administrateur, puis le nom de l'appareil, son IP, la source
# (façade ou éditeur) et le paramètre étudié. Pendant la capture, chaque phrase tapée + Entrée
# est un repère horodaté (« gain voie 1 : 47 dB ») ; « fin » arrête.
#
# Résultat, dans Documents\captures-consoles\<date> :
#   <nom>.pcapng   la capture (s'ouvre aussi dans Wireshark si besoin)
#   <nom>.reperes.txt   les repères
#   <nom>.txt      la capture décodée par decode.py, repères intercalés (si Python est installé)
param(
    [string]$Appareil, [string]$IP, [string]$Source, [string]$Parametre,
    [string]$Dossier = (Join-Path ([Environment]::GetFolderPath('MyDocuments')) ('captures-consoles\' + (Get-Date -Format 'yyyy-MM-dd')))
)
$ErrorActionPreference = 'Stop'

# Droits administrateur (pktmon les exige) : relance élevée avec les mêmes réponses.
$admin = ([Security.Principal.WindowsPrincipal][Security.Principal.WindowsIdentity]::GetCurrent()).IsInRole(
    [Security.Principal.WindowsBuiltInRole]::Administrator)
if (-not $admin) {
    $a = @('-NoProfile', '-ExecutionPolicy', 'Bypass', '-NoExit', '-File', "`"$PSCommandPath`"")
    foreach ($k in 'Appareil', 'IP', 'Source', 'Parametre', 'Dossier') {
        $v = Get-Variable $k -ValueOnly
        if ($v) { $a += @("-$k", "`"$v`"") }
    }
    Start-Process powershell -Verb RunAs -ArgumentList $a
    exit
}
if (-not (Get-Command pktmon -ErrorAction SilentlyContinue)) {
    Write-Host 'pktmon est introuvable : il faut Windows 10 version 2004 ou plus récent.' -ForegroundColor Red
    exit 1
}

# pktmon écrit ses messages (« non démarré », « accès refusé »…) sur la sortie d'erreur : avec
# $ErrorActionPreference = 'Stop', Windows PowerShell 5.1 en fait une erreur fatale, même pour
# « pktmon stop » quand rien ne tourne. On l'appelle donc en mode « Continue » et on rend le code
# de sortie, que l'appelant juge.
function Pkt {
    $old = $ErrorActionPreference
    $ErrorActionPreference = 'Continue'
    try { & pktmon @args 2>&1 | Out-Null; return $LASTEXITCODE }
    finally { $ErrorActionPreference = $old }
}

function Ask($text, $default) {
    $r = Read-Host "$text$(if ($default) { " [$default]" })"
    if ([string]::IsNullOrWhiteSpace($r)) { $default } else { $r.Trim() }
}
function Clean($s) { ($s -replace '[\\/:*?"<>|]', '-' -replace '\s+', '-').Trim('-') }

Write-Host ''
Write-Host '=== Capture réseau pour OldStar (pktmon) ===' -ForegroundColor Cyan
if (-not $Appareil) { $Appareil = Ask 'Appareil : marque-modèle-fw<version> (ex. yamaha-QL5-fw5.1)' '' }
if (-not $IP) { $IP = Ask "Adresse IP de l'appareil" '' }
if (-not $Source) { $Source = Ask 'Source du geste : facade, editeur, stagemix, inventaire' 'facade' }
if (-not $Parametre) { $Parametre = Ask 'Paramètre étudié (ex. gain-preampli, 48v, hpf-frequence)' '' }
if (-not $IP) { Write-Host "Il faut l'adresse IP." -ForegroundColor Red; exit 1 }

New-Item -ItemType Directory -Force -Path $Dossier | Out-Null
$base = (Get-Date -Format 'yyyyMMdd') + '_' + (Clean $Appareil) + '_' + (Clean $Source) + '_' + (Clean $Parametre)
$nom = $base; $n = 2
while (Test-Path (Join-Path $Dossier "$nom.pcapng")) { $nom = "${base}_$n"; $n++ }
$etl = Join-Path $Dossier "$nom.etl"
$pcap = Join-Path $Dossier "$nom.pcapng"
$rep = Join-Path $Dossier "$nom.reperes.txt"
$txt = Join-Path $Dossier "$nom.txt"

[void](Pkt stop)
[void](Pkt filter remove)
if ((Pkt filter add OldStar -i $IP) -ne 0) { Write-Host "pktmon : filtre refusé pour $IP." -ForegroundColor Red; exit 1 }
if ((Pkt start --capture --comp nics --pkt-size 0 --file-name "$etl") -ne 0) { Write-Host 'pktmon : démarrage de la capture impossible.' -ForegroundColor Red; exit 1 }
"$((Get-Date).ToUniversalTime().ToString('o')) début : $Appareil $IP $Source $Parametre" | Out-File -Encoding utf8 $rep

Write-Host ''
Write-Host "Capture en cours de tout le trafic avec $IP." -ForegroundColor Green
Write-Host "Attendez 5 s sans rien toucher, puis faites les gestes (minimum, maximum, 3 valeurs connues)."
Write-Host "Après chaque geste, tapez ce que vous avez fait puis Entrée. Tapez fin pour arrêter."
try {
    while ($true) {
        $l = Read-Host 'repère'
        if ($l -eq 'fin') { break }
        if (-not [string]::IsNullOrWhiteSpace($l)) {
            "$((Get-Date).ToUniversalTime().ToString('o')) $l" | Out-File -Append -Encoding utf8 $rep
        }
    }
}
finally {
    [void](Pkt stop)
    [void](Pkt filter remove)
}

[void](Pkt etl2pcap "$etl" --out "$pcap")
if (Test-Path $pcap) { Remove-Item $etl } else { Write-Host "Conversion ratée : la capture brute reste dans $etl" -ForegroundColor Red }

$py = Get-Command py, python, python3 -ErrorAction SilentlyContinue | Select-Object -First 1
if ($py -and (Test-Path $pcap)) {
    & $py.Source (Join-Path $PSScriptRoot 'decode.py') "$pcap" "$rep" --out "$txt"
    Write-Host ''
    Get-Content -Encoding UTF8 $txt -Tail 25
}
elseif (-not $py) { Write-Host 'Python introuvable : capture gardée, à décoder plus tard avec decode.py.' }
Write-Host ''
Write-Host "Fichiers : $Dossier\$nom.*" -ForegroundColor Green
