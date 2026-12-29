[Setup]
AppId=org.soyrochus.WormholeRust
AppName=Wormhole Rust
AppVersion={#MyAppVersion}
PrivilegesRequired=lowest
DefaultDirName={localappdata}\Programs\WormholeRust
DefaultGroupName=Wormhole Rust
OutputDir=..\dist
OutputBaseFilename=wormhole-rs-{#MyAppVersion}-windows-installer
Compression=lzma
SolidCompression=yes
UninstallDisplayIcon={app}\wormhole-rs.exe

[Files]
Source: "..\dist\windows\wormhole-rs.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\dist\windows\WormholeRust.vbs"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\dist\windows\LICENSE"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\dist\windows\README.md"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\dist\windows\VALIDATION.md"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{group}\Wormhole Rust"; Filename: "{sys}\wscript.exe"; Parameters: """{app}\WormholeRust.vbs"""; IconFilename: "{app}\wormhole-rs.exe"
