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
; The `oreyard` command's folder goes on the user's PATH (see [Code]): tell Windows, so that
; new terminals find it without signing out first.
ChangesEnvironment=yes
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
; The `oreyard` command in a terminal: Oreyard.exe itself, started by a small .cmd file that
; waits for it. Only this folder goes on the PATH, so `oreyard` always means the .cmd file.
Source: "oreyard.cmd"; DestDir: "{app}\bin"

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

{ The `oreyard` command's folder, on the user's own PATH (HKCU\Environment, no administrator
  needed): added once when installing (installing again over it, as updates do, finds it there
  already) and taken out when uninstalling. }

const
  EnvironmentKey = 'Environment';

function CommandFolder: String;
begin
  Result := ExpandConstant('{app}\bin');
end;

{ Whether one folder of a PATH is the command's, written in any case, with or without a \ at
  the end. }
function IsCommandFolder(Folder: String): Boolean;
begin
  Folder := Trim(Folder);
  if (Length(Folder) > 1) and (Folder[Length(Folder)] = '\') then
    Folder := Copy(Folder, 1, Length(Folder) - 1);
  Result := CompareText(Folder, CommandFolder) = 0;
end;

{ Goes through a PATH's folders: whether the command's is among them, and the PATH without it. }
function WithoutCommandFolder(Path: String; var Found: Boolean): String;
var
  Rest, Folder: String;
  Split: Integer;
begin
  Result := '';
  Found := False;
  Rest := Path;
  while Rest <> '' do
  begin
    Split := Pos(';', Rest);
    if Split = 0 then
    begin
      Folder := Rest;
      Rest := '';
    end else begin
      Folder := Copy(Rest, 1, Split - 1);
      Rest := Copy(Rest, Split + 1, Length(Rest));
    end;
    if IsCommandFolder(Folder) then
      Found := True
    else if Folder <> '' then
    begin
      if Result <> '' then
        Result := Result + ';';
      Result := Result + Folder;
    end;
  end;
end;

function UserPath: String;
var
  Path: String;
begin
  if not RegQueryStringValue(HKEY_CURRENT_USER, EnvironmentKey, 'Path', Path) then
    Path := '';
  Result := Path;
end;

procedure CurStepChanged(CurStep: TSetupStep);
var
  Path, Others: String;
  Found: Boolean;
begin
  if CurStep <> ssPostInstall then
    Exit;
  Path := UserPath;
  Others := WithoutCommandFolder(Path, Found);
  if Found then
    Exit;
  if (Path <> '') and (Path[Length(Path)] <> ';') then
    Path := Path + ';';
  RegWriteExpandStringValue(HKEY_CURRENT_USER, EnvironmentKey, 'Path', Path + CommandFolder);
end;

procedure CurUninstallStepChanged(CurUninstallStep: TUninstallStep);
var
  Path: String;
  Found: Boolean;
begin
  if CurUninstallStep <> usPostUninstall then
    Exit;
  Path := WithoutCommandFolder(UserPath, Found);
  if not Found then
    Exit;
  if Path = '' then
    RegDeleteValue(HKEY_CURRENT_USER, EnvironmentKey, 'Path')
  else
    RegWriteExpandStringValue(HKEY_CURRENT_USER, EnvironmentKey, 'Path', Path);
end;
