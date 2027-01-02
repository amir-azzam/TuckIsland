# One look at the running island: memory, handles, CPU over some seconds, and a picture of the top of the screen.
# Usage: measure.ps1 [-Seconds 5] [-Shot file.png] [-Csv file.csv]
param([int]$Seconds = 5, [string]$Shot, [string]$Csv)
$p = Get-Process tuck -ErrorAction SilentlyContinue | Sort-Object WorkingSet64 -Descending | Select-Object -First 1
if (-not $p) { 'tuck is not running'; if ($Csv) { Add-Content $Csv "$(Get-Date -Format s),0,0,0,0,gone" }; exit 1 }
$a = $p.TotalProcessorTime.TotalMilliseconds
Start-Sleep $Seconds
$p.Refresh()
$cpu = [math]::Round(($p.TotalProcessorTime.TotalMilliseconds - $a) / ($Seconds * 10 * [Environment]::ProcessorCount), 3)
$line = "{0},{1},{2},{3},{4},ok" -f (Get-Date -Format s), [math]::Round($p.PrivateMemorySize64 / 1MB, 1), [math]::Round($p.WorkingSet64 / 1MB, 1), $p.HandleCount, $cpu
"time,private MB,working set MB,handles,CPU % of the PC,state"; $line
if ($Csv) { Add-Content $Csv $line }
"all tuck processes: " + ((Get-Process tuck).ForEach({ "$($_.Id) $([math]::Round($_.WorkingSet64/1MB,1)) MB" }) -join ', ')
if ($Shot) {
    Add-Type -AssemblyName System.Drawing, System.Windows.Forms
    $s = [Windows.Forms.Screen]::PrimaryScreen.Bounds
    # only the strip the island lives in
    $b = New-Object Drawing.Bitmap 520, 470
    $g = [Drawing.Graphics]::FromImage($b)
    $g.CopyFromScreen($s.X + ($s.Width - 520) / 2, $s.Y, 0, 0, $b.Size); $b.Save($Shot); $g.Dispose(); $b.Dispose()
}
