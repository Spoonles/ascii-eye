# Installs AsciiEye for the current user, adds it to startup apps and starts it.
# Another place: .\install.ps1 -Folder D:\Programs
param([string]$Folder)
$ErrorActionPreference = 'Stop'
$arguments = '--install'
if ($Folder) { $arguments += ' "' + $ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($Folder).TrimEnd('\') + '\."' }
$setup = Start-Process "$PSScriptRoot\AsciiEye.exe" -ArgumentList $arguments -PassThru
$null = $setup.Handle
$setup.WaitForExit()
if ($setup.ExitCode) { 'Not installed'; exit 1 }
Start-Sleep 2
$run = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Run'
"Startup entry: $((Get-ItemProperty $run).AsciiEye)"
Get-Process AsciiEye | Format-List Id, Path, Description
