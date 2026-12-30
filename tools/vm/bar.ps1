# Checks the bar. Run like tiling.ps1, with memphis-bar.exe and
# memphis-launcher.exe next to memphis-wm.exe. Closes explorer, which comes
# back at the end.
param([string]$Wm, [string]$Only = '*')
. "$PSScriptRoot\common.ps1"

. "$PSScriptRoot\as-shell.ps1"

Check 'shows up and takes its space' { Bar-Is $true; Work-Is $reserved }
Check 'windows stay above it' {
	Open one | Out-Null
	$f = [int[]]([U]::Frame('one') -split '[, x]')
	Truly "ends at $($f[1] + $f[3])" ($f[1] + $f[3] -lt $SH - 68 * $scale)
}
Check 'workspaces' {
	Open one | Out-Null
	[M]::Click((Tab-At 2), $row); Offscreen 'one'
	[M]::Click((Tab-At 1), $row); Onscreen 'one'; Title-Is 'one'
}
Check 'a click goes through the windows of an app' {
	Open one | Out-Null; Open two | Out-Null; Title-Is 'two'
	[M]::Click($middle, $row); Title-Is 'one'
	[M]::Click($middle, $row); Title-Is 'two'
}
Check 'a click finds a window elsewhere' {
	Open one | Out-Null
	[M]::Click((Tab-At 2), $row); Offscreen 'one'
	[M]::Click($middle, $row); Onscreen 'one'; Title-Is 'one'
}
Check 'middle click closes' {
	Open one | Out-Null; [M]::Middle($middle, $row)
	Until 'one is still there' { [U]::Find('one') -eq [IntPtr]::Zero }
}
Check 'never takes the keyboard' {
	Open one | Out-Null; [M]::Click([int]($SW - 60 * $scale), $row); Title-Is 'one'
}
Check 'the logo opens the launcher' {
	[M]::Click([int](40 * $scale), $row)
	$panel = [U]::FindWindow('memphis-launcher', 'Launcher')
	Until 'no launcher' { [U]::IsWindowVisible($panel) }; [U]::Press(27)
}
Check 'the wheel changes the volume' {
	$before = [M]::Volume(); [M]::Move([int]($SW - 170 * $scale), $row)
	[M]::Wheel(-2); $after = [M]::Volume(); [M]::Wheel(2)
	Truly "from $before to $after" ($after -eq $before - 4)
}
Check 'works with the keyboard' {
	Open one | Out-Null
	[U]::Press($Alt, 0x42); Title-Is 'Bar'; Focus-Is 'workspace-1'
	[U]::Press(0x25); Focus-Is 'launcher'
	[U]::Press(0x25); Focus-Is 'clock'
	[U]::Press(27); Title-Is 'one'
	[U]::Press($Alt, 0x42); Title-Is 'Bar'; [U]::Press(0x27); Focus-Is 'workspace-2'
	[U]::Press(13); Offscreen 'one'
	[U]::Press($Alt, 0x42); Title-Is 'Bar'; Focus-Is 'workspace-2'
	[U]::Press(0x27); Focus-Is 'app-*testwin.exe'; [U]::Press(13); Title-Is 'one'
	[U]::Press($Alt, 0x42); [U]::Press(0x27); [U]::Press(0x27); Focus-Is 'app-*testwin.exe'
	[U]::Press(0x2e); Until 'one is still there' { [U]::Find('one') -eq [IntPtr]::Zero }
	Focus-Is 'workspace-1'; [U]::Press(27)
}
Check 'leaves an empty workspace' {
	[U]::Press($Alt, 0x42); Title-Is 'Bar'; [U]::Press(27)
	Until 'still has the focus' { -not (Focused) } 20
	[U]::Press($Alt, 0x42); [U]::Press($Alt, 0x73); Bar-Is $true; [U]::Press(27)
}
Check 'screen readers can use it' {
	Open one | Out-Null
	$all = Controls; $names = @($all | % { $_.Current.Name })
	"        $($names -join ' | ')"
	foreach ($want in 'Launcher', 'Workspace 1', 'Workspace 2', 'testwin') { Truly "no $want" ($names -contains $want) }
	$two = $all | ? { $_.Current.Name -eq 'Workspace 2' }
	Truly "at $($two.Current.BoundingRectangle)" ($two.Current.BoundingRectangle.Contains((Tab-At 2), $row))
	$two.GetCurrentPattern([Windows.Automation.InvokePattern]::Pattern).Invoke(); Start-Sleep -Milliseconds 500; Offscreen 'one'
	[M]::Click((Tab-At 1), $row)
}
function Popup-Is($shown) { Until "popup is not $(if ($shown) { 'shown' } else { 'hidden' })" { [U]::IsWindowVisible([U]::FindWindow('memphis-popup', 'Volume and brightness')) -eq $shown } }
Check 'volume keys' {
	Open one | Out-Null; $before = [M]::Volume()
	[U]::Press(0xae); [U]::Press(0xae); Popup-Is $true; Title-Is 'one'
	$after = [M]::Volume(); [U]::Press(0xaf); [U]::Press(0xaf); $again = [M]::Volume()
	Truly "$before, $after, $again" ($after -eq $before - 4 -and $again -eq $before)
	[U]::Press(0xad); Truly 'not muted' ([M]::Muted()); [U]::Press(0xad); Truly 'still muted' (-not [M]::Muted())
	Popup-Is $false
}
Check 'volume keys in fullscreen programs' {
	Open big full | Out-Null; Bar-Is $false; $before = [M]::Volume()
	[U]::Press(0xae); Start-Sleep -Milliseconds 200; $after = [M]::Volume(); Popup-Is $false; [U]::Press(0xaf)
	Truly "from $before to $after" ($after -eq $before - 2)
}
Check 'hides for fullscreen programs' {
	$p = Open big full; Bar-Is $false; $p.Kill(); Bar-Is $true
}
Check 'comes back after a crash' {
	Stop-Process -Name memphis-bar -Force; Start-Sleep -Milliseconds 300
	Bar-Is $true; Work-Is $reserved
	Open one | Out-Null; [M]::Click((Tab-At 2), $row); Offscreen 'one'; [M]::Click((Tab-At 1), $row)
}
Check 'rests, and stays small' {
	$p = Get-Process memphis-bar; $cpu = $p.CPU; Start-Sleep 5; $p.Refresh()
	$size = [math]::Round($p.PrivateMemorySize64 / 1MB, 1)
	"        $size MiB, $([math]::Round(($p.CPU - $cpu) * 1000)) ms in 5 s"
	Truly 'busy while nothing happens' ($p.CPU - $cpu -lt 0.05); Truly "$size MiB" ($size -lt 10)
}
Check 'follows the text size' {
	$key = 'HKCU:\Software\Microsoft\Accessibility'; $old = (Get-ItemProperty $key -EA 0).TextScaleFactor
	$wm = [U]::FindWindow('memphis', 'memphis')
	try {
		Set-ItemProperty $key TextScaleFactor 125 -Type DWord
		[M]::SettingsChanged($wm)
		Work-Is "0 0 $SW $($SH - [math]::Truncate(68 * $scale * 1.25))"
	} finally {
		if ($old) { Set-ItemProperty $key TextScaleFactor $old } else { Remove-ItemProperty $key TextScaleFactor }
		[M]::SettingsChanged($wm)
	}
	Work-Is $reserved
}
Check 'gives the space back' {
	[U]::PostMessage([U]::FindWindow('memphis', 'memphis'), 0x10, [IntPtr]::Zero, [IntPtr]::Zero) | Out-Null
	Until 'wm still runs' { $wmp.HasExited }; Until 'bar still runs' { -not (Get-Process memphis-bar -EA 0) }
	Until 'no explorer' { [U]::FindWindow('Shell_TrayWnd', [NullString]::Value) -ne [IntPtr]::Zero } 100
	Truly "work area is $([M]::Work())" ([M]::Work() -ne $reserved)
}
End-Shell
