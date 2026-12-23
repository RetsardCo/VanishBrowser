; Inno Setup script for Vanish Browser (optional installer builder).
;
; Build the package first:  scripts/make_release.sh
; Then compile this script with Inno Setup 6+ (ISCC.exe scripts\vanish.iss).
; The script is not compiled in this repository because Inno Setup is not
; installed on the build machine. Test the PowerShell installer (install.ps1)
; for a no-dependency per-user install.

#define AppName "Vanish Browser"
#define AppVersion "0.2.2"
#define AppPublisher "Vanish Browser Project"
#define AppExe "VanishBrowser.exe"
#define SourceDir "..\release\VanishBrowser-0.2.2-win64"

[Setup]
AppId={{8E3B6D1C-6B0A-4C2E-9B5E-5D1F0E7A2C11}
AppName={#AppName}
AppVersion={#AppVersion}
AppPublisher={#AppPublisher}
DefaultDirName={autopf}\{#AppName}
DefaultGroupName={#AppName}
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
OutputDir=..\release
OutputBaseFilename=VanishBrowser-{#AppVersion}-setup
Compression=lzma2
SolidCompression=yes
DisableProgramGroupPage=yes
LicenseFile=..\LICENSE
InfoBeforeFile=..\docs\release\INSTALL_NOTES.txt
UninstallDisplayIcon={app}\{#AppExe}
WizardStyle=modern

[Languages]
Name: "english"; MessagesFile: "compiler:Default.isl"

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"; Flags: unchecked

[Files]
Source: "{#SourceDir}\*"; DestDir: "{app}"; Flags: ignoreversion recursesubdirs createallsubdirs

[Icons]
Name: "{group}\{#AppName}"; Filename: "{app}\{#AppExe}"
Name: "{autodesktop}\{#AppName}"; Filename: "{app}\{#AppExe}"; Tasks: desktopicon

[Run]
Filename: "{app}\{#AppExe}"; Description: "Start {#AppName}"; Flags: nowait postinstall skipifsilent

[UninstallDelete]
; Only application files are removed. %LOCALAPPDATA%\Vanish runtime folders and
; user downloads are intentionally left alone (abandoned runtime folders are
; removed at the next start).

[Code]
function InitializeUninstall(): Boolean;
begin
  Result := True;
end;
