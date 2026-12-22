; Vitral Windows installer (Inno Setup). Build the portable bundle first
; (scripts/build-windows.ps1), then compile with ISCC.exe (Inno Setup 6):
;   & "$env:LOCALAPPDATA\Programs\Inno Setup 6\ISCC.exe" installer\vitral.iss
; Output: dist\Vitral-Setup-x86_64.exe (per-user install, no admin needed).
; The installer registers Vitral in Windows Default Apps capabilities so it
; can be chosen as the default player in Settings; it never hijacks
; existing associations by itself. Settings and the downloaded subtitle
; model under %LOCALAPPDATA%\vitral are kept across uninstalls.
; SPDX-License-Identifier: GPL-3.0-or-later

#define MyAppName "Vitral"
#define MyAppVersion "0.1.0"
#define MyAppPublisher "Leandro"
#define MyAppExeName "vitral.exe"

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

[InstallDelete]
; Earlier versions made their previews with this program.
Type: files; Name: "{app}\ffmpeg.exe"

[Files]
Source: "..\dist\vitral-windows-x64\*"; DestDir: "{app}"; Flags: ignoreversion recursesubdirs createallsubdirs

[Icons]
Name: "{group}\{#MyAppName}"; Filename: "{app}\{#MyAppExeName}"
Name: "{group}\{cm:UninstallProgram,{#MyAppName}}"; Filename: "{uninstallexe}"
Name: "{autodesktop}\{#MyAppName}"; Filename: "{app}\{#MyAppExeName}"; Tasks: desktopicon

[Registry]
; Uninstalling deletes all of this, so no file type keeps pointing at Vitral.
Root: HKCU; Subkey: "Software\Vitral"; Flags: uninsdeletekeyifempty
; ProgID and open command (single shared ProgID for all media extensions)
Root: HKCU; Subkey: "Software\Classes\Vitral.Media"; ValueType: string; ValueName: ""; ValueData: "Vitral Media"; Flags: uninsdeletekey
Root: HKCU; Subkey: "Software\Classes\Vitral.Media\DefaultIcon"; ValueType: string; ValueName: ""; ValueData: "{app}\{#MyAppExeName},0"
Root: HKCU; Subkey: "Software\Classes\Vitral.Media\shell\open\command"; ValueType: string; ValueName: ""; ValueData: """{app}\{#MyAppExeName}"" ""%1"""
; Capabilities: registering here makes Vitral appear in Settings > Default apps
Root: HKCU; Subkey: "Software\Vitral\Capabilities"; ValueType: string; ValueName: "ApplicationName"; ValueData: "Vitral"; Flags: uninsdeletekey
Root: HKCU; Subkey: "Software\Vitral\Capabilities"; ValueType: string; ValueName: "ApplicationDescription"; ValueData: "Video, audio and image player with a folder playlist and local automatic subtitles"
Root: HKCU; Subkey: "Software\RegisteredApplications"; ValueType: string; ValueName: "Vitral"; ValueData: "Software\Vitral\Capabilities"; Flags: uninsdeletevalue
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
Filename: "ms-settings:defaultapps"; Description: "Abrir Configuracion de Windows para elegir Vitral como aplicacion predeterminada"; Flags: postinstall nowait skipifsilent unchecked

