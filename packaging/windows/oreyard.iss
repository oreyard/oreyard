; The Windows installer, for Inno Setup (https://jrsoftware.org/isinfo.php). Made by
; installer.ps1, which says which version it is and where the program is.

[Setup]
; How Windows recognises Oreyard when a newer version is installed over it. Never change it.
AppId={{003EDE9A-D1BD-4950-A64F-911377E4878F}
AppName=Oreyard
AppVersion={#Version}
AppPublisher=Oreyard
AppPublisherURL=https://github.com/oreyard/oreyard
AppSupportURL=https://github.com/oreyard/oreyard/issues
; Only for the person installing it: no administrator password needed.
PrivilegesRequired=lowest
DefaultDirName={autopf}\Oreyard
; No questions that nobody has an answer to.
DisableDirPage=yes
DisableProgramGroupPage=yes
DisableReadyPage=yes
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
; Windows 10, version 1903.
MinVersion=10.0.18362
; An Oreyard that's open is closed first; it stops its servers and saves their worlds.
CloseApplications=yes
RestartApplications=no
WizardStyle=modern
SetupIconFile=..\..\crates\oreyard-desktop\assets\windows\oreyard.ico
UninstallDisplayIcon={app}\Oreyard.exe
Compression=lzma2/max
SolidCompression=yes
SourceDir=.
OutputDir={#Out}
OutputBaseFilename=Oreyard-{#Version}-Setup

[Tasks]
Name: desktopicon; Description: "{cm:CreateDesktopIcon}"

[Files]
Source: "{#Program}"; DestDir: "{app}"; DestName: "Oreyard.exe"; Flags: ignoreversion
Source: "..\..\crates\oreyard-desktop\assets\logo\oreyard-128.png"; DestDir: "{app}"; DestName: "oreyard.png"
Source: "..\..\LICENSE"; DestDir: "{app}"; DestName: "LICENSE.txt"
Source: "..\..\THIRD-PARTY-LICENSES.txt"; DestDir: "{app}"

[Icons]
Name: "{autoprograms}\Oreyard"; Filename: "{app}\Oreyard.exe"; AppUserModelID: "Oreyard.Desktop"
Name: "{autodesktop}\Oreyard"; Filename: "{app}\Oreyard.exe"; AppUserModelID: "Oreyard.Desktop"; Tasks: desktopicon

[Registry]
; The logo on Oreyard's notifications (the app gives them their name, with the same ID).
Root: HKCU; Subkey: "Software\Classes\AppUserModelId\Oreyard.Desktop"; ValueType: string; ValueName: "IconUri"; ValueData: "{app}\oreyard.png"; Flags: uninsdeletekey

[Run]
Filename: "{app}\Oreyard.exe"; Description: "{cm:LaunchProgram,Oreyard}"; Flags: nowait postinstall skipifsilent
; Oreyard's own "Restart to update" runs this installer quietly with /RELAUNCH=1: open it again.
Filename: "{app}\Oreyard.exe"; Flags: nowait; Check: Relaunch

; Uninstalling leaves the worlds and backups alone: they are in %LOCALAPPDATA%\oreyard, not in
; the program's own folder, and nothing here touches them.

[Code]
function Relaunch: Boolean;
begin
  Result := WizardSilent and (ExpandConstant('{param:relaunch|0}') = '1');
end;
