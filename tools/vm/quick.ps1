# Checks quick settings. Run like bar.ps1, with memphis-quick.exe next to the
# others. Never presses anything that ends the session.
param([string]$Wm, [string]$Only = '*')
. "$PSScriptRoot\common.ps1"
. "$PSScriptRoot\as-shell.ps1"

function Quick { [U]::FindWindow('memphis-quick', 'Quick settings') }
function Quick-Is($open) { Until "quick settings are not $(if ($open) { 'open' } else { 'closed' })" { ((Get-Process memphis-quick -EA 0) -and [U]::IsWindowVisible((Quick))) -eq $open -or (-not $open -and -not (Get-Process memphis-quick -EA 0)) } }
function Open-Quick { Close-Quick; [U]::Press($Alt, 0x41); Quick-Is $true; Start-Sleep -Milliseconds 400 }
function Close-Quick { if (Get-Process memphis-quick -EA 0) { [U]::PostMessage((Quick), 0x10, [IntPtr]::Zero, [IntPtr]::Zero) | Out-Null }; Quick-Is $false }
function Parts { @($A::FromHandle((Quick)).FindAll('Children', [Windows.Automation.Condition]::TrueCondition)) }
function Part($id) { $p = Parts | ? { $_.Current.AutomationId -eq $id } | select -First 1; if (-not $p) { throw "no $id" }; $p }
function Has-Focus { Parts | ? { $_.Current.HasKeyboardFocus } | % { $_.Current.AutomationId } }
function Click-Part($id, $share = 0.5) { $r = (Part $id).Current.BoundingRectangle; [M]::Click([int]($r.X + $r.Width * $share), [int]($r.Y + $r.Height / 2)) }
function Switch-State($id) { "$((Part $id).GetCurrentPattern([Windows.Automation.TogglePattern]::Pattern).Current.ToggleState)" }
function Is-Dark { (Get-ItemProperty HKCU:\Software\Microsoft\Windows\CurrentVersion\Themes\Personalize).AppsUseLightTheme -eq 0 }
$status = [int]($SW - 170 * $scale)
Bar-Is $true

Check 'opens and closes with the shortcut' {
	Open one | Out-Null; Open-Quick; Title-Is 'Quick settings'
	[U]::Press($Alt, 0x41); Quick-Is $false; Title-Is 'one'
}
Check 'opens fast' {
	$times = 1..4 | % { Quick-Is $false; Start-Sleep -Milliseconds 300; $t = [Diagnostics.Stopwatch]::StartNew(); [U]::Press($Alt, 0x41); while (-not [U]::IsWindowVisible((Quick)) -and $t.ElapsedMilliseconds -lt 3000) { [Threading.Thread]::Sleep(1) }; $t.ElapsedMilliseconds; Close-Quick }
	# Pressing the keys takes 150 ms on its own.
	"        $($times -join ', ') ms with the key press"
	Truly 'too slow' (($times | sort)[1] -lt 300)
}
Check 'a click on the icons opens and closes it' {
	[M]::Click($status, $row); Quick-Is $true; Title-Is 'Quick settings'
	[M]::Click($status, $row); Quick-Is $false; Start-Sleep -Milliseconds 500; Quick-Is $false
}
Check 'opens again right after closing' { 1..15 | % { [U]::Press($Alt, 0x41); Quick-Is $true; Close-Quick } }
Check 'escape gives the keyboard back' { Open one | Out-Null; Open-Quick; [U]::Press(27); Quick-Is $false; Title-Is 'one' }
Check 'a click elsewhere closes it' {
	Open-Quick; [M]::Click(200, 200); Quick-Is $false
	Open one | Out-Null; Open-Quick; [M]::Click(200, 200); Quick-Is $false; Title-Is 'one'
}
Check 'a fullscreen program closes it' { Open-Quick; Open big full | Out-Null; Quick-Is $false }
Check 'sits above the bar' {
	Open-Quick; $r = $A::FromHandle((Quick)).Current.BoundingRectangle
	Truly "is at $r" ($r.Bottom -le $SH - 68 * $scale -and $r.Right -le $SW -and $r.Top -ge 0); Close-Quick
}
Check 'sound' {
	$before = [M]::Volume(); Open-Quick
	Click-Part 'volume' 0.5; $half = [M]::Volume(); Truly "at $half" ([math]::Abs($half - 50) -le 1)
	Truly 'the slider says something else' ((Part 'volume').GetCurrentPattern([Windows.Automation.RangeValuePattern]::Pattern).Current.Value -eq $half)
	Click-Part 'volume' 0.05; Truly 'not muted' ([M]::Muted()); Click-Part 'volume' 0.05; Truly 'still muted' (-not [M]::Muted())
	(Part 'volume').GetCurrentPattern([Windows.Automation.RangeValuePattern]::Pattern).SetValue($before); Start-Sleep -Milliseconds 300
	Truly "back at $([M]::Volume())" ([M]::Volume() -eq $before); Close-Quick
}
Check 'dark mode' {
	$before = Is-Dark; Open-Quick; Click-Part 'dark mode'
	try { Truly 'nothing changed' ((Is-Dark) -ne $before); Truly 'the tile says something else' ((Switch-State 'dark mode') -eq $(if ($before) { 'Off' } else { 'On' })) }
	finally { Click-Part 'dark mode' }
	Truly 'not back' ((Is-Dark) -eq $before); Close-Quick
}
Check 'stay awake outlives the panel' {
	Truly 'something else keeps it awake' (-not [M]::Awake())
	Open-Quick; Click-Part 'stay awake'; Close-Quick
	Truly 'nothing keeps it awake' ([M]::Awake())
	Open-Quick; Truly 'forgotten' ((Switch-State 'stay awake') -eq 'On'); Click-Part 'stay awake'; Close-Quick
	Truly 'still awake' (-not [M]::Awake())
}
Check 'the power list' {
	Open-Quick; Click-Part 'power'; $names = @(Parts | % { $_.Current.Name })
	"        $($names -join ' | ')"
	foreach ($want in 'Lock', 'Sleep', 'Sign out', 'Restart', 'Shut down') { Truly "no $want" ($names -contains $want) }
	[U]::Press(27); Quick-Is $true; Truly 'still open' (@(Parts | % { $_.Current.Name }) -notcontains 'Lock'); [U]::Press(27); Quick-Is $false
}
Check 'works with the keyboard' {
	Open-Quick; [U]::Press(9); $first = Has-Focus; Truly 'no focus' $first
	$seen = @($first); for ($i = 0; $i -lt 12; $i++) { [U]::Press(9); $now = Has-Focus; if ($now -eq $first) { break }; $seen += $now }
	Truly "only $($seen -join ', ')" ($seen.Count -eq (Parts).Count)
	$v = [M]::Volume(); while ((Has-Focus) -ne 'volume') { [U]::Press(9) }; [U]::Press(0x25); [U]::Press(0x25)
	$after = [M]::Volume(); [U]::Press(0x27); [U]::Press(0x27); Truly "from $v to $after" ($after -eq $v - 4); Close-Quick
}
Check 'settings open the config' {
	Open-Quick; Click-Part 'settings'; Quick-Is $false
	Until 'no editor' { Get-Process notepad -EA 0 }; Stop-Process -Name notepad -Force -EA 0
}
Check 'ends with the bar' { Open-Quick; Stop-Process -Name memphis-bar -Force; Quick-Is $false; Bar-Is $true }
End-Shell
