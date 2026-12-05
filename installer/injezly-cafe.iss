#ifndef AppVersion
  #define AppVersion "0.2.0-beta.3"
#endif

[Setup]
AppId={{8E7A2D4F-5C91-4B38-9E20-61F4C8A1D3B9}
AppName=Injezly Cafe
AppVersion={#AppVersion}
AppVerName=Injezly Cafe {#AppVersion}
AppPublisher=ABDO-TECK
AppPublisherURL=https://github.com/ABDO-TECK/injezly-cafe-rust
DefaultDirName={autopf}\Injezly Cafe
DefaultGroupName=Injezly Cafe
AllowNoIcons=yes
PrivilegesRequired=admin
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
DisableProgramGroupPage=yes
SetupIconFile=..\crates\cafe-desktop\icons\icon.ico
UninstallDisplayIcon={app}\InjezlyCafe.exe
OutputDir=output
OutputBaseFilename=Injezly-Cafe-{#AppVersion}-Windows-x64-Setup
Compression=lzma2/ultra64
SolidCompression=yes
LZMAUseSeparateProcess=yes
WizardStyle=modern
CloseApplications=yes

[Languages]
Name: "english"; MessagesFile: "compiler:Default.isl"
#ifdef HAS_ARABIC
Name: "arabic"; MessagesFile: "compiler:Languages\Arabic.isl"
#endif

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"

[Dirs]
Name: "{commonappdata}\InjezlyCafe"; Permissions: users-full
Name: "{commonappdata}\InjezlyCafe\backups"; Permissions: users-full

[Files]
Source: "staging\*"; DestDir: "{app}"; Flags: ignoreversion recursesubdirs createallsubdirs
Source: "prereqs\vc_redist.x64.exe"; DestDir: "{tmp}"; Flags: deleteafterinstall; Check: NeedsVcRedist
Source: "prereqs\MicrosoftEdgeWebview2Setup.exe"; DestDir: "{tmp}"; Flags: deleteafterinstall; Check: NeedsWebView2

[Icons]
Name: "{group}\Injezly Cafe"; Filename: "{app}\InjezlyCafe.exe"; IconFilename: "{app}\InjezlyCafe.exe"
Name: "{group}\Injezly Cafe LAN Server"; Filename: "{app}\cafe-server.exe"; IconFilename: "{app}\cafe-server.exe"
Name: "{group}\{cm:UninstallProgram,Injezly Cafe}"; Filename: "{uninstallexe}"
Name: "{autodesktop}\Injezly Cafe"; Filename: "{app}\InjezlyCafe.exe"; IconFilename: "{app}\InjezlyCafe.exe"; Tasks: desktopicon

[Run]
Filename: "{tmp}\vc_redist.x64.exe"; Parameters: "/install /quiet /norestart"; StatusMsg: "Installing Visual C++ 2015-2022 Redistributable (x64)..."; Check: NeedsVcRedist; Flags: waituntilterminated
Filename: "{tmp}\MicrosoftEdgeWebview2Setup.exe"; Parameters: "/silent /install"; StatusMsg: "Installing Microsoft Edge WebView2 Runtime..."; Check: NeedsWebView2; Flags: waituntilterminated
Filename: "netsh.exe"; Parameters: "advfirewall firewall delete rule name=""Injezly Cafe LAN Server"""; Flags: runhidden waituntilterminated
Filename: "netsh.exe"; Parameters: "advfirewall firewall add rule name=""Injezly Cafe LAN Server"" dir=in action=allow protocol=TCP localport=8080"; StatusMsg: "Configuring Windows Firewall for LAN Server..."; Flags: runhidden waituntilterminated
Filename: "powershell.exe"; Parameters: "-NoProfile -ExecutionPolicy Bypass -File ""{app}\scripts\init-db.ps1"" -StopAfterInit"; StatusMsg: "Initializing local PostgreSQL 16 database..."; Flags: runhidden waituntilterminated runasoriginaluser
Filename: "{app}\InjezlyCafe.exe"; Description: "{cm:LaunchProgram,Injezly Cafe}"; Flags: nowait postinstall skipifsilent runasoriginaluser

[UninstallRun]
Filename: "netsh.exe"; Parameters: "advfirewall firewall delete rule name=""Injezly Cafe LAN Server"""; Flags: runhidden waituntilterminated; RunOnceId: "RemoveInjezlyFirewallRule"

[UninstallDelete]
Type: filesandordirs; Name: "{commonappdata}\InjezlyCafe"
Type: filesandordirs; Name: "{localappdata}\InjezlyCafe"
Type: filesandordirs; Name: "{localappdata}\com.injezly.cafe"
Type: filesandordirs; Name: "C:\InjezlyCafeData"
Type: filesandordirs; Name: "{app}"

[Code]
function NeedsVcRedist(): Boolean;
var
  Installed, Major, Minor: Cardinal;
begin
  Result := True;
  if RegQueryDWordValue(HKLM64, 'SOFTWARE\Microsoft\VisualStudio\14.0\VC\Runtimes\x64', 'Installed', Installed) and (Installed = 1) then
  begin
    if RegQueryDWordValue(HKLM64, 'SOFTWARE\Microsoft\VisualStudio\14.0\VC\Runtimes\x64', 'Major', Major) and
       RegQueryDWordValue(HKLM64, 'SOFTWARE\Microsoft\VisualStudio\14.0\VC\Runtimes\x64', 'Minor', Minor) then
    begin
      if (Major > 14) or ((Major = 14) and (Minor >= 38)) then
      begin
        Result := False;
        Exit;
      end;
    end;
  end;
end;

function NeedsWebView2(): Boolean;
var
  Version: String;
begin
  Result := True;
  if RegQueryStringValue(HKLM64, 'SOFTWARE\WOW6432Node\Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}', 'pv', Version) then
  begin
    if (Version <> '') and (Version <> '0.0.0.0') then
    begin
      Result := False;
      Exit;
    end;
  end;
  if RegQueryStringValue(HKLM, 'SOFTWARE\Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}', 'pv', Version) then
  begin
    if (Version <> '') and (Version <> '0.0.0.0') then
    begin
      Result := False;
      Exit;
    end;
  end;
  if RegQueryStringValue(HKCU, 'SOFTWARE\Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}', 'pv', Version) then
  begin
    if (Version <> '') and (Version <> '0.0.0.0') then
    begin
      Result := False;
      Exit;
    end;
  end;
end;

procedure StopLocalProcesses();
var
  StopScript: String;
  ResultCode: Integer;
begin
  StopScript := ExpandConstant('{app}\scripts\stop-db.ps1');
  if FileExists(StopScript) then
  begin
    Exec('powershell.exe', '-NoProfile -ExecutionPolicy Bypass -File "' + StopScript + '"', '', SW_HIDE, ewWaitUntilTerminated, ResultCode);
  end;
end;

function PrepareToInstall(var NeedsRestart: Boolean): String;
begin
  StopLocalProcesses();
  Result := '';
end;

procedure CurUninstallStepChanged(CurUninstallStep: TUninstallStep);
begin
  if CurUninstallStep = usUninstall then
  begin
    StopLocalProcesses();
  end;
end;
