# Installs Tuck, looks, ends it the hard way, uninstalls, looks again. Usage: scripts\test_install.ps1
# Run it in an ordinary terminal. Claude Code's settings are a copy, the user's own Tuck data is only compared.
# It stops before touching anything when Tuck is already installed.
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot
$setup = "$root\dist\Tuck-Setup.exe"
$dir = "$env:LOCALAPPDATA\Programs\Tuck"; $exe = "$dir\tuck.exe"; $guard = "$env:LOCALAPPDATA\Tuck\tuck-guard.exe"
$link = "$env:APPDATA\Microsoft\Windows\Start Menu\Programs\Tuck.lnk"
$key = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\Tuck'
$out = "$root\dist\install-test.txt"; $bad = 0
Set-Content $out "Install test $(Get-Date -Format 'yyyy-MM-dd HH:mm')"
function Test-That($what, $ok) { if (-not $ok) { $script:bad++ }; $l = "$(if ($ok) { 'pass' } else { 'FAIL' })  $what"; Write-Host $l; Add-Content $out $l }
function Get-Data { (Get-ChildItem "$env:APPDATA\Tuck" -File | Where-Object Name -in 'settings.json', 'todo.json', 'notes.json', 'google.bin' | Sort-Object Name | ForEach-Object { $_.Name + (Get-FileHash $_.FullName).Hash }) -join ' ' }
if (Test-Path $dir) { Write-Host 'Tuck is already installed: nothing done.'; exit 2 }

$claude = "$root\dist\claude-copy"; New-Item -ItemType Directory -Force $claude | Out-Null
$real = "$env:USERPROFILE\.claude\settings.json"; $realBefore = (Get-FileHash $real).Hash
Copy-Item $real "$claude\settings.json" -Force
$env:CLAUDE_CONFIG_DIR = $claude; Remove-Item Env:TUCK_TEST -ErrorAction SilentlyContinue
$dataBefore = Get-Data
$runKey = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Run'; $started = (Get-ItemProperty $runKey).Tuck

$p = Start-Process $setup '--quiet' -PassThru; $null = $p.Handle; $p.WaitForExit(30000) | Out-Null
if (-not (Test-Path $exe)) { Remove-Item $claude -Recurse -Force; Remove-Item Env:CLAUDE_CONFIG_DIR; Test-That 'installer put Tuck in its place' $false; Add-Content $out '1 failed'; exit 1 }
Test-That 'installer ends without an error' ($p.HasExited -and $p.ExitCode -eq 0)
Test-That 'program is the one that was built' ((Test-Path $exe) -and (Get-FileHash $exe).Hash -eq (Get-FileHash "$root\target\release\tuck.exe").Hash)
Test-That 'licences are beside it' ((Test-Path "$dir\LICENSE.txt") -and (Test-Path "$dir\THIRD-PARTY-NOTICES.md") -and (Test-Path "$dir\Inter-OFL.txt"))
Test-That 'Start menu entry points at it' ((Test-Path $link) -and (New-Object -ComObject WScript.Shell).CreateShortcut($link).TargetPath -eq $exe)
Test-That 'listed under Installed apps' ((Get-ItemProperty $key -ErrorAction SilentlyContinue).DisplayName -eq 'Tuck')
$h = Get-Content "$claude\settings.json" -Raw
Test-That 'Claude Code hooks moved to the installed copy' ($h.Contains($exe.Replace('\', '\\')) -and -not $h.Contains('target\\release\\tuck.exe'))

Test-That 'Start with Windows moved along, on or off as before' (((Get-ItemProperty $runKey).Tuck -eq "`"$exe`"") -eq [bool]$started)

Start-Process $exe; Start-Sleep 8
$run = Get-Process tuck -ErrorAction SilentlyContinue | Where-Object Path -eq $exe
$g = Get-Process tuck-guard -ErrorAction SilentlyContinue
Test-That 'installed Tuck runs' ($null -ne $run)
Test-That 'small helper runs' ($null -ne $g -and (Get-Item $guard).Length -lt 500KB)
if ($run) { Stop-Process -Id $run.Id -Force; Start-Sleep 3 }
Test-That 'helper ends by itself after Tuck is killed' (-not (Get-Process tuck-guard -ErrorAction SilentlyContinue))

Start-Process $exe; Start-Sleep 6
$p = Start-Process $exe '--uninstall --quiet' -PassThru; $null = $p.Handle; $p.WaitForExit(30000) | Out-Null
Test-That 'uninstaller ends without an error, Tuck still open' ($p.HasExited -and $p.ExitCode -eq 0)
for ($i = 0; $i -lt 20 -and (Test-Path $dir); $i++) { Start-Sleep 1 }
Test-That 'program folder is gone' (-not (Test-Path $dir))
Test-That 'helper is gone' (-not (Test-Path $guard))
Test-That 'Start menu entry is gone' (-not (Test-Path $link))
Test-That 'no longer listed under Installed apps' (-not (Test-Path $key))
Test-That 'no longer starts with Windows' (-not (Get-ItemProperty $runKey).Tuck)
if ($started) { Set-ItemProperty $runKey Tuck $started }
Test-That 'Claude Code hooks are taken out' (-not (Get-Content "$claude\settings.json" -Raw).Contains('--claude-hook'))
Test-That 'your settings, to-do, notes and Google sign-in are untouched' ((Get-Data) -eq $dataBefore)
Test-That 'the real Claude Code settings were not touched' ((Get-FileHash $real).Hash -eq $realBefore)
Remove-Item $claude -Recurse -Force; Remove-Item Env:CLAUDE_CONFIG_DIR
$l = "$bad failed"; Write-Host $l; Add-Content $out $l
