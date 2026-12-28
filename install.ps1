# Installs AsciiEye for the current user, adds it to startup apps and starts it.
$ErrorActionPreference = 'Stop'
(Start-Process "$PSScriptRoot\AsciiEye.exe" -ArgumentList '--install' -PassThru).WaitForExit()
Start-Sleep 2
$run = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Run'
"Startup entry: $((Get-ItemProperty $run).AsciiEye)"
Get-Process AsciiEye | Format-List Id, Path, Description
