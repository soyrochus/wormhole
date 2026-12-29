Option Explicit
Dim shell, fs, exe
Set shell = CreateObject("WScript.Shell")
Set fs = CreateObject("Scripting.FileSystemObject")
exe = fs.BuildPath(fs.GetParentFolderName(WScript.ScriptFullName), "wormhole-rs.exe")
WScript.Quit shell.Run("""" & exe & """ --gui", 0, True)
