; Duckly's Windows installer (Inno Setup 6), built by the release workflow:
;
;   iscc /DVersion=0.2.8 /DSource=<folder with duckly-app.exe and its DLLs>
;        /DArch=x64compatible|arm64 /DOutputDir=<out> /DOutputName=<file name> duckly.iss
;
; It installs for the current user by default (no administrator needed), adds a Start
; menu entry and, if asked, a desktop shortcut, and registers an uninstaller.

#ifndef Version
  #define Version "0.0.0"
#endif
#ifndef Source
  #define Source "stage"
#endif
#ifndef Arch
  #define Arch "x64compatible"
#endif
#ifndef OutputDir
  #define OutputDir "out"
#endif
#ifndef OutputName
  #define OutputName "duckly-setup"
#endif

[Setup]
AppId={{7D3F2B1A-6C4E-4B8A-9E2D-1F5A3C7B9D10}
AppName=Duckly
AppVersion={#Version}
AppVerName=Duckly {#Version}
AppPublisher=Nikola Nedeljkovic
DefaultDirName={autopf}\Duckly
DefaultGroupName=Duckly
DisableProgramGroupPage=yes
OutputDir={#OutputDir}
OutputBaseFilename={#OutputName}
SetupIconFile=..\icon\duckly.ico
UninstallDisplayIcon={app}\duckly-app.exe
UninstallDisplayName=Duckly
Compression=lzma2
SolidCompression=yes
ArchitecturesAllowed={#Arch}
ArchitecturesInstallIn64BitMode={#Arch}
PrivilegesRequired=lowest
PrivilegesRequiredOverridesAllowed=dialog
WizardStyle=modern
CloseApplications=yes

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"; Flags: unchecked

[Files]
Source: "{#Source}\*"; DestDir: "{app}"; Flags: ignoreversion recursesubdirs createallsubdirs

[Icons]
Name: "{autoprograms}\Duckly"; Filename: "{app}\duckly-app.exe"
Name: "{autodesktop}\Duckly"; Filename: "{app}\duckly-app.exe"; Tasks: desktopicon

[Run]
Filename: "{app}\duckly-app.exe"; Description: "{cm:LaunchProgram,Duckly}"; Flags: nowait postinstall skipifsilent
