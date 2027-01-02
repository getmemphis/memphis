# Checks the tray icons on the bar. Run like bar.ps1.
param([string]$Wm, [string]$Only = '*')
. "$PSScriptRoot\common.ps1"
. "$PSScriptRoot\trayapp.ps1"

$keptFile = "$env:APPDATA\memphis\tray"; $keptBefore = Get-Content $keptFile -Raw -EA 0
Remove-Item $keptFile -EA 0

# Windows has an icon of its own, which comes back at the next sign-in.
Stop-Process -Name SecurityHealthSystray -Force -EA 0

# Already runs when memphis starts.
$early = if ('tray: an app that was already running shows up' -like $Only) { Open-Tray }
. "$PSScriptRoot\as-shell.ps1"

function Grid { [U]::FindWindow('memphis-tray', 'Tray icons') }
function Grid-Is($shown) { Until "grid is not $(if ($shown) { 'open' } else { 'closed' })" { [U]::IsWindowVisible((Grid)) -eq $shown } 20 }
function Arrow { $r = (Controls | ? { $_.Current.AutomationId -eq 'tray' }).Current.BoundingRectangle; if ($r) { [int]($r.X + $r.Width / 2) } }
function Arrow-Is($shown) { Until "arrow is not $(if ($shown) { 'there' } else { 'gone' })" { [bool](Arrow) -eq $shown } }
function Open-Grid { Arrow-Is $true; [M]::Click((Arrow), $row); Grid-Is $true }
# The middle of the icon at this place, from 0, with three in a row.
function Icon-At($n) { $f = [int[]]([U]::Frame('Tray icons') -split '[, x]'); [int]($f[0] + (24 + 38 * ($n % 3)) * $scale), [int]($f[1] + (24 + 38 * [math]::Floor($n / 3)) * $scale) }
function Icons { $f = [int[]]([U]::Frame('Tray icons') -split '[, x]'); "$([math]::Round($f[2] / $scale))x$([math]::Round($f[3] / $scale))" }
function Right($x, $y) { [M]::Move($x, $y); [M]::Right(); Start-Sleep -Milliseconds 400 }
function Label-Is($shown) { Until "label is not $(if ($shown) { 'shown' } else { 'hidden' })" { [U]::IsWindowVisible([U]::FindWindow('memphis-label', 'Tray label')) -eq $shown } 20 }
function Bar-Size { $p = Get-Process memphis-bar; [math]::Round($p.PrivateMemorySize64 / 1MB, 2) }

Check 'tray: an app that was already running shows up' { $script:opened += $early; Open-Grid; Truly "grid is $(Icons)" ((Icons) -eq '52x52') }
Check 'tray: no arrow without icons' { Arrow-Is $false; Open-Tray | Out-Null; Arrow-Is $true }
foreach ($version in 0, 4) {
	Check "tray: left, right and middle click reach the app, version $version" {
		Open-Tray $version 2 | Out-Null; Open-Grid; $x, $y = Icon-At 1
		$left, $right = if ($version) { '2 201,2 202,2 400', ',2 204,2 205,2 7b' } else { '2 201,2 202', ',2 204,2 205' }
		[M]::Click($x, $y); Tray-Says $left
		Right $x $y; Tray-Says "$left$right"
		[M]::Middle($x, $y); Tray-Says "$left$right,2 207,2 208"
	}
}
Check 'tray: a menu closes when clicking elsewhere' {
	Open-Tray 0 1 menu | Out-Null; Open-Grid; $x, $y = Icon-At 0
	Right $x $y; Tray-Says '1 204,1 205,menu opens'; Grid-Is $false
	[M]::Click(200, 200); Tray-Says '1 204,1 205,menu opens,menu closed'
}
Check 'tray: clicking elsewhere closes the grid' {
	Open one | Out-Null; Open-Tray | Out-Null; Open-Grid; Title-Is 'one'; [M]::Click(200, 200); Grid-Is $false
	Open-Grid; [M]::Click((Arrow), $row); Grid-Is $false
}
Check 'tray: pointing at an icon says what it is' {
	Open-Tray | Out-Null; Open-Grid; $x, $y = Icon-At 0; [M]::Move($x, $y); Label-Is $true; [M]::Move(200, 200); Label-Is $false
}
Check 'tray: hidden icons stay hidden' { Open-Tray 0 2 hidden | Out-Null; Arrow-Is $false }
Check 'tray: the icon of a killed app goes away' {
	$first = Open-Tray 0 1; Open-Tray 0 2 | Out-Null; Open-Grid; Truly "grid is $(Icons)" ((Icons) -eq '128x52')
	$first.Kill(); Until "grid is $(Icons)" { (Icons) -eq '90x52' } 20
}
Check 'tray: an open grid follows icons that come and go' {
	Open-Tray 0 1 changing | Out-Null; Open-Grid; Truly "grid is $(Icons)" ((Icons) -eq '52x52')
	Until "no second icon, grid is $(Icons)" { (Icons) -eq '90x52' } 30; Until "still two icons, grid is $(Icons)" { (Icons) -eq '52x52' } 30; Grid-Is $true
}
Check 'tray: an icon known by its guid stays after a notification' {
	Open-Tray 0 1 guid | Out-Null; Tray-Says 'noticed'; Open-Grid; $x, $y = Icon-At 0; [M]::Click($x, $y); Tray-Says 'noticed,1 201,1 202'
}
Check 'tray: icons come back once after a bar crash' {
	Open-Tray 4 2 | Out-Null; Stop-Process -Name memphis-bar -Force; Start-Sleep 1; Bar-Is $true
	Open-Grid; Truly "grid is $(Icons)" ((Icons) -eq '90x52')
}
Check 'tray: a fullscreen program closes the grid' {
	Open-Tray | Out-Null; Open-Grid; $p = Open big full; Bar-Is $false; Grid-Is $false; $p.Kill(); Bar-Is $true; Grid-Is $false
}
Check 'tray: broken messages are ignored' {
	$tray = [U]::FindWindow('Shell_TrayWnd', [NullString]::Value)
	foreach ($n in 0, 7, 100, 963, 1484) { Truly "took $n bytes" ([M]::Data($tray, 1, $n) -eq 0) }
	Truly 'took another kind' ([M]::Data($tray, 0, 1484) -eq 0); Arrow-Is $false
}
Check "tray: many changes don't pile up memory" {
	Open-Tray 0 1 | Out-Null; Start-Sleep 4; $before = Bar-Size; Close-All
	Open-Tray 0 1 flood | Out-Null; Until 'changes are not through' { (Tray-Log) -eq 'done' } 100; Start-Sleep 4; $after = Bar-Size
	"        $before MiB, then $after MiB"
	Truly "$before, then $after MiB" ($after -le $before + 1); Warn-Above 10 $after
}
Check 'tray: 20 icons stay small and idle' {
	Open-Tray 4 20 | Out-Null; Open-Grid; Grid-Is $true; [M]::Click(200, 200); Grid-Is $false; Start-Sleep 4
	$p = Get-Process memphis-bar; $cpu = $p.CPU; Start-Sleep 5; $p.Refresh(); $ms = [math]::Round(($p.CPU - $cpu) * 1000)
	"        $(Bar-Size) MiB, $ms ms in 5 s"
	Truly "$ms ms" ($ms -lt 50); Warn-Above 10 (Bar-Size)
}
Check 'tray: one that changes all the time is cheap' {
	Open-Tray 0 1 busy | Out-Null; Start-Sleep 4; $p = Get-Process memphis-bar; $cpu = $p.CPU; Start-Sleep 5; $p.Refresh()
	$ms = [math]::Round(($p.CPU - $cpu) * 1000); "        $ms ms in 5 s"; Truly "$ms ms" ($ms -lt 250)
}
function Kept { @(Controls | ? { $_.Current.AutomationId -like 'tray-*' }) }
function Kept-Is($count) { Until "$((Kept).Count) icons are on the bar, not $count" { (Kept).Count -eq $count } 20 }
function Kept-At($n) { $r = (Kept)[$n].Current.BoundingRectangle; [int]($r.X + $r.Width / 2) }
function Dragged { [U]::IsWindowVisible([U]::FindWindow('memphis-dragged', 'Dragged icon')) }
# The wm gives up on a bar that crashes often, so this drags instead of writing
# the file.
function Keep-It {
	Open-Tray 0 1 | Out-Null
	if (-not (Kept)) { Open-Grid; $x, $y = Icon-At 0; [M]::Drag($x, $y, (Arrow) + 30, $row); [M]::Up() }
	Kept-Is 1; Close-All
}
Check 'tray: dragging onto the bar keeps it, also after a restart' {
	Open-Tray 0 1 | Out-Null; Open-Grid; $x, $y = Icon-At 0
	[M]::Drag($x, $y, (Arrow) + 30, $row); Truly 'nothing is dragged' (Dragged); [M]::Up(); Truly 'still dragged' (-not (Dragged))
	Kept-Is 1; Arrow-Is $false; Grid-Is $false
	Truly "saved [$(Get-Content $keptFile -EA 0)]" ((Get-Content $keptFile) -eq 'trayapp.exe'); Truly "it heard $(Tray-Log)" (-not (Tray-Log))
	Stop-Process -Name memphis-bar -Force; Start-Sleep 1; Bar-Is $true; Kept-Is 1
	[M]::Click((Kept-At 0), $row); Tray-Says '1 201,1 202'
}
Check 'tray: a kept app goes to the bar when it starts, with others there' {
	Keep-It
	$other = "$env:TEMP\trayother.exe"; Copy-Item $trayExe $other -Force
	$p = Start-Process $other 0, 1, plain, "`"$env:TEMP\trayother.txt`"" -PassThru; $script:opened += $p
	Arrow-Is $true; Kept-Is 0; Open-Tray 0 1 | Out-Null; Kept-Is 1; Arrow-Is $true
}
Check 'tray: dragging back removes it' {
	Keep-It
	Open-Tray 0 1 | Out-Null; Kept-Is 1; $x = Kept-At 0
	[M]::Move($x, $row); [M]::Down(); [M]::Move($x - 30, $row); [M]::Move($x - 40, $row - 20); Grid-Is $true; $to = Icon-At 0
	[M]::Move($to[0], $to[1]); [M]::Up(); Kept-Is 0; Arrow-Is $true; Grid-Is $false
	Truly "saved [$(Get-Content $keptFile)]" (-not (Get-Content $keptFile)); Truly "it heard $(Tray-Log)" (-not (Tray-Log))
}
Check 'tray: a drag is no click' {
	Open-Tray 0 2 | Out-Null; Open-Grid; $x, $y = Icon-At 0
	[M]::Drag($x, $y, 300, 300); Truly 'nothing is dragged' (Dragged); [M]::Up(); Kept-Is 0; Grid-Is $true
	[M]::Drag($x, $y, (Arrow) + 30, $row); [U]::Press(27); Start-Sleep -Milliseconds 200; Truly 'still dragged' (-not (Dragged)); [M]::Up(); Kept-Is 0
	Truly "it heard $(Tray-Log)" (-not (Tray-Log))
	[M]::Click($x, $y); Tray-Says '1 201,1 202'
}
Check 'tray: a notification sets the dot until the grid closes' {
	function Status-Of($id) { (Controls | ? { $_.Current.AutomationId -like $id }).Current.ItemStatus }
	Open-Tray 0 1 notice | Out-Null; Arrow-Is $true; Truly 'dot too early' (-not (Status-Of 'tray'))
	Until 'no dot' { (Status-Of 'tray') -eq 'new notification' } 30
	Open-Grid; [M]::Click((Arrow), $row); Grid-Is $false; Until 'dot stays' { -not (Status-Of 'tray') } 20
}
function Grid-Controls { @($A::FromHandle((Grid)).FindAll('Children', [Windows.Automation.Condition]::TrueCondition)) }
function Grid-Focus-Is($want) { Until "focus is not on $want" { (Grid-Controls | ? { $_.Current.HasKeyboardFocus }).Current.Name -eq $want } 20 }
Check 'tray: works with the keyboard' {
	Open one | Out-Null; Open-Tray 4 4 menu | Out-Null; Arrow-Is $true
	[U]::Press($Alt, 0x42); Title-Is 'Bar'; for ($i = 0; $i -lt 12 -and (Focused) -ne 'tray'; $i++) { [U]::Press(0x25) }; Focus-Is 'tray'
	[U]::Press(13); Grid-Is $true; Title-Is 'Tray icons'; Grid-Focus-Is 'Tray test, icon 1'; Label-Is $true
	[U]::Press(0x28); Grid-Focus-Is 'Tray test, icon 4'; [U]::Press(0x28); [U]::Press(0x26); [U]::Press(0x27); Grid-Focus-Is 'Tray test, icon 2'
	[U]::Press(13); Tray-Says '2 401'; Grid-Is $true
	[U]::Press(0x5d); Tray-Says '2 401,2 7b'; [U]::Press(0x10, 0x79); Tray-Says '2 401,2 7b,2 7b'
	[U]::Press(27); Grid-Is $false; Title-Is 'Bar'; Focus-Is 'tray'; Label-Is $false
	[U]::Press(13); Grid-Is $true; [U]::Press(0x50); Grid-Is $false; Kept-Is 4; Title-Is 'Bar'; Focus-Is 'tray-*'
	[U]::Press(13); Tray-Says '2 401,2 7b,2 7b,4 401'
	[U]::Press(0x50); Kept-Is 0; Focus-Is 'tray'; [U]::Press(27); Title-Is 'one'
}
Check 'tray: screen readers can use it' {
	Open-Tray 4 2 | Out-Null; Arrow-Is $true; $arrow = Controls | ? { $_.Current.AutomationId -eq 'tray' }
	Truly "arrow is called $($arrow.Current.Name)" ($arrow.Current.Name -eq 'Background apps')
	$arrow.GetCurrentPattern([Windows.Automation.InvokePattern]::Pattern).Invoke(); Grid-Is $true
	$all = Grid-Controls; $names = @($all | % { $_.Current.Name }) -join ' | '; Truly "has $names" ($names -eq 'Tray test, icon 1 | Tray test, icon 2')
	$x, $y = Icon-At 1; Truly "at $($all[1].Current.BoundingRectangle)" ($all[1].Current.BoundingRectangle.Contains($x, $y))
	$all[1].GetCurrentPattern([Windows.Automation.InvokePattern]::Pattern).Invoke(); Tray-Says '2 401'
}
if ($keptBefore) { Set-Content $keptFile $keptBefore -NoNewline } else { Remove-Item $keptFile -EA 0 }
End-Shell
