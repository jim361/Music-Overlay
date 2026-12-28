#ifndef AppVersion
#define AppVersion "0.0.0"
#endif
#ifndef NativeVersion
#define NativeVersion "0.0.0"
#endif

#define AppName "Music Overlay"
#define AppPublisher "Music Overlay contributors"
#define AppExeName "MusicSkinOverlay.exe"

[Setup]
AppId={{5F76C95B-502C-4D82-B76C-65D22E2E35A1}
AppName={#AppName}
AppVersion={#AppVersion}
VersionInfoVersion={#NativeVersion}.0
VersionInfoProductVersion={#NativeVersion}.0
VersionInfoProductTextVersion={#NativeVersion}
AppPublisher={#AppPublisher}
DefaultDirName={autopf}\{#AppName}
DefaultGroupName={#AppName}
DisableProgramGroupPage=yes
OutputDir=..\artifacts
OutputBaseFilename=MusicOverlaySetup-{#AppVersion}-win-x64
Compression=lzma2
SolidCompression=yes
WizardStyle=modern
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
SetupIconFile=..\assets\app_icon.ico
UninstallDisplayIcon={app}\{#AppExeName}

[Languages]
Name: "english"; MessagesFile: "compiler:Default.isl"
Name: "korean"; MessagesFile: "compiler:Languages\Korean.isl"

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"; Flags: unchecked

[Files]
Source: "..\dist\native\MusicSkinOverlay.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\LICENSE"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{group}\{#AppName}"; Filename: "{app}\{#AppExeName}"
Name: "{autodesktop}\{#AppName}"; Filename: "{app}\{#AppExeName}"; Tasks: desktopicon

[Run]
Filename: "{app}\{#AppExeName}"; Description: "{cm:LaunchProgram,{#AppName}}"; Flags: nowait postinstall skipifsilent

[Code]
procedure CurUninstallStepChanged(CurUninstallStep: TUninstallStep);
var
  Cmd: String;
begin
  if (CurUninstallStep = usUninstall) and
     RegQueryStringValue(HKCU, 'Software\Microsoft\Windows\CurrentVersion\Run', 'MusicSkinOverlay', Cmd) and
     (CompareText(Cmd, '"' + ExpandConstant('{app}\{#AppExeName}') + '"') = 0) then
    RegDeleteValue(HKCU, 'Software\Microsoft\Windows\CurrentVersion\Run', 'MusicSkinOverlay');
end;
