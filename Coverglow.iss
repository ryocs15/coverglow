; Installer for dist\Coverglow.exe  ->  dist\CoverglowSetup.exe. rust\tools\release.ps1 builds both.
; Settings and stats live in %APPDATA%\Coverglow, not in the install folder.

#define AppVersion "2.2.0"

[Setup]
AppId={{52846197-9AA4-4AF0-962C-FC389C3B927B}
AppName=Coverglow
AppVersion={#AppVersion}
AppPublisher=ryocs15
AppPublisherURL=https://github.com/ryocs15/coverglow
DefaultDirName={autopf}\Coverglow
DisableDirPage=no
DisableProgramGroupPage=yes
; per-user by default (no admin prompt); the user can still pick an all-users install
PrivilegesRequired=lowest
PrivilegesRequiredOverridesAllowed=dialog
OutputDir=dist
OutputBaseFilename=CoverglowSetup
SetupIconFile=icon.ico
UninstallDisplayIcon={app}\Coverglow.exe
WizardStyle=modern
Compression=lzma2
SolidCompression=yes
LicenseFile=LICENSE

[Languages]
Name: "en"; MessagesFile: "compiler:Default.isl"
Name: "tr"; MessagesFile: "compiler:Languages\Turkish.isl"
Name: "es"; MessagesFile: "compiler:Languages\Spanish.isl"
Name: "pl"; MessagesFile: "compiler:Languages\Polish.isl"

[CustomMessages]
en.DelData=Also delete your Coverglow settings, stats and listening history?
tr.DelData=Coverglow ayarların, istatistiklerin ve dinleme geçmişin de silinsin mi?
es.DelData=¿Borrar también tus ajustes, estadísticas e historial de escucha de Coverglow?
pl.DelData=Usunąć też ustawienia, statystyki i historię słuchania Coverglow?

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"; Flags: unchecked

[Files]
Source: "dist\Coverglow.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "LICENSE"; DestDir: "{app}\licenses"; DestName: "Coverglow.txt"; Flags: ignoreversion
Source: "fonts\*-OFL.txt"; DestDir: "{app}\licenses"; Flags: ignoreversion
Source: "rust\vendor\freetype\FTL.TXT"; DestDir: "{app}\licenses"; DestName: "FreeType.txt"; Flags: ignoreversion
Source: "rust\THIRD-PARTY.md"; DestDir: "{app}\licenses"; DestName: "Third-party.txt"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\Coverglow"; Filename: "{app}\Coverglow.exe"
Name: "{autodesktop}\Coverglow"; Filename: "{app}\Coverglow.exe"; Tasks: desktopicon

[Run]
Filename: "{app}\Coverglow.exe"; Description: "{cm:LaunchProgram,Coverglow}"; Flags: nowait postinstall skipifsilent
; in-app update (silent, /RELAUNCH=1): start the new version, as the user, not as admin
Filename: "{app}\Coverglow.exe"; Flags: nowait runasoriginaluser; Check: Relaunch

[Code]
function Relaunch: Boolean;
begin
  Result := WizardSilent and (ExpandConstant('{param:RELAUNCH|0}') = '1');
end;

// the widget has no window to close, so stop a running copy before files are replaced or removed
procedure KillApp;
var R: Integer;
begin
  Exec(ExpandConstant('{sys}\taskkill.exe'), '/f /im Coverglow.exe', '', SW_HIDE, ewWaitUntilTerminated, R);
end;

function PrepareToInstall(var NeedsRestart: Boolean): String;
begin
  KillApp;
  Result := '';
end;

procedure CurUninstallStepChanged(CurUninstallStep: TUninstallStep);
begin
  if CurUninstallStep = usUninstall then   // after the user confirmed, before files are removed
    KillApp;
  // the app writes its own startup entry; remove it so Windows doesn't try to launch a deleted exe
  if CurUninstallStep = usPostUninstall then
  begin
    RegDeleteValue(HKCU, 'Software\Microsoft\Windows\CurrentVersion\Run', 'Coverglow');
    // default No (and silent uninstall keeps them), so a reinstall keeps the user's data
    if not UninstallSilent and (MsgBox(CustomMessage('DelData'), mbConfirmation,
        MB_YESNO or MB_DEFBUTTON2) = IDYES) then
      DelTree(ExpandConstant('{userappdata}\Coverglow'), True, True, True);
  end;
end;
