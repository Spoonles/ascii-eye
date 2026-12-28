# Stops AsciiEye, removes it from startup apps and deletes the installed copy.
$ErrorActionPreference = 'Stop'
$dir = "$([Environment]::GetFolderPath('LocalApplicationData'))\Programs\AsciiEye"
$entry = Get-ItemProperty 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\AsciiEye' -ErrorAction SilentlyContinue
if ($entry.InstallLocation -match '^[A-Za-z]:\\.' -and (Test-Path -LiteralPath "$($entry.InstallLocation)\AsciiEye.exe")) { $dir = $entry.InstallLocation }
(Start-Process "$PSScriptRoot\AsciiEye.exe" -ArgumentList '--uninstall' -PassThru).WaitForExit()
foreach ($f in "AsciiEye.exe", "AsciiEye.exe.config", "AsciiEye.exe.new", "settings.ini", "settings.ini.tmp") { if (Test-Path -LiteralPath "$dir\$f") { Remove-Item -LiteralPath "$dir\$f" } }
if ((Test-Path -LiteralPath $dir) -and -not (Get-ChildItem -LiteralPath $dir)) { Remove-Item -LiteralPath $dir }
'AsciiEye removed'
