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

[Registry]
; The same keys startup/file_types.rs heals under HKCU at launch. Keep the two in step.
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
; rox writes this key itself while track notifications are on (integrations/notifications.rs). This only cleans it up on uninstall.
Root: HKCU; Subkey: "Software\Classes\AppUserModelId\com.zealsprince.rox"; Flags: dontcreatekey uninsdeletekey

[Icons]
Name: "{autoprograms}\rox"; Filename: "{app}\rox.exe"
Name: "{autodesktop}\rox"; Filename: "{app}\rox.exe"; Tasks: desktopicon

[Run]
Filename: "{app}\rox.exe"; Description: "{cm:LaunchProgram,rox}"; Flags: nowait postinstall skipifsilent
