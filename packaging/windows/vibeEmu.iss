; The installer uses the exact files from the portable build.
#define SourceRoot "..\..\dist\windows\" + Target
#if Target == "aarch64-pc-windows-msvc"
  #define Arch "arm64"
#elif Target == "x86_64-pc-windows-msvc"
  #define Arch "x64compatible"
#else
  #error Unsupported desktop target
#endif

[Setup]
AppId=com.vibeemu.vibeemu
AppName=vibeEmu
AppVersion={#AppVersion}
AppPublisher=vulcandth
AppPublisherURL=https://vulcandth.github.io/vibeEmu/
AppSupportURL=https://github.com/vulcandth/vibeEmu/issues
AppUpdatesURL=https://github.com/vulcandth/vibeEmu/releases
ArchitecturesAllowed={#Arch}
ArchitecturesInstallIn64BitMode={#Arch}
PrivilegesRequired=lowest
DefaultDirName={userpf}\vibeEmu
DisableProgramGroupPage=yes
UninstallDisplayIcon={app}\vibeEmu.exe
SetupIconFile=..\..\gfx\vibeEmu.ico
OutputDir=..\..\dist
OutputBaseFilename=vibeEmu-windows-{#Target}-setup
VersionInfoVersion={#VersionNumber}
VersionInfoProductTextVersion={#AppVersion}
WizardStyle=modern
Compression=lzma2
SolidCompression=yes

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"; Flags: unchecked

[Files]
Source: "{#SourceRoot}\vibeEmu.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#SourceRoot}\LICENSE"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#SourceRoot}\THIRD_PARTY_LICENSES.md"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{userprograms}\vibeEmu"; Filename: "{app}\vibeEmu.exe"
Name: "{userdesktop}\vibeEmu"; Filename: "{app}\vibeEmu.exe"; Tasks: desktopicon

[Run]
Filename: "{app}\vibeEmu.exe"; Description: "{cm:LaunchProgram,vibeEmu}"; Flags: nowait postinstall skipifsilent
