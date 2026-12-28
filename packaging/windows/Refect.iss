; Inno Setup script for the per-user Refect installer.
; Built by .github/workflows/release.yml with:
;   /DAppVersion=<version> /DAppArch=<x86_64|aarch64> /DSourceDir=<...> /DOutputDir=<...>

#define AppName "Refect"
#ifndef AppVersion
  #define AppVersion "0.0.0"
#endif
#ifndef AppArch
  #define AppArch "x86_64"
#endif
#ifndef SourceDir
  #define SourceDir "..\..\.nsh\out\Refect"
#endif
#ifndef OutputDir
  #define OutputDir "..\..\.nsh\out"
#endif

[Setup]
AppId={{7F0C3D5A-3B84-4C7E-9F5D-1B49F39C2A11}
AppName={#AppName}
AppVersion={#AppVersion}
AppVerName={#AppName} {#AppVersion} ({#AppArch})
AppPublisher=Refect
DefaultDirName={localappdata}\Programs\Refect
DefaultGroupName=Refect
DisableProgramGroupPage=yes
PrivilegesRequired=lowest
OutputDir={#OutputDir}
OutputBaseFilename=Refect-{#AppVersion}-windows-{#AppArch}-setup
Compression=lzma2
SolidCompression=yes
WizardStyle=modern
SetupLogging=yes
UninstallDisplayIcon={app}\Refect.exe
UninstallDisplayName={#AppName}

[Languages]
Name: "english"; MessagesFile: "compiler:Default.isl"

[Tasks]
Name: "desktopicon"; Description: "Create a desktop shortcut"; GroupDescription: "Additional icons:"; Flags: unchecked

[Files]
Source: "{#SourceDir}\*"; DestDir: "{app}"; Flags: ignoreversion recursesubdirs createallsubdirs

[Icons]
Name: "{autoprograms}\{#AppName}"; Filename: "{app}\Refect.exe"; WorkingDir: "{app}"
Name: "{autodesktop}\{#AppName}"; Filename: "{app}\Refect.exe"; WorkingDir: "{app}"; Tasks: desktopicon

[Run]
Filename: "{app}\Refect.exe"; Description: "Launch {#AppName}"; Flags: nowait postinstall skipifsilent
