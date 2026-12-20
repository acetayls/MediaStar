; Installeur Windows de pptStar (Inno Setup 6).
; Lancé avec /DVersion=… /DStage=… /DOutDir=… :
;   Stage  : dossier préparé : pptstar.exe (+ idd\ : le pilote d'écran virtuel, copié de
;            apps\pptstar\packaging\windows\idd)
;   OutDir : dossier où écrire pptStar-<version>-windows-x64-setup.exe
; Le pilote d'écran virtuel (Virtual Display Driver, MIT, signé SignPath Foundation) est une
; tâche cochée par défaut : elle ajoute un moniteur virtuel que pptStar envoie en NDI.

#ifndef Version
  #define Version "0.0.0"
#endif
#ifndef Stage
  #define Stage "..\..\..\..\dist\stage-pptstar"
#endif
#ifndef OutDir
  #define OutDir "..\..\..\..\dist"
#endif

[Setup]
AppId={{B0D7C3A1-4E52-4F6A-8C19-7A3E5D2F9B64}
AppName=pptStar
AppVersion={#Version}
AppVerName=pptStar {#Version}
AppPublisher=Pierrick
DefaultDirName={autopf}\pptStar
DefaultGroupName=pptStar
DisableProgramGroupPage=yes
; Les droits administrateur sont nécessaires pour installer le pilote.
PrivilegesRequired=admin
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0
OutputDir={#OutDir}
OutputBaseFilename=pptStar-{#Version}-windows-x64-setup
SetupIconFile=..\..\assets\icons\pptstar.ico
UninstallDisplayIcon={app}\pptstar.exe
Compression=lzma2/max
SolidCompression=yes
WizardStyle=modern
CloseApplications=yes
RestartApplications=no

[Languages]
Name: "fr"; MessagesFile: "compiler:Languages\French.isl"
Name: "en"; MessagesFile: "compiler:Default.isl"

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"; Flags: unchecked
Name: "idd"; Description: "Installer l'écran virtuel (pilote Virtual Display Driver) / Install the virtual display (Virtual Display Driver)"; GroupDescription: "pptStar :"

[Files]
Source: "{#Stage}\pptstar.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#Stage}\idd\*"; DestDir: "{app}\idd"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\pptStar"; Filename: "{app}\pptstar.exe"
Name: "{autodesktop}\pptStar"; Filename: "{app}\pptstar.exe"; Tasks: desktopicon

[Run]
Filename: "{app}\pptstar.exe"; Parameters: "--idd install ""{app}\idd"""; StatusMsg: "Installation de l'écran virtuel…"; Flags: runhidden waituntilterminated; Tasks: idd
Filename: "{app}\pptstar.exe"; Description: "{cm:LaunchProgram,pptStar}"; Flags: nowait postinstall skipifsilent

[UninstallRun]
Filename: "{app}\pptstar.exe"; Parameters: "--idd remove"; Flags: runhidden waituntilterminated; RunOnceId: "RetirerEcranVirtuel"
