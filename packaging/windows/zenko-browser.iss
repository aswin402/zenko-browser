#ifndef MyAppVersion
  #define MyAppVersion "0.1.23"
#endif

[Setup]
AppId={{8D4F69C1-7B2C-4C32-A98F-2F1A7B56E801}
AppName=Zenko Browser
AppVersion={#MyAppVersion}
AppPublisher=Zenko
AppPublisherURL=https://github.com/aswin402/zenko-browser
DefaultDirName={localappdata}\ZenkoBrowser
DefaultGroupName=Zenko Browser
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
OutputDir=..\..\dist
OutputBaseFilename=Zenko-Browser-{#MyAppVersion}-windows-x86_64-setup
Compression=lzma2/max
SolidCompression=yes
WizardStyle=modern

[Tasks]
Name: "desktopicon"; Description: "Create a &Desktop shortcut"; GroupDescription: "Additional shortcuts:"; Flags: unchecked

[Files]
Source: "..\..\target\release\zenko-browser.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\..\target\release\zenko-webkit.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\..\assets\zenko-browser.png"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\..\LICENSE"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{group}\Zenko Browser"; Filename: "{app}\zenko-browser.exe"; Parameters: "--standalone"
Name: "{autodesktop}\Zenko Browser"; Filename: "{app}\zenko-browser.exe"; Parameters: "--standalone"; Tasks: desktopicon

[Run]
Filename: "{app}\zenko-browser.exe"; Parameters: "--standalone"; Description: "Launch Zenko Browser"; Flags: nowait postinstall skipifsilent
