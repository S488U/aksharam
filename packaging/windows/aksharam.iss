; Aksharam per-user Windows installer (Inno Setup 6)
; Build with:
;   ISCC.exe /DAppVersion=0.1.2 /DExeSource=..\..\target\release\aksharam.exe /DOutputDir=..\..\dist packaging\windows\aksharam.iss

#ifndef AppVersion
  #define AppVersion "0.1.2"
#endif
#ifndef ExeSource
  #define ExeSource "..\..\target\release\aksharam.exe"
#endif
#ifndef OutputDir
  #define OutputDir "..\..\dist"
#endif

#define AppName "Aksharam"
#define AppId "io.github.s488u.aksharam"
#define AppPublisher "Aksharam"
#define AppURL "https://github.com/S488U/aksharam"
#define AppExeName "aksharam.exe"

[Setup]
; Stable GUID so upgrades replace the existing installation cleanly.
AppId={{8F5C4E91-2B7A-4D63-9C1E-7A4F2B3D9E10}
AppName={#AppName}
AppVersion={#AppVersion}
AppVerName={#AppName} {#AppVersion}
AppPublisher={#AppPublisher}
AppPublisherURL={#AppURL}
AppSupportURL={#AppURL}/issues
AppUpdatesURL={#AppURL}/releases
DefaultDirName={autopf}\{#AppName}
DefaultGroupName={#AppName}
DisableProgramGroupPage=yes
; Per-user install under %LOCALAPPDATA%\Programs\Aksharam (no admin UAC prompt required).
PrivilegesRequired=lowest
PrivilegesRequiredOverridesAllowed=dialog
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
OutputDir={#OutputDir}
OutputBaseFilename=Aksharam-{#AppVersion}-setup-windows-x86_64
SetupIconFile=..\..\assets\icons\aksharam.ico
UninstallDisplayIcon={app}\{#AppExeName}
UninstallDisplayName={#AppName}
Compression=lzma2
SolidCompression=yes
WizardStyle=modern
ChangesAssociations=yes
CloseApplications=yes
RestartApplications=no
LicenseFile=..\..\LICENSE

[Languages]
Name: "english"; MessagesFile: "compiler:Default.isl"

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"; Flags: unchecked
Name: "contextmenu"; Description: "Add ""Open with {#AppName}"" to File Explorer context menu"; GroupDescription: "Windows integration:"
Name: "assoc_txt"; Description: "Associate .txt files with {#AppName}"; GroupDescription: "File associations:"; Flags: unchecked
Name: "assoc_md"; Description: "Associate .md files with {#AppName}"; GroupDescription: "File associations:"; Flags: unchecked

[Files]
Source: "{#ExeSource}"; DestDir: "{app}"; DestName: "{#AppExeName}"; Flags: ignoreversion
Source: "..\..\assets\icons\aksharam.ico"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\{#AppName}"; Filename: "{app}\{#AppExeName}"; AppUserModelID: "{#AppId}"; IconFilename: "{app}\aksharam.ico"; Comment: "Fast, modern Text Editor"
Name: "{autodesktop}\{#AppName}"; Filename: "{app}\{#AppExeName}"; Tasks: desktopicon; AppUserModelID: "{#AppId}"; IconFilename: "{app}\aksharam.ico"

[Registry]
; Register in Windows "Open with" menu for any file (per-user, no admin required).
Root: HKA; Subkey: "Software\Classes\Applications\{#AppExeName}"; ValueType: string; ValueName: "FriendlyAppName"; ValueData: "{#AppName}"; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\Classes\Applications\{#AppExeName}\DefaultIcon"; ValueType: string; ValueData: "{app}\aksharam.ico,0"
Root: HKA; Subkey: "Software\Classes\Applications\{#AppExeName}\shell\open\command"; ValueType: string; ValueData: """{app}\{#AppExeName}"" ""%1"""
Root: HKA; Subkey: "Software\Classes\Applications\{#AppExeName}\SupportedTypes"; ValueType: string; ValueName: ".txt"; ValueData: ""
Root: HKA; Subkey: "Software\Classes\Applications\{#AppExeName}\SupportedTypes"; ValueType: string; ValueName: ".md"; ValueData: ""

; Optional "Open with Aksharam" right-click entry on files.
Root: HKA; Subkey: "Software\Classes\*\shell\{#AppName}"; ValueType: string; ValueData: "Open with {#AppName}"; Tasks: contextmenu; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\Classes\*\shell\{#AppName}"; ValueType: string; ValueName: "Icon"; ValueData: "{app}\aksharam.ico,0"; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\*\shell\{#AppName}\command"; ValueType: string; ValueData: """{app}\{#AppExeName}"" ""%1"""; Tasks: contextmenu

; Optional .txt file association.
Root: HKA; Subkey: "Software\Classes\.txt\OpenWithProgids"; ValueType: string; ValueName: "Aksharam.txt"; ValueData: ""; Flags: uninsdeletevalue; Tasks: assoc_txt
Root: HKA; Subkey: "Software\Classes\Aksharam.txt"; ValueType: string; ValueData: "Text Document"; Flags: uninsdeletekey; Tasks: assoc_txt
Root: HKA; Subkey: "Software\Classes\Aksharam.txt\DefaultIcon"; ValueType: string; ValueData: "{app}\aksharam.ico,0"; Tasks: assoc_txt
Root: HKA; Subkey: "Software\Classes\Aksharam.txt\shell\open\command"; ValueType: string; ValueData: """{app}\{#AppExeName}"" ""%1"""; Tasks: assoc_txt

; Optional .md file association.
Root: HKA; Subkey: "Software\Classes\.md\OpenWithProgids"; ValueType: string; ValueName: "Aksharam.md"; ValueData: ""; Flags: uninsdeletevalue; Tasks: assoc_md
Root: HKA; Subkey: "Software\Classes\Aksharam.md"; ValueType: string; ValueData: "Markdown Document"; Flags: uninsdeletekey; Tasks: assoc_md
Root: HKA; Subkey: "Software\Classes\Aksharam.md\DefaultIcon"; ValueType: string; ValueData: "{app}\aksharam.ico,0"; Tasks: assoc_md
Root: HKA; Subkey: "Software\Classes\Aksharam.md\shell\open\command"; ValueType: string; ValueData: """{app}\{#AppExeName}"" ""%1"""; Tasks: assoc_md

[Run]
Filename: "{app}\{#AppExeName}"; Description: "{cm:LaunchProgram,{#StringChange(AppName, '&', '&&')}}"; Flags: nowait postinstall skipifsilent
