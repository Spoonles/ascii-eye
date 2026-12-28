# Stops AsciiEye, removes it from startup apps and deletes the installed copy.
$ErrorActionPreference = 'Stop'
(Start-Process "$PSScriptRoot\AsciiEye.exe" -ArgumentList '--uninstall' -PassThru).WaitForExit()
$dir = "$([Environment]::GetFolderPath('LocalApplicationData'))\Programs\AsciiEye"
foreach ($f in "AsciiEye.exe", "AsciiEye.exe.config", "settings.ini", "settings.ini.tmp") { if (Test-Path -LiteralPath "$dir\$f") { Remove-Item -LiteralPath "$dir\$f" } }
if ((Test-Path -LiteralPath $dir) -and -not (Get-ChildItem -LiteralPath $dir)) { Remove-Item -LiteralPath $dir }
'AsciiEye removed'
