#ifndef AppVersion
#define AppVersion "0.0.0"
#endif
#ifndef NativeVersion
#define NativeVersion "0.0.0"
#endif

#define AppName "Music Overlay"
#define AppPublisher "Music Overlay contributors"
#define AppExeName "MusicSkinOverlay.exe"
#define LicenseDigest GetSHA256OfFile(SourcePath + "..\LICENSE")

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
; Do not inherit v0.3.0 uninstall entries for edited files under _internal.
UninstallLogMode=overwrite

[Languages]
Name: "english"; MessagesFile: "compiler:Default.isl"
Name: "korean"; MessagesFile: "compiler:Languages\Korean.isl"

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"; Flags: unchecked

[Files]
Source: "..\dist\native\MusicSkinOverlay.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\LICENSE"; DestDir: "{app}"; Flags: ignoreversion; Check: CanInstallLicense

[Icons]
Name: "{group}\{#AppName}"; Filename: "{app}\{#AppExeName}"
Name: "{autodesktop}\{#AppName}"; Filename: "{app}\{#AppExeName}"; Tasks: desktopicon

[Run]
Filename: "{app}\{#AppExeName}"; Description: "{cm:LaunchProgram,{#AppName}}"; Flags: nowait postinstall skipifsilent

[Code]
const
  AppKey = 'Software\Microsoft\Windows\CurrentVersion\Uninstall\{5F76C95B-502C-4D82-B76C-65D22E2E35A1}_is1';
var
  LegacyRoot: String;
  Retired: Integer;

// Check every existing directory, including parents of {app}. Never follow
// a junction or symlink into a different tree. Unknown paths fail closed.
function OrdinaryDirectory(Dir: String): Boolean;
var
  Info: TFindRec;
begin
  Result := False;
  if Copy(Dir, 2, 2) <> ':\' then exit;
  while Length(Dir) > 3 do begin
    if not FindFirst(Dir, Info) then exit;
    FindClose(Info);
    if (Info.Attributes and (FILE_ATTRIBUTE_DIRECTORY or FILE_ATTRIBUTE_REPARSE_POINT))
        <> FILE_ATTRIBUTE_DIRECTORY then exit;
    Dir := ExtractFileDir(Dir);
  end;
  Result := Length(Dir) = 3;
end;

function PlainFile(const Path: String; ExpectedSize: Integer): Boolean;
var
  Info: TFindRec;
begin
  Result := False;
  if not FindFirst(Path, Info) then exit;
  FindClose(Info);
  Result := ((Info.Attributes and (FILE_ATTRIBUTE_DIRECTORY or FILE_ATTRIBUTE_REPARSE_POINT
    or FILE_ATTRIBUTE_READONLY or FILE_ATTRIBUTE_SYSTEM)) = 0) and
    (Info.SizeHigh = 0) and (Info.SizeLow = ExpectedSize);
end;

function CanInstallLicense: Boolean;
var
  Path: String;
begin
  Path := ExpandConstant('{app}\LICENSE');
  Result := not FileExists(Path) and not DirExists(Path);
  if Result then exit;
  try
    if PlainFile(Path, {#FileSize(SourcePath + "..\LICENSE")}) then
      Result := CompareText(GetSHA256OfFile(Path), '{#LicenseDigest}') = 0;
  except
    Result := False;
  end;
end;

function PreviousLegacyRoot: String;
var
  Previous, Dir, Version, Root: String;
begin
  Result := '';
  Dir := ExpandConstant('{app}');
  // Read the previous registration before Setup replaces it. A fresh install
  // into a directory containing somebody else's _internal must leave it alone.
  if not RegQueryStringValue(HKLM64, AppKey, 'InstallLocation', Previous) then exit;
  if CompareText(RemoveBackslashUnlessRoot(Previous), Dir) <> 0 then exit;
  Root := AddBackslash(Dir) + '_internal';
  if not OrdinaryDirectory(Root) then exit;
  if not RegQueryStringValue(HKLM64, AppKey, 'DisplayVersion', Version) then exit;
  // An earlier native installer might have replaced the EXE and retained Python.
  if (CompareText(Version, 'v0.3.0') = 0) or (CompareText(Version, '0.3.0') = 0) or
      (FileExists(Root + '\python312.dll') and FileExists(Root + '\base_library.zip')) then
    Result := Root;
end;

procedure RetireFile(const Relative: String; Size: Integer; const Digest: String);
var
  Path, Dir: String;
begin
  Path := LegacyRoot + '\' + Relative;
  Dir := ExtractFileDir(Path);
  try
    if not OrdinaryDirectory(Dir) then exit;
    if not PlainFile(Path, Size) then exit;
    if CompareText(GetSHA256OfFile(Path), Digest) <> 0 then exit;
    if not OrdinaryDirectory(Dir) or not PlainFile(Path, Size) then exit;
    if not DeleteFile(Path) then begin
      Log('Kept an unavailable legacy file: ' + Relative);
      exit;
    end;
    Retired := Retired + 1;
    // Only try parents of files we actually removed. RemoveDir requires an
    // empty directory. Stop at _internal, never remove the installation root.
    while Length(Dir) >= Length(LegacyRoot) do begin
      if not OrdinaryDirectory(Dir) then break;
      if not RemoveDir(Dir) then break;
      Dir := ExtractFileDir(Dir);
    end;
  except
    Log('Skipped legacy file: ' + Relative + ' (' + GetExceptionMessage + ')');
  end;
end;

procedure CurStepChanged(CurStep: TSetupStep);
begin
  if CurStep = ssInstall then
    LegacyRoot := PreviousLegacyRoot;
  if (CurStep = ssDone) and (LegacyRoot <> '') then begin
    #include "legacy-v0.3.0.iss"
    Log(Format('Removed %d unchanged v0.3.0 support files.', [Retired]));
  end;
end;

procedure CurUninstallStepChanged(CurUninstallStep: TUninstallStep);
var
  Cmd: String;
begin
  if (CurUninstallStep = usUninstall) and
     RegQueryStringValue(HKCU, 'Software\Microsoft\Windows\CurrentVersion\Run', 'MusicSkinOverlay', Cmd) and
     (CompareText(Cmd, '"' + ExpandConstant('{app}\{#AppExeName}') + '"') = 0) then
    RegDeleteValue(HKCU, 'Software\Microsoft\Windows\CurrentVersion\Run', 'MusicSkinOverlay');
end;
