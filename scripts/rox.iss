; ISCC.exe /DVersion=<x.y.z> scripts\rox.iss. The ARM build adds /DArtifact=windows-aarch64 and
; /DBin=target\aarch64-pc-windows-msvc\release. Nothing here signs: the release workflow signs the
; binaries before this runs and the installer after.

#ifndef Version
  #error Pass the workspace version with /DVersion=<x.y.z>
#endif

#ifndef Artifact
  #define Artifact "windows-x86_64"
#endif
#ifndef Bin
  #define Bin "target\release"
#endif
#if Artifact == "windows-aarch64"
  #define Architecture "arm64"
#else
  #define Architecture "x64compatible"
#endif

; Every extension scanner::EXTENSIONS plays, its ProgID and the name Explorer gives the type.
; Extensions that share a ProgID sit together, since the icon is installed once per run of them.
; A test in startup/file_types.rs holds this list to the scanner's.
#dim Audio[51] { \
  "flac", "rox.flac", "FLAC audio", \
  "mp3", "rox.mp3", "MP3 audio", \
  "wav", "rox.wav", "WAV audio", \
  "ogg", "rox.ogg", "Ogg audio", \
  "oga", "rox.ogg", "Ogg audio", \
  "opus", "rox.opus", "Opus audio", \
  "m4a", "rox.m4a", "M4A audio", \
  "m4b", "rox.m4b", "M4B audiobook", \
  "aac", "rox.aac", "AAC audio", \
  "aif", "rox.aiff", "AIFF audio", \
  "aiff", "rox.aiff", "AIFF audio", \
  "aifc", "rox.aiff", "AIFF audio", \
  "mka", "rox.mka", "Matroska audio", \
  "caf", "rox.caf", "CAF audio", \
  "wv", "rox.wv", "WavPack audio", \
  "ape", "rox.ape", "Monkey's Audio", \
  "mpc", "rox.mpc", "Musepack audio" \
}
#define Row 0
#define Ext() Audio[Row * 3]
#define ProgId() Audio[Row * 3 + 1]
#define TypeName() Audio[Row * 3 + 2]
#define Format() Copy(ProgId(), 5)
#define FirstOfType() Row == 0 || Audio[Row * 3 - 2] != ProgId()

; A format's own art is assets/app/formats/<format>.ico. Without one it gets the app icon.
#define Art() "..\crates\rox\assets\app\formats\" + Format() + ".ico"
#define IconSource() FileExists(AddBackslash(SourcePath) + Art()) ? Art() : "..\crates\rox\assets\app\rox.ico"

[Setup]
; Never change it: an installer with the same AppId upgrades in place.
AppId={{7E4C9B2A-5D31-4F8E-A6C0-93B7D1F52E84}
AppName=rox
AppVersion={#Version}
AppPublisher=Andrew Lake
AppPublisherURL=https://rox.music
; Per-user by default: the in-app updater only self-applies when the install folder takes writes
; (can_update in startup/updater.rs), and Program Files doesn't without elevation.
PrivilegesRequired=lowest
PrivilegesRequiredOverridesAllowed=dialog
DefaultDirName={autopf}\rox
DefaultGroupName=rox
DisableProgramGroupPage=yes
LicenseFile=..\LICENSE
OutputDir=..
OutputBaseFilename=rox-{#Version}-{#Artifact}-setup
SetupIconFile=..\crates\rox\assets\app\rox.ico
UninstallDisplayIcon={app}\rox.exe
Compression=lzma2
SolidCompression=yes
WizardStyle=modern
ArchitecturesAllowed={#Architecture}
ArchitecturesInstallIn64BitMode={#Architecture}

ChangesAssociations=yes

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"; Flags: unchecked

[Files]
Source: "..\{#Bin}\rox.exe"; DestDir: "{app}"; Flags: ignoreversion
; Beside the app binary, where the MCP settings page says it is.
Source: "..\{#Bin}\rox-mcp.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\LICENSE"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\licenses\THIRD-PARTY.txt"; DestDir: "{app}"; Flags: ignoreversion
; Never replaced once there: people restyle their music files by swapping these.
#sub AudioIcon
  #if FirstOfType()
Source: "{#IconSource()}"; DestDir: "{app}\icons"; DestName: "{#Format()}.ico"; Flags: onlyifdoesntexist
  #endif
#endsub
#for {Row = 0; Row < DimOf(Audio) / 3; Row++} AudioIcon

[Registry]
; rox's own types and its link scheme. startup/file_types.rs heals these under HKCU at launch: keep
; the two in step.
Root: HKA; Subkey: "Software\Classes\.roxw"; ValueType: string; ValueName: ""; ValueData: "rox.workspace"; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\Classes\rox.workspace"; ValueType: string; ValueName: ""; ValueData: "rox workspace"; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\Classes\rox.workspace\DefaultIcon"; ValueType: string; ValueName: ""; ValueData: "{app}\rox.exe,0"; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\Classes\rox.workspace\shell\open\command"; ValueType: string; ValueName: ""; ValueData: """{app}\rox.exe"" ""%1"""; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\Classes\.roxp"; ValueType: string; ValueName: ""; ValueData: "rox.plugin"; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\Classes\rox.plugin"; ValueType: string; ValueName: ""; ValueData: "rox plugin"; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\Classes\rox.plugin\DefaultIcon"; ValueType: string; ValueName: ""; ValueData: "{app}\rox.exe,0"; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\Classes\rox.plugin\shell\open\command"; ValueType: string; ValueName: ""; ValueData: """{app}\rox.exe"" ""%1"""; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\Classes\.roxr"; ValueType: string; ValueName: ""; ValueData: "rox.renderer"; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\Classes\rox.renderer"; ValueType: string; ValueName: ""; ValueData: "rox renderer"; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\Classes\rox.renderer\DefaultIcon"; ValueType: string; ValueName: ""; ValueData: "{app}\rox.exe,0"; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\Classes\rox.renderer\shell\open\command"; ValueType: string; ValueName: ""; ValueData: """{app}\rox.exe"" ""%1"""; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\Classes\.roxo"; ValueType: string; ValueName: ""; ValueData: "rox.object"; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\Classes\rox.object"; ValueType: string; ValueName: ""; ValueData: "rox object"; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\Classes\rox.object\DefaultIcon"; ValueType: string; ValueName: ""; ValueData: "{app}\rox.exe,0"; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\Classes\rox.object\shell\open\command"; ValueType: string; ValueName: ""; ValueData: """{app}\rox.exe"" ""%1"""; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\Classes\rox"; ValueType: string; ValueName: ""; ValueData: "URL:rox"; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\Classes\rox"; ValueType: string; ValueName: "URL Protocol"; ValueData: ""; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\Classes\rox\shell\open\command"; ValueType: string; ValueName: ""; ValueData: """{app}\rox.exe"" ""%1"""; Flags: uninsdeletekey
; Uninstall works backwards, so a key listed ahead of what's in it is checked once that's gone.
Root: HKA; Subkey: "Software\rox"; Flags: uninsdeletekeyifempty
; Audio formats only join each extension's Open with list and Windows' Default apps. The extension's
; own default value belongs to whichever player the user picked, so nothing here writes it, and the
; extension keys are shared, so uninstall takes rox's value and leaves the rest.
#sub AudioType
  #if FirstOfType()
Root: HKA; Subkey: "Software\Classes\{#ProgId()}"; ValueType: string; ValueName: ""; ValueData: "{#TypeName()}"; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\Classes\{#ProgId()}\DefaultIcon"; ValueType: string; ValueName: ""; ValueData: "{app}\icons\{#Format()}.ico"; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\Classes\{#ProgId()}\shell\open\command"; ValueType: string; ValueName: ""; ValueData: """{app}\rox.exe"" ""%1"""; Flags: uninsdeletekey
  #endif
Root: HKA; Subkey: "Software\Classes\.{#Ext()}"; Flags: uninsdeletekeyifempty
Root: HKA; Subkey: "Software\Classes\.{#Ext()}\OpenWithProgids"; ValueType: string; ValueName: "{#ProgId()}"; ValueData: ""; Flags: uninsdeletevalue uninsdeletekeyifempty
Root: HKA; Subkey: "Software\rox\Capabilities\FileAssociations"; ValueType: string; ValueName: ".{#Ext()}"; ValueData: "{#ProgId()}"
#endsub
#for {Row = 0; Row < DimOf(Audio) / 3; Row++} AudioType
Root: HKA; Subkey: "Software\rox\Capabilities"; ValueType: string; ValueName: "ApplicationName"; ValueData: "rox"; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\rox\Capabilities"; ValueType: string; ValueName: "ApplicationDescription"; ValueData: "A desktop music player for large, carefully tagged local libraries"
Root: HKA; Subkey: "Software\rox\Capabilities"; ValueType: string; ValueName: "ApplicationIcon"; ValueData: "{app}\rox.exe,0"
Root: HKA; Subkey: "Software\RegisteredApplications"; ValueType: string; ValueName: "rox"; ValueData: "Software\rox\Capabilities"; Flags: uninsdeletevalue
; rox writes this key itself while track notifications are on (integrations/notifications.rs). This only cleans it up on uninstall.
Root: HKCU; Subkey: "Software\Classes\AppUserModelId\com.zealsprince.rox"; Flags: dontcreatekey uninsdeletekey

[Icons]
Name: "{autoprograms}\rox"; Filename: "{app}\rox.exe"
Name: "{autodesktop}\rox"; Filename: "{app}\rox.exe"; Tasks: desktopicon

[Run]
Filename: "{app}\rox.exe"; Description: "{cm:LaunchProgram,rox}"; Flags: nowait postinstall skipifsilent
