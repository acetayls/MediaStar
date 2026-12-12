; Installeur Windows de CueStar (Inno Setup 6).
; Lancé par package.ps1, qui passe /DVersion=… /DStage=… /DOutDir=… :
;   Stage  : dossier préparé (cuestar.exe, libmpv-2.dll, MediaInfo.dll, licences\)
;   OutDir : dossier où écrire CueStar-<version>-windows-x64-setup.exe
;   NdiRuntime (facultatif) : installeur officiel du NDI Runtime. Il n'est pas copié avec
;   CueStar : il est lancé à part, si la case est cochée, et l'utilisateur y accepte la
;   licence NDI. NDI® is a registered trademark of Vizrt NDI AB (https://ndi.video).

#ifndef Version
  #define Version "0.0.0"
#endif
#ifndef Stage
  #define Stage "..\..\..\..\dist\stage-windows"
#endif
#ifndef OutDir
  #define OutDir "..\..\..\..\dist"
#endif

[Setup]
AppId={{6E2C1A0B-5D7E-4C3B-9A41-C0E5D7A1F3B2}
AppName=CueStar
AppVersion={#Version}
AppVerName=CueStar {#Version}
AppPublisher=Pierrick
AppPublisherURL=https://github.com/acetayls/mediastar
DefaultDirName={autopf}\CueStar
DefaultGroupName=CueStar
DisableProgramGroupPage=yes
; Installation pour tous (droits administrateur) ou pour l'utilisateur seul, au choix.
PrivilegesRequired=admin
PrivilegesRequiredOverridesAllowed=dialog
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0
OutputDir={#OutDir}
OutputBaseFilename=CueStar-{#Version}-windows-x64-setup
SetupIconFile=..\..\assets\icons\cuestar.ico
UninstallDisplayIcon={app}\cuestar.exe
LicenseFile={#Stage}\licences\LICENCE-CueStar.txt
Compression=lzma2/max
SolidCompression=yes
WizardStyle=modern
; Fermer CueStar s'il tourne pendant une mise à jour.
CloseApplications=yes
RestartApplications=no

[Languages]
Name: "fr"; MessagesFile: "compiler:Languages\French.isl"
Name: "en"; MessagesFile: "compiler:Default.isl"

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"; Flags: unchecked
#ifdef NdiRuntime
Name: "ndiruntime"; Description: "{cm:NdiTask}"; GroupDescription: "NDI"; Flags: unchecked; Check: not NdiInstalled
#endif

; Messages en ASCII : le script est lu sans BOM.
[CustomMessages]
fr.NdiTask=Installer le NDI Runtime (pour la sortie NDI, avec sa licence)
en.NdiTask=Install the NDI Runtime (for the NDI output; you will accept the NDI licence)
fr.NdiRun=Installation du NDI Runtime...
en.NdiRun=Installing the NDI Runtime...

[Files]
Source: "{#Stage}\cuestar.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#Stage}\libmpv-2.dll"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#Stage}\MediaInfo.dll"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#Stage}\licences\*"; DestDir: "{app}\licences"; Flags: ignoreversion recursesubdirs
#ifdef NdiRuntime
Source: "{#NdiRuntime}"; DestDir: "{tmp}"; DestName: "NDI-Runtime.exe"; Flags: deleteafterinstall; Tasks: ndiruntime
#endif

[Icons]
Name: "{autoprograms}\CueStar"; Filename: "{app}\cuestar.exe"
Name: "{autodesktop}\CueStar"; Filename: "{app}\cuestar.exe"; Tasks: desktopicon

[Run]
#ifdef NdiRuntime
; Installeur NDI lancé tel quel (il demande lui-même les droits administrateur).
Filename: "{tmp}\NDI-Runtime.exe"; StatusMsg: "{cm:NdiRun}"; Flags: shellexec waituntilterminated; Tasks: ndiruntime
#endif
Filename: "{app}\cuestar.exe"; Description: "{cm:LaunchProgram,CueStar}"; Flags: nowait postinstall skipifsilent

#ifdef NdiRuntime
[Code]
// NDI Runtime ou NDI Tools déjà installés : la case n'est pas proposée.
function NdiInstalled: Boolean;
begin
  Result := (GetEnv('NDI_RUNTIME_DIR_V6') <> '') or (GetEnv('NDI_RUNTIME_DIR_V5') <> '');
end;
#endif
