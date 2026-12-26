; Lumen's installer. Built by tools\package.ps1, which passes /DVersion and /DStage (the
; folder holding lumen.exe, lumen-agent.exe and README.txt). By hand:
;   "C:\Program Files (x86)\Inno Setup 6\ISCC.exe" /DVersion=0.6.7 /DStage=C:\...\dist\lumen-0.6.7 /Odist tools\lumen.iss
;
; Per user, no admin: %LOCALAPPDATA%\Programs\Lumen. A Start menu entry. The uninstaller
; leaves the person's data (%APPDATA%\Lumen) unless they say to delete it. When WebView2 is
; missing, Microsoft's Evergreen bootstrapper is fetched and run.
;
; Lumen's own update runs it with /SILENT /reopen=1 /waitpid=<Lumen's pid> /DIR=<where it is>:
; wait for that Lumen to be gone, replace the files, start the new one.
; /DScratch makes a copy for tests: no Start menu, no uninstaller, nothing in the registry.

#ifndef Version
  #define Version "0.0.0"
#endif
#ifndef Stage
  #error Pass /DStage=<folder with lumen.exe>
#endif

[Setup]
AppId={{6E2C2B1A-5D7F-4C1B-9A3E-4B8F2D6C1A70}
AppName=Lumen
AppVersion={#Version}
AppPublisher=zemo
AppPublisherURL=https://portfolio.mremoji47.workers.dev/
DefaultDirName={localappdata}\Programs\Lumen
DefaultGroupName=Lumen
DisableProgramGroupPage=yes
DisableDirPage=yes
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0
OutputBaseFilename=lumen-{#Version}-setup
SetupIconFile=..\assets\lumen.ico
UninstallDisplayIcon={app}\lumen.exe
Compression=lzma2/max
SolidCompression=yes
WizardStyle=modern
CloseApplications=yes
#ifdef Scratch
Uninstallable=no
CreateUninstallRegKey=no
#endif

[Files]
Source: "{#Stage}\lumen.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#Stage}\lumen-agent.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#Stage}\README.txt"; DestDir: "{app}"; Flags: ignoreversion isreadme

#ifndef Scratch
[UninstallDelete]
Type: files; Name: "{app}\lumen-agent*.old.exe"

[Icons]
Name: "{userprograms}\Lumen"; Filename: "{app}\lumen.exe"
Name: "{userdesktop}\Lumen"; Filename: "{app}\lumen.exe"; Tasks: desktopicon
#endif

[Tasks]
Name: "desktopicon"; Description: "A desktop shortcut"; Flags: unchecked

[Run]
Filename: "{app}\lumen.exe"; Description: "Start Lumen"; Flags: nowait postinstall skipifsilent
Filename: "{app}\lumen.exe"; Flags: nowait; Check: Reopen

[Code]
const
  WebView2Client = 'Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}';
  Bootstrapper = 'https://go.microsoft.com/fwlink/p/?LinkId=2124703';
  AgentExe = 'lumen-agent.exe';
  AgentOld = 'lumen-agent.old.exe';
  Synchronize = $00100000;

var
  Done: Boolean;
  Home: String;

function OpenProcess(Access: DWORD; Inherit: BOOL; Pid: DWORD): THandle; external 'OpenProcess@kernel32.dll stdcall';
function WaitForSingleObject(H: THandle; Ms: DWORD): DWORD; external 'WaitForSingleObject@kernel32.dll stdcall';
function CloseHandle(H: THandle): BOOL; external 'CloseHandle@kernel32.dll stdcall';

function Reopen(): Boolean;
begin
  Result := ExpandConstant('{param:reopen|0}') = '1';
end;

{ An agent keeps its bridge running, and Windows will not write over a running exe. It will
  rename one: the agent goes on with the old file and gets the new one at its next start. }
function PrepareToInstall(var NeedsRestart: Boolean): String;
var
  H: THandle;
  Pid: Integer;
begin
  Result := '';
  Pid := StrToIntDef(ExpandConstant('{param:waitpid|0}'), 0);
  if Pid > 0 then
  begin
    H := OpenProcess(Synchronize, False, Pid);
    if H <> 0 then
    begin
      WaitForSingleObject(H, 30000);
      CloseHandle(H);
    end;
  end;
  Home := ExpandConstant('{app}\');
  if FileExists(Home + AgentExe) then
  begin
    DeleteFile(Home + AgentOld);
    if FileExists(Home + AgentOld) then
      RenameFile(Home + AgentOld, Home + 'lumen-agent.' + GetDateTimeString('yyyymmddhhnnss', #0, #0) + '.old.exe');
    RenameFile(Home + AgentExe, Home + AgentOld);
  end;
end;

{ An update that failed must not leave the person without a browser, or an agent without its bridge. }
procedure DeinitializeSetup();
var
  Code: Integer;
begin
  if Done then
    exit;
  if (Home <> '') and not FileExists(Home + AgentExe) then
    RenameFile(Home + AgentOld, Home + AgentExe);
  if Home = '' then
    Home := ExpandConstant('{param:dir|}') + '\';
  if Reopen() and (Home <> '\') then
    Exec(Home + 'lumen.exe', '', Home, SW_SHOWNORMAL, ewNoWait, Code);
end;

{ The WebView2 Runtime is here: machine-wide or for this user, with a real version. }
function HasWebView2(): Boolean;
var
  V: String;
begin
  Result :=
    (RegQueryStringValue(HKLM, 'SOFTWARE\WOW6432Node\' + WebView2Client, 'pv', V) and (V <> '') and (V <> '0.0.0.0')) or
    (RegQueryStringValue(HKLM, 'SOFTWARE\' + WebView2Client, 'pv', V) and (V <> '') and (V <> '0.0.0.0')) or
    (RegQueryStringValue(HKCU, 'Software\' + WebView2Client, 'pv', V) and (V <> '') and (V <> '0.0.0.0'));
end;

{ After the files: no WebView2, fetch Microsoft's bootstrapper and let it install the runtime. }
procedure CurStepChanged(CurStep: TSetupStep);
var
  Code: Integer;
begin
  if CurStep = ssPostInstall then
  begin
    Done := True;
    DelTree(ExpandConstant('{app}\lumen-agent*.old.exe'), False, True, False);
  end;
  if (CurStep = ssPostInstall) and not HasWebView2() then
  begin
    WizardForm.StatusLabel.Caption := 'Installing Microsoft WebView2...';
    try
      DownloadTemporaryFile(Bootstrapper, 'MicrosoftEdgeWebview2Setup.exe', '', nil);
      Exec(ExpandConstant('{tmp}\MicrosoftEdgeWebview2Setup.exe'), '/silent /install', '', SW_HIDE, ewWaitUntilTerminated, Code);
    except
      MsgBox('WebView2 could not be downloaded. Lumen will offer the download page when it starts.', mbInformation, MB_OK);
    end;
  end;
end;

{ The person's data stays unless they say otherwise. }
procedure CurUninstallStepChanged(CurUninstallStep: TUninstallStep);
begin
  if (CurUninstallStep = usPostUninstall) and not UninstallSilent() then
    if MsgBox('Also delete your Lumen data (settings, history, bookmarks)?' #13#10 + ExpandConstant('{userappdata}\Lumen'),
              mbConfirmation, MB_YESNO or MB_DEFBUTTON2) = IDYES then
      DelTree(ExpandConstant('{userappdata}\Lumen'), True, True, True);
end;
