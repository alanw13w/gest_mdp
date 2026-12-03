; Assistant d'installation de Gest MDP (Inno Setup 6).
;
; Ne pas compiler ce fichier directement : lancer installer\construire.ps1,
; qui compile l'exe en mode release puis passe la version de Cargo.toml
; (/DAppVersion=…) au compilateur Inno Setup.
;
; Résultat : target\installateur\Gest-MDP-setup.exe

#ifndef AppVersion
  #error Lancer installer\construire.ps1 (la version vient de Cargo.toml)
#endif

#define AppName "Gest MDP"
#define AppExe "gest_mdp.exe"

[Setup]
; Identifiant fixe : les versions suivantes remplaceront celle-ci au lieu de
; s'installer à côté. NE PAS le changer.
AppId={{763BA51A-C1F7-401C-96D6-24E4CF58A4F9}
AppName={#AppName}
AppVersion={#AppVersion}
AppVerName={#AppName} {#AppVersion}
AppPublisher=Gest MDP (projet de découverte)
VersionInfoVersion={#AppVersion}
VersionInfoDescription=Installation de {#AppName}

; Installation pour l'utilisateur seul par défaut (pas de droits
; administrateur) ; l'assistant propose aussi « pour tous les utilisateurs ».
PrivilegesRequired=lowest
PrivilegesRequiredOverridesAllowed=dialog
DefaultDirName={autopf}\{#AppName}
DisableProgramGroupPage=yes

; L'exe est compilé pour Windows 10/11 64 bits.
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0

WizardStyle=modern
SetupIconFile=..\assets\gest_mdp.ico
UninstallDisplayIcon={app}\{#AppExe}
UninstallDisplayName={#AppName}
InfoBeforeFile=avant-installation.txt
; Gest MDP ouvert pendant une mise à jour : proposer de le fermer.
CloseApplications=yes

OutputDir=..\target\installateur
OutputBaseFilename=Gest-MDP-setup
Compression=lzma2/max
SolidCompression=yes

[Languages]
Name: "francais"; MessagesFile: "compiler:Languages\French.isl"

[Tasks]
Name: "bureau"; Description: "Créer une icône sur le &bureau"; GroupDescription: "Raccourcis :"; Flags: unchecked

[Files]
Source: "..\target\release\{#AppExe}"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\README.md"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\CHANGELOG.md"; DestDir: "{app}"; Flags: ignoreversion
; Licence des polices Atkinson Hyperlegible, intégrées à l'exe (OFL : la
; licence doit accompagner le logiciel).
Source: "..\assets\polices\OFL.txt"; DestDir: "{app}\licences"; DestName: "Atkinson-Hyperlegible-OFL.txt"; Flags: ignoreversion
Source: "..\assets\polices\OFL-Mono.txt"; DestDir: "{app}\licences"; DestName: "Atkinson-Hyperlegible-Mono-OFL.txt"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\{#AppName}"; Filename: "{app}\{#AppExe}"
Name: "{autodesktop}\{#AppName}"; Filename: "{app}\{#AppExe}"; Tasks: bureau

[Run]
Filename: "{app}\{#AppExe}"; Description: "Lancer {#AppName}"; Flags: nowait postinstall skipifsilent

; La désinstallation laisse %APPDATA%\Gest MDP (liste des bases récentes,
; thème : aucun mot de passe) et, bien sûr, les bases .kdbx de l'utilisateur.
