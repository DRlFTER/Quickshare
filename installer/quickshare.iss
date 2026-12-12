; The setup program. Build it with scripts/package.ps1, which passes the version.
;
; It installs for the whole PC (needed for the firewall rule). Running it with
; /CURRENTUSER installs for one user without administrator rights, and without
; the firewall rule.

#ifndef Version
  #error Pass /DVersion=x.y.z, or use scripts/package.ps1
#endif

#define AppName "Quick Share"
#define AppExe "quickshare.exe"

[Setup]
; Identifies the app across versions: never change it
AppId={{BBCAE56D-E42D-47B5-A094-2B631FF0C56D}
AppName={#AppName}
AppVersion={#Version}
AppVerName={#AppName} {#Version}
AppPublisher=Quick Share for Windows contributors
AppPublisherURL=https://github.com/DRlFTER/Quickshare
AppSupportURL=https://github.com/DRlFTER/Quickshare/issues
VersionInfoVersion={#Version}
DefaultDirName={autopf}\{#AppName}
DisableProgramGroupPage=yes
DisableDirPage=auto
PrivilegesRequired=admin
PrivilegesRequiredOverridesAllowed=commandline
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0
OutputDir=..\dist
OutputBaseFilename=QuickShare-v{#Version}-windows-x64-setup
SetupIconFile=..\app\icons\icon.ico
UninstallDisplayIcon={app}\{#AppExe}
UninstallDisplayName={#AppName}
Compression=lzma2/max
SolidCompression=yes
WizardStyle=modern

[Tasks]
Name: "startup"; Description: "Start Quick Share when I sign in"
Name: "explorer"; Description: "Add ""Send with Quick Share"" to Explorer's right-click menu"
Name: "firewall"; Description: "Allow phones on the local network through Windows Firewall"; Check: IsAdminInstallMode
Name: "desktopicon"; Description: "Create a desktop shortcut"; Flags: unchecked

[Files]
Source: "..\target\release\{#AppExe}"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\LICENSE"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\NOTICE.md"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\README.md"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\dist\THIRD-PARTY-LICENSES.txt"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\{#AppName}"; Filename: "{app}\{#AppExe}"
Name: "{autodesktop}\{#AppName}"; Filename: "{app}\{#AppExe}"; Tasks: desktopicon

[Run]
; The app sets these up itself, so they match the tray menu's options
Filename: "{app}\{#AppExe}"; Parameters: "--register-startup"; Tasks: startup; Flags: runasoriginaluser runhidden waituntilterminated
Filename: "{app}\{#AppExe}"; Parameters: "--register-explorer"; Tasks: explorer; Flags: runasoriginaluser runhidden waituntilterminated
Filename: "{app}\{#AppExe}"; Parameters: "--allow-firewall"; Tasks: firewall; Flags: runhidden waituntilterminated; StatusMsg: "Allowing Quick Share through the firewall..."
Filename: "{app}\{#AppExe}"; Description: "Open {#AppName}"; Flags: runasoriginaluser nowait postinstall skipifsilent

[Code]
{ A running copy keeps its .exe locked }
procedure QuitApp();
var
  Code: Integer;
  Exe: String;
begin
  Exe := ExpandConstant('{app}\{#AppExe}');
  if FileExists(Exe) then
    Exec(Exe, '--quit', '', SW_HIDE, ewWaitUntilTerminated, Code);
end;

function PrepareToInstall(var NeedsRestart: Boolean): String;
begin
  QuitApp();
  Result := '';
end;

{ Whether a registry value points into the folder being removed, and not at
  another copy of the app, such as a portable one }
function PointsHere(Key, Name: String): Boolean;
var
  Value: String;
begin
  Result := RegQueryStringValue(HKCU, Key, Name, Value)
    and (Pos(Lowercase(ExpandConstant('{app}\')), Lowercase(Value)) > 0);
end;

procedure CurUninstallStepChanged(CurUninstallStep: TUninstallStep);
var
  Code: Integer;
begin
  if CurUninstallStep <> usUninstall then
    exit;
  QuitApp();
  { The settings in HKCU\Software\QuickShare stay, for a later install }
  if PointsHere('Software\Microsoft\Windows\CurrentVersion\Run', 'QuickShare') then
    RegDeleteValue(HKCU, 'Software\Microsoft\Windows\CurrentVersion\Run', 'QuickShare');
  if PointsHere('Software\Classes\*\shell\QuickShare\command', '') then
    RegDeleteKeyIncludingSubkeys(HKCU, 'Software\Classes\*\shell\QuickShare');
  { Also the rule added by the app's own Allow button }
  if IsAdminInstallMode then
    Exec(ExpandConstant('{sys}\netsh.exe'),
      ExpandConstant('advfirewall firewall delete rule name=all dir=in program="{app}\{#AppExe}"'),
      '', SW_HIDE, ewWaitUntilTerminated, Code);
end;
