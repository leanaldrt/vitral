; Vitral Windows installer (Inno Setup). Build the portable bundle first
; (scripts/build-windows.ps1), then compile with ISCC.exe (Inno Setup 6):
;   & "$env:LOCALAPPDATA\Programs\Inno Setup 6\ISCC.exe" installer\vitral.iss
; Output: dist\Vitral-Setup-x86_64.exe (per-user install, no admin needed).
; The installer registers Vitral in Windows Default Apps capabilities so it
; can be chosen as the default player in Settings. Only the optional task
; "defaults" makes it open videos, music and images, and Windows still keeps the apps
; that the user picked by hand until they are changed in Settings. Settings and the downloaded subtitle
; model under %LOCALAPPDATA%\vitral are kept across uninstalls.
; SPDX-License-Identifier: GPL-3.0-or-later

#define MyAppName "Vitral"
#define MyAppVersion "0.4.0"
#define MyAppPublisher "Leandro"
#define MyAppExeName "vitral.exe"
; The class in thumbnailer/src/com.rs, and the name Windows gives to thumbnail
; handlers. The first brace is doubled because Inno Setup reads "{" as a constant.
#define ThumbnailsClass "{{6D0A7C52-3E0B-4C1F-9C39-5B1E8F2A47D6}"
#define ThumbnailsKey "{{E357FCCD-A995-4576-B01F-234630154E96}"

; File types that Explorer shows with the pictures of Vitral, and those that the
; task "defaults" opens with it.
#dim ThumbnailTypes[49] {"mp4", "mkv", "webm", "avi", "mov", "m4v", "ts", "m2ts", "mts", "mpg", "mpeg", "ogv", "ogm", "flv", "f4v", "wmv", "3gp", "divx", "vob", "rm", "rmvb", "asf", "mxf", "dv", "h264", "hevc", "av1", "ivf", "tiff", "tif", "webp", "avif", "jxl", "svg", "qoi", "exr", "dpx", "hdr", "heic", "heif", "jp2", "j2k", "pnm", "ppm", "pgm", "pbm", "tga", "xpm", "xbm"}
#dim DefaultTypes[83] {"m3u8", "m3u", "mp4", "mkv", "webm", "avi", "mov", "m4v", "ts", "m2ts", "mts", "mpg", "mpeg", "ogv", "ogm", "flv", "f4v", "wmv", "3gp", "divx", "vob", "rm", "rmvb", "asf", "mxf", "dv", "h264", "hevc", "av1", "ivf", "png", "jpg", "jpeg", "webp", "avif", "jxl", "tiff", "tif", "bmp", "gif", "svg", "qoi", "exr", "dpx", "hdr", "heic", "heif", "ico", "jfif", "jp2", "j2k", "pnm", "ppm", "pgm", "pbm", "tga", "xpm", "xbm", "mp3", "flac", "opus", "ogg", "oga", "m4a", "aac", "wav", "wma", "ape", "dsf", "dff", "alac", "aiff", "aif", "mka", "ac3", "dts", "amr", "au", "wv", "mpc", "tta", "m4b", "svgz"}
#define Index 0

[Setup]
AppId={{85698BF4-0515-4FD3-9B42-AC3CD7821BE1}
AppName={#MyAppName}
AppVersion={#MyAppVersion}
AppPublisher={#MyAppPublisher}
DefaultDirName={localappdata}\Programs\Vitral
DefaultGroupName=Vitral
PrivilegesRequired=lowest
OutputDir=..\dist
OutputBaseFilename=Vitral-Setup-x86_64
Compression=lzma2
SolidCompression=yes
WizardStyle=modern
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
UninstallDisplayIcon={app}\{#MyAppExeName}
ChangesAssociations=yes

[Languages]
Name: "spanish"; MessagesFile: "compiler:Languages\Spanish.isl"

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"; Flags: unchecked
Name: "defaults"; Description: "Abrir los videos, la música y las imágenes con Vitral"; Flags: unchecked

[InstallDelete]
; Earlier versions made their previews with this program.
Type: files; Name: "{app}\ffmpeg.exe"

[Files]
Source: "..\dist\vitral-windows-x64\*"; DestDir: "{app}"; Excludes: "\yt-dlp.exe"; Flags: ignoreversion recursesubdirs createallsubdirs
; Vitral keeps it up to date by itself: a newer one that is already there stays.
Source: "..\dist\vitral-windows-x64\yt-dlp.exe"; DestDir: "{app}"

[UninstallDelete]
; Left by an update of yt-dlp.
Type: files; Name: "{app}\yt-dlp.exe.old"
Type: files; Name: "{app}\yt-dlp.exe.new"

[Icons]
Name: "{group}\{#MyAppName}"; Filename: "{app}\{#MyAppExeName}"
Name: "{group}\{cm:UninstallProgram,{#MyAppName}}"; Filename: "{uninstallexe}"
Name: "{autodesktop}\{#MyAppName}"; Filename: "{app}\{#MyAppExeName}"; Tasks: desktopicon

[Registry]
; Uninstalling deletes all of this, so no file type keeps pointing at Vitral. The
; values under an extension are deleted in code, which leaves those of other apps.
Root: HKCU; Subkey: "Software\Vitral"; Flags: uninsdeletekeyifempty
; ProgID and open command (single shared ProgID for all media extensions)
Root: HKCU; Subkey: "Software\Classes\Vitral.Media"; ValueType: string; ValueName: ""; ValueData: "Vitral Media"; Flags: uninsdeletekey
Root: HKCU; Subkey: "Software\Classes\Vitral.Media\DefaultIcon"; ValueType: string; ValueName: ""; ValueData: "{app}\{#MyAppExeName},0"
; The small icon over each thumbnail. Windows turns it off for images unless the
; app that opens them asks for it.
Root: HKCU; Subkey: "Software\Classes\Vitral.Media"; ValueType: string; ValueName: "TypeOverlay"; ValueData: "{app}\{#MyAppExeName},0"
Root: HKCU; Subkey: "Software\Classes\Vitral.Media\shell\open\command"; ValueType: string; ValueName: ""; ValueData: """{app}\{#MyAppExeName}"" ""%1"""
; Explorer pictures. Windows makes its own only for the formats it can decode,
; which leaves out AV1 and VP9 videos and many images; this one uses the same
; engine as the app. Images that Windows knows keep its own pictures.
Root: HKCU; Subkey: "Software\Classes\CLSID\{#ThumbnailsClass}"; ValueType: string; ValueName: ""; ValueData: "Vitral thumbnails"; Flags: uninsdeletekey
Root: HKCU; Subkey: "Software\Classes\CLSID\{#ThumbnailsClass}\InprocServer32"; ValueType: string; ValueName: ""; ValueData: "{app}\vitral_thumbnails.dll"
Root: HKCU; Subkey: "Software\Classes\CLSID\{#ThumbnailsClass}\InprocServer32"; ValueType: string; ValueName: "ThreadingModel"; ValueData: "Both"
; They go under the extension itself, which Windows reads before
; SystemFileAssociations and before the handler of its own. A handler that
; another app registered there for this user stays.
#sub ThumbnailEntry
Root: HKCU; Subkey: "Software\Classes\.{#ThumbnailTypes[Index]}"; Flags: uninsdeletekeyifempty
Root: HKCU; Subkey: "Software\Classes\.{#ThumbnailTypes[Index]}\ShellEx"; Flags: uninsdeletekeyifempty
Root: HKCU; Subkey: "Software\Classes\.{#ThumbnailTypes[Index]}\ShellEx\{#ThumbnailsKey}"; ValueType: string; ValueName: ""; ValueData: "{#ThumbnailsClass}"; Check: IsFree('.{#ThumbnailTypes[Index]}\ShellEx\{#ThumbnailsKey}', '{#ThumbnailsClass}')
#endsub
#for {Index = 0; Index < DimOf(ThumbnailTypes); Index++} ThumbnailEntry
; Applies where the user has not picked an app in Settings.
#sub DefaultEntry
Root: HKCU; Subkey: "Software\Classes\.{#DefaultTypes[Index]}"; ValueType: string; ValueName: ""; ValueData: "Vitral.Media"; Tasks: defaults; Check: IsFree('.{#DefaultTypes[Index]}', 'Vitral.Media'); Flags: uninsdeletekeyifempty
#endsub
#for {Index = 0; Index < DimOf(DefaultTypes); Index++} DefaultEntry
; Capabilities: registering here makes Vitral appear in Settings > Default apps
Root: HKCU; Subkey: "Software\Vitral\Capabilities"; ValueType: string; ValueName: "ApplicationName"; ValueData: "Vitral"; Flags: uninsdeletekey
Root: HKCU; Subkey: "Software\Vitral\Capabilities"; ValueType: string; ValueName: "ApplicationDescription"; ValueData: "Video, audio and image player with a folder playlist and local automatic subtitles"
Root: HKCU; Subkey: "Software\RegisteredApplications"; ValueType: string; ValueName: "Vitral"; ValueData: "Software\Vitral\Capabilities"; Flags: uninsdeletevalue
Root: HKCU; Subkey: "Software\Vitral\Capabilities\FileAssociations"; ValueType: string; ValueName: ".m3u8"; ValueData: "Vitral.Media"
Root: HKCU; Subkey: "Software\Vitral\Capabilities\FileAssociations"; ValueType: string; ValueName: ".m3u"; ValueData: "Vitral.Media"
Root: HKCU; Subkey: "Software\Vitral\Capabilities\FileAssociations"; ValueType: string; ValueName: ".mp4"; ValueData: "Vitral.Media"
Root: HKCU; Subkey: "Software\Vitral\Capabilities\FileAssociations"; ValueType: string; ValueName: ".mkv"; ValueData: "Vitral.Media"
Root: HKCU; Subkey: "Software\Vitral\Capabilities\FileAssociations"; ValueType: string; ValueName: ".webm"; ValueData: "Vitral.Media"
Root: HKCU; Subkey: "Software\Vitral\Capabilities\FileAssociations"; ValueType: string; ValueName: ".avi"; ValueData: "Vitral.Media"
Root: HKCU; Subkey: "Software\Vitral\Capabilities\FileAssociations"; ValueType: string; ValueName: ".mov"; ValueData: "Vitral.Media"
Root: HKCU; Subkey: "Software\Vitral\Capabilities\FileAssociations"; ValueType: string; ValueName: ".m4v"; ValueData: "Vitral.Media"
Root: HKCU; Subkey: "Software\Vitral\Capabilities\FileAssociations"; ValueType: string; ValueName: ".ts"; ValueData: "Vitral.Media"
Root: HKCU; Subkey: "Software\Vitral\Capabilities\FileAssociations"; ValueType: string; ValueName: ".m2ts"; ValueData: "Vitral.Media"
Root: HKCU; Subkey: "Software\Vitral\Capabilities\FileAssociations"; ValueType: string; ValueName: ".mpg"; ValueData: "Vitral.Media"
Root: HKCU; Subkey: "Software\Vitral\Capabilities\FileAssociations"; ValueType: string; ValueName: ".mpeg"; ValueData: "Vitral.Media"
Root: HKCU; Subkey: "Software\Vitral\Capabilities\FileAssociations"; ValueType: string; ValueName: ".ogv"; ValueData: "Vitral.Media"
Root: HKCU; Subkey: "Software\Vitral\Capabilities\FileAssociations"; ValueType: string; ValueName: ".flv"; ValueData: "Vitral.Media"
Root: HKCU; Subkey: "Software\Vitral\Capabilities\FileAssociations"; ValueType: string; ValueName: ".wmv"; ValueData: "Vitral.Media"
Root: HKCU; Subkey: "Software\Vitral\Capabilities\FileAssociations"; ValueType: string; ValueName: ".3gp"; ValueData: "Vitral.Media"
Root: HKCU; Subkey: "Software\Vitral\Capabilities\FileAssociations"; ValueType: string; ValueName: ".divx"; ValueData: "Vitral.Media"
Root: HKCU; Subkey: "Software\Vitral\Capabilities\FileAssociations"; ValueType: string; ValueName: ".vob"; ValueData: "Vitral.Media"
Root: HKCU; Subkey: "Software\Vitral\Capabilities\FileAssociations"; ValueType: string; ValueName: ".rm"; ValueData: "Vitral.Media"
Root: HKCU; Subkey: "Software\Vitral\Capabilities\FileAssociations"; ValueType: string; ValueName: ".rmvb"; ValueData: "Vitral.Media"
Root: HKCU; Subkey: "Software\Vitral\Capabilities\FileAssociations"; ValueType: string; ValueName: ".asf"; ValueData: "Vitral.Media"
Root: HKCU; Subkey: "Software\Vitral\Capabilities\FileAssociations"; ValueType: string; ValueName: ".mxf"; ValueData: "Vitral.Media"
Root: HKCU; Subkey: "Software\Vitral\Capabilities\FileAssociations"; ValueType: string; ValueName: ".mts"; ValueData: "Vitral.Media"
Root: HKCU; Subkey: "Software\Vitral\Capabilities\FileAssociations"; ValueType: string; ValueName: ".f4v"; ValueData: "Vitral.Media"
Root: HKCU; Subkey: "Software\Vitral\Capabilities\FileAssociations"; ValueType: string; ValueName: ".ogm"; ValueData: "Vitral.Media"
Root: HKCU; Subkey: "Software\Vitral\Capabilities\FileAssociations"; ValueType: string; ValueName: ".dv"; ValueData: "Vitral.Media"
Root: HKCU; Subkey: "Software\Vitral\Capabilities\FileAssociations"; ValueType: string; ValueName: ".h264"; ValueData: "Vitral.Media"
Root: HKCU; Subkey: "Software\Vitral\Capabilities\FileAssociations"; ValueType: string; ValueName: ".hevc"; ValueData: "Vitral.Media"
Root: HKCU; Subkey: "Software\Vitral\Capabilities\FileAssociations"; ValueType: string; ValueName: ".av1"; ValueData: "Vitral.Media"
Root: HKCU; Subkey: "Software\Vitral\Capabilities\FileAssociations"; ValueType: string; ValueName: ".ivf"; ValueData: "Vitral.Media"
Root: HKCU; Subkey: "Software\Vitral\Capabilities\FileAssociations"; ValueType: string; ValueName: ".mp3"; ValueData: "Vitral.Media"
Root: HKCU; Subkey: "Software\Vitral\Capabilities\FileAssociations"; ValueType: string; ValueName: ".flac"; ValueData: "Vitral.Media"
Root: HKCU; Subkey: "Software\Vitral\Capabilities\FileAssociations"; ValueType: string; ValueName: ".opus"; ValueData: "Vitral.Media"
Root: HKCU; Subkey: "Software\Vitral\Capabilities\FileAssociations"; ValueType: string; ValueName: ".ogg"; ValueData: "Vitral.Media"
Root: HKCU; Subkey: "Software\Vitral\Capabilities\FileAssociations"; ValueType: string; ValueName: ".oga"; ValueData: "Vitral.Media"
Root: HKCU; Subkey: "Software\Vitral\Capabilities\FileAssociations"; ValueType: string; ValueName: ".m4a"; ValueData: "Vitral.Media"
Root: HKCU; Subkey: "Software\Vitral\Capabilities\FileAssociations"; ValueType: string; ValueName: ".aac"; ValueData: "Vitral.Media"
Root: HKCU; Subkey: "Software\Vitral\Capabilities\FileAssociations"; ValueType: string; ValueName: ".wav"; ValueData: "Vitral.Media"
Root: HKCU; Subkey: "Software\Vitral\Capabilities\FileAssociations"; ValueType: string; ValueName: ".wma"; ValueData: "Vitral.Media"
Root: HKCU; Subkey: "Software\Vitral\Capabilities\FileAssociations"; ValueType: string; ValueName: ".ape"; ValueData: "Vitral.Media"
Root: HKCU; Subkey: "Software\Vitral\Capabilities\FileAssociations"; ValueType: string; ValueName: ".dsf"; ValueData: "Vitral.Media"
Root: HKCU; Subkey: "Software\Vitral\Capabilities\FileAssociations"; ValueType: string; ValueName: ".dff"; ValueData: "Vitral.Media"
Root: HKCU; Subkey: "Software\Vitral\Capabilities\FileAssociations"; ValueType: string; ValueName: ".alac"; ValueData: "Vitral.Media"
Root: HKCU; Subkey: "Software\Vitral\Capabilities\FileAssociations"; ValueType: string; ValueName: ".aiff"; ValueData: "Vitral.Media"
Root: HKCU; Subkey: "Software\Vitral\Capabilities\FileAssociations"; ValueType: string; ValueName: ".aif"; ValueData: "Vitral.Media"
Root: HKCU; Subkey: "Software\Vitral\Capabilities\FileAssociations"; ValueType: string; ValueName: ".mka"; ValueData: "Vitral.Media"
Root: HKCU; Subkey: "Software\Vitral\Capabilities\FileAssociations"; ValueType: string; ValueName: ".ac3"; ValueData: "Vitral.Media"
Root: HKCU; Subkey: "Software\Vitral\Capabilities\FileAssociations"; ValueType: string; ValueName: ".dts"; ValueData: "Vitral.Media"
Root: HKCU; Subkey: "Software\Vitral\Capabilities\FileAssociations"; ValueType: string; ValueName: ".amr"; ValueData: "Vitral.Media"
Root: HKCU; Subkey: "Software\Vitral\Capabilities\FileAssociations"; ValueType: string; ValueName: ".au"; ValueData: "Vitral.Media"
Root: HKCU; Subkey: "Software\Vitral\Capabilities\FileAssociations"; ValueType: string; ValueName: ".wv"; ValueData: "Vitral.Media"
Root: HKCU; Subkey: "Software\Vitral\Capabilities\FileAssociations"; ValueType: string; ValueName: ".mpc"; ValueData: "Vitral.Media"
Root: HKCU; Subkey: "Software\Vitral\Capabilities\FileAssociations"; ValueType: string; ValueName: ".tta"; ValueData: "Vitral.Media"
Root: HKCU; Subkey: "Software\Vitral\Capabilities\FileAssociations"; ValueType: string; ValueName: ".m4b"; ValueData: "Vitral.Media"
Root: HKCU; Subkey: "Software\Vitral\Capabilities\FileAssociations"; ValueType: string; ValueName: ".png"; ValueData: "Vitral.Media"
Root: HKCU; Subkey: "Software\Vitral\Capabilities\FileAssociations"; ValueType: string; ValueName: ".jpg"; ValueData: "Vitral.Media"
Root: HKCU; Subkey: "Software\Vitral\Capabilities\FileAssociations"; ValueType: string; ValueName: ".jpeg"; ValueData: "Vitral.Media"
Root: HKCU; Subkey: "Software\Vitral\Capabilities\FileAssociations"; ValueType: string; ValueName: ".webp"; ValueData: "Vitral.Media"
Root: HKCU; Subkey: "Software\Vitral\Capabilities\FileAssociations"; ValueType: string; ValueName: ".avif"; ValueData: "Vitral.Media"
Root: HKCU; Subkey: "Software\Vitral\Capabilities\FileAssociations"; ValueType: string; ValueName: ".jxl"; ValueData: "Vitral.Media"
Root: HKCU; Subkey: "Software\Vitral\Capabilities\FileAssociations"; ValueType: string; ValueName: ".tiff"; ValueData: "Vitral.Media"
Root: HKCU; Subkey: "Software\Vitral\Capabilities\FileAssociations"; ValueType: string; ValueName: ".tif"; ValueData: "Vitral.Media"
Root: HKCU; Subkey: "Software\Vitral\Capabilities\FileAssociations"; ValueType: string; ValueName: ".bmp"; ValueData: "Vitral.Media"
Root: HKCU; Subkey: "Software\Vitral\Capabilities\FileAssociations"; ValueType: string; ValueName: ".gif"; ValueData: "Vitral.Media"
Root: HKCU; Subkey: "Software\Vitral\Capabilities\FileAssociations"; ValueType: string; ValueName: ".svg"; ValueData: "Vitral.Media"
Root: HKCU; Subkey: "Software\Vitral\Capabilities\FileAssociations"; ValueType: string; ValueName: ".svgz"; ValueData: "Vitral.Media"
Root: HKCU; Subkey: "Software\Vitral\Capabilities\FileAssociations"; ValueType: string; ValueName: ".qoi"; ValueData: "Vitral.Media"
Root: HKCU; Subkey: "Software\Vitral\Capabilities\FileAssociations"; ValueType: string; ValueName: ".exr"; ValueData: "Vitral.Media"
Root: HKCU; Subkey: "Software\Vitral\Capabilities\FileAssociations"; ValueType: string; ValueName: ".dpx"; ValueData: "Vitral.Media"
Root: HKCU; Subkey: "Software\Vitral\Capabilities\FileAssociations"; ValueType: string; ValueName: ".hdr"; ValueData: "Vitral.Media"
Root: HKCU; Subkey: "Software\Vitral\Capabilities\FileAssociations"; ValueType: string; ValueName: ".heic"; ValueData: "Vitral.Media"
Root: HKCU; Subkey: "Software\Vitral\Capabilities\FileAssociations"; ValueType: string; ValueName: ".heif"; ValueData: "Vitral.Media"
Root: HKCU; Subkey: "Software\Vitral\Capabilities\FileAssociations"; ValueType: string; ValueName: ".ico"; ValueData: "Vitral.Media"
Root: HKCU; Subkey: "Software\Vitral\Capabilities\FileAssociations"; ValueType: string; ValueName: ".jfif"; ValueData: "Vitral.Media"
Root: HKCU; Subkey: "Software\Vitral\Capabilities\FileAssociations"; ValueType: string; ValueName: ".jp2"; ValueData: "Vitral.Media"
Root: HKCU; Subkey: "Software\Vitral\Capabilities\FileAssociations"; ValueType: string; ValueName: ".j2k"; ValueData: "Vitral.Media"
Root: HKCU; Subkey: "Software\Vitral\Capabilities\FileAssociations"; ValueType: string; ValueName: ".pnm"; ValueData: "Vitral.Media"
Root: HKCU; Subkey: "Software\Vitral\Capabilities\FileAssociations"; ValueType: string; ValueName: ".ppm"; ValueData: "Vitral.Media"
Root: HKCU; Subkey: "Software\Vitral\Capabilities\FileAssociations"; ValueType: string; ValueName: ".pgm"; ValueData: "Vitral.Media"
Root: HKCU; Subkey: "Software\Vitral\Capabilities\FileAssociations"; ValueType: string; ValueName: ".pbm"; ValueData: "Vitral.Media"
Root: HKCU; Subkey: "Software\Vitral\Capabilities\FileAssociations"; ValueType: string; ValueName: ".tga"; ValueData: "Vitral.Media"
Root: HKCU; Subkey: "Software\Vitral\Capabilities\FileAssociations"; ValueType: string; ValueName: ".xpm"; ValueData: "Vitral.Media"
Root: HKCU; Subkey: "Software\Vitral\Capabilities\FileAssociations"; ValueType: string; ValueName: ".xbm"; ValueData: "Vitral.Media"

[Run]
Filename: "{app}\{#MyAppExeName}"; Description: "{cm:LaunchProgram,Vitral}"; Flags: nowait postinstall skipifsilent
; Vitral updates itself with a silent install, and says whether to open again.
Filename: "{app}\{#MyAppExeName}"; Flags: nowait skipifnotsilent; Check: OpensAgain
Filename: "ms-settings:defaultapps"; Description: "Abrir Configuracion de Windows para elegir Vitral como aplicacion predeterminada"; Flags: postinstall nowait skipifsilent unchecked

[Code]
function OpensAgain(): Boolean;
begin
  Result := ExpandConstant('{param:REOPEN|0}') = '1';
end;

// Whether a value under Software\Classes is missing or already ours.
function IsFree(Key, Ours: String): Boolean;
var
  Current: String;
begin
  Result := not RegQueryStringValue(HKCU, 'Software\Classes\' + ExpandConstant(Key), '', Current)
    or (Current = '') or (CompareText(Current, ExpandConstant(Ours)) = 0);
end;

// Deletes a value only while it is still ours.
procedure Release(Key, Ours: String);
var
  Current: String;
begin
  Key := 'Software\Classes\' + ExpandConstant(Key);
  if RegQueryStringValue(HKCU, Key, '', Current)
    and (CompareText(Current, ExpandConstant(Ours)) = 0) then
  begin
    RegDeleteValue(HKCU, Key, '');
    RegDeleteKeyIfEmpty(HKCU, Key);
  end;
end;

procedure CurUninstallStepChanged(Step: TUninstallStep);
begin
  if Step <> usUninstall then
    Exit;
#sub ReleaseThumbnail
  Release('.{#ThumbnailTypes[Index]}\ShellEx\{#ThumbnailsKey}', '{#ThumbnailsClass}');
#endsub
#for {Index = 0; Index < DimOf(ThumbnailTypes); Index++} ReleaseThumbnail
#sub ReleaseDefault
  Release('.{#DefaultTypes[Index]}', 'Vitral.Media');
#endsub
#for {Index = 0; Index < DimOf(DefaultTypes); Index++} ReleaseDefault
end;
