; The installer streamers download: `iscc installer.iss` after `cargo build --release`, which makes
; target/installer/Deadlock-Tooltips-Setup.exe. For the current user only, so it needs no admin rights.

#define App "Deadlock Tooltips"
#define Exe "target\release\deadlock-tooltips.exe"
; From the exe, so they can't differ.
#define Version GetVersionNumbersString(Exe)
#define Version Copy(Version, 1, RPos(".", Version) - 1)
#define Page "https://github.com/Sleepingtree/twitch-deadlock-hover-info"
#define Run "Software\Microsoft\Windows\CurrentVersion\Run"

[Setup]
; Never change it: it's how Windows knows that a newer one is the same app (src/win.rs too).
AppId=Deadlock Tooltips
AppName={#App}
AppVersion={#Version}
AppPublisher=Sleepingtree
AppPublisherURL={#Page}
AppSupportURL={#Page}/issues
VersionInfoVersion={#Version}
LicenseFile=..\LICENSE
PrivilegesRequired=lowest
DefaultDirName={autopf}\{#App}
DisableProgramGroupPage=yes
DisableDirPage=auto
; What the app holds while it runs (src/win.rs): asks to quit it first.
AppMutex={#App}
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0.17763
SetupIconFile=icon.ico
UninstallDisplayIcon={app}\{#App}.exe
WizardStyle=modern
OutputDir=target\installer
OutputBaseFilename=Deadlock-Tooltips-Setup

[Tasks]
Name: startup; Description: "Start with &Windows (it stays next to the clock and sleeps until you play)"
Name: desktop; Description: "Add a shortcut to the &desktop"; Flags: unchecked

[Files]
Source: "{#Exe}"; DestDir: "{app}"; DestName: "{#App}.exe"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\{#App}"; Filename: "{app}\{#App}.exe"
Name: "{autodesktop}\{#App}"; Filename: "{app}\{#App}.exe"; Tasks: desktop

[InstallDelete]
Type: files; Name: "{autodesktop}\{#App}.lnk"; Tasks: not desktop

[Registry]
; The same entry as the switch in the app's window, which may have changed it since.
Root: HKCU; Subkey: "{#Run}"; ValueName: "{#App}"; ValueType: string; ValueData: """{app}\{#App}.exe"""; Tasks: startup
Root: HKCU; Subkey: "{#Run}"; ValueName: "{#App}"; ValueType: none; Flags: deletevalue; Tasks: not startup
Root: HKCU; Subkey: "{#Run}"; ValueName: "{#App}"; ValueType: none; Flags: uninsdeletevalue

[Run]
Filename: "{app}\{#App}.exe"; Description: "Open {#App}"; Flags: nowait postinstall skipifsilent

[UninstallDelete]
; What an update leaves beside the app, and the app's settings and login.
Type: files; Name: "{app}\{#App}.old.exe"
Type: files; Name: "{app}\{#App}.update"
Type: files; Name: "{app}\{#App}.started"
Type: filesandordirs; Name: "{localappdata}\{#App}"

[Code]
var
  Asked: Boolean;

// Installed over an older one, the boxes start as things are now: the switch in the app's window, and
// whether the shortcut is still there.
procedure CurPageChanged(Page: Integer);
begin
  if (Page = wpSelectTasks) and not Asked then
  begin
    Asked := True;
    if FileExists(ExpandConstant('{app}\{#App}.exe')) then
    begin
      WizardForm.TasksList.Checked[0] := RegValueExists(HKCU, '{#Run}', '{#App}');
      WizardForm.TasksList.Checked[1] := FileExists(ExpandConstant('{autodesktop}\{#App}.lnk'));
    end;
  end;
end;
