# Checks tiling on real Windows. Run in a normal session with memphis-wm.exe
# as the first argument. Prints "ok" or "FAILED" for every check.
param([string]$Wm, [string]$Only = '*')
. "$PSScriptRoot\common.ps1"

Start-Wm

Check 'three windows tile and scroll' {
	Open a | Out-Null; Is a $left
	Open b | Out-Null; Is a $left; Is b $right
	Open c | Out-Null; Is c $last; Is b $beforeLast
	Offscreen a
}
Check 'killing one closes the hole' {
	Open a | Out-Null; $b = Open b; Open c | Out-Null; $b.Kill(); Is a $left; Is c $right
}
Check 'hiding and showing' {
	Open a | Out-Null; Open b | Out-Null; $h = [U]::Find('a')
	[U]::ShowWindowAsync($h, 0) | Out-Null; Is b $left
	[U]::ShowWindowAsync($h, 5) | Out-Null; Start-Sleep 1
	Truly "a isn't tiled: $([U]::Frame('a'))" ((Size a) -eq "${half}x$tall")
}
Check 'minimizing and restoring' {
	Open a | Out-Null; Open b | Out-Null; $h = [U]::Find('a')
	[U]::ShowWindowAsync($h, 6) | Out-Null; Is b $left
	[U]::ShowWindowAsync($h, 9) | Out-Null; Start-Sleep 1
	Truly "a isn't tiled: $([U]::Frame('a'))" ((Size a) -eq "${half}x$tall")
}
Check 'maximizing twice' {
	Open a | Out-Null; $h = [U]::Find('a')
	[U]::ShowWindowAsync($h, 3) | Out-Null; Is a "$g,$g $($W - 2 * $g)x$tall"
	[U]::ShowWindowAsync($h, 3) | Out-Null; Is a $left
}
Check 'dialog floats' {
	Open a dialog | Out-Null; Is a $left
	Truly "dialog has size $(Size 'a dialog')" ((Size 'a dialog') -notlike "*x$tall")
}
Check 'fixed size floats' { Open a fixed | Out-Null; Truly "size $(Size a)" ((Size a) -notlike "*x$tall") }
Check 'small window floats' { Open a normal 250 | Out-Null; Truly "size $(Size a)" ((Size a) -notlike "*x$tall") }
Check 'too wide window keeps its width' {
	$min = $half + 100; Open a min $min | Out-Null; Open b | Out-Null; Is b "$($W - $g - $half),$g ${half}x$tall"
}
Check 'hung program blocks nothing' {
	Open a | Out-Null; $b = Open b; [U]::NtSuspendProcess($b.Handle) | Out-Null
	Open c | Out-Null; Truly "size $(Size c)" ((Size c) -eq "${half}x$tall")
}
Check 'slow programs get tiled anyway' {
	Open a slow 900 | Out-Null; Start-Sleep 1; Is a $left
	Open b slowmax | Out-Null; Start-Sleep 1; Is b $right; Is a $left
}
Check 'fullscreen window is left alone' {
	Open a | Out-Null; Open game full | Out-Null
	Is game "0,0 $($screen.Bounds.Width)x$SH"; Is a $left
}
Check 'new windows get focus' {
	Open a | Out-Null; Click-At ($g + 60) ($g + 200)
	'b', 'c' | % { Open-Background $_; Truly "focus is on $([U]::Title()), not $_" ([U]::Title() -eq $_) }
}
Check 'new windows get focus from the taskbar' {
	Open a | Out-Null; Click-At ([int]($W / 5)) ($SH - 15)
	Truly "the taskbar has no focus" ([U]::GetForegroundWindow() -eq [U]::FindWindow('Shell_TrayWnd', $null))
	Open-Background b; Truly "focus is on $([U]::Title())" ([U]::Title() -eq 'b')
}
Check 'new windows get no focus from a game' {
	Open a | Out-Null; Open game full | Out-Null; Click-At ([int]($W / 2)) ([int]($H / 2))
	Open-Background b; Truly "focus is on $([U]::Title())" ([U]::Title() -eq 'game')
}
Check 'hidden taskbar gives more room' {
	Open a | Out-Null; Is a $left
	try {
		[U]::AutoHide($true); Start-Sleep 2
		Truly "height is $(Size a)" ([int](Size a).Split('x')[1] -gt $tall)
	} finally { [U]::AutoHide($false); Start-Sleep 2 }
	Is a $left
}
Check 'windows come back after a kill' {
	Open a | Out-Null; Open b | Out-Null; Open c | Out-Null
	$wmp.Kill(); Start-Sleep -Milliseconds 500; Start-Wm
	'a', 'b', 'c' | % { Truly "$_ isn't tiled: $([U]::Frame($_))" ((Size $_) -eq "${half}x$tall") }
}
Check 'idle uses no processor time' {
	Open a | Out-Null; Open b | Out-Null; $wmp.Refresh(); $before = $wmp.TotalProcessorTime
	Start-Sleep 30; $wmp.Refresh(); $used = ($wmp.TotalProcessorTime - $before).TotalMilliseconds
	Truly "$used ms" ($used -lt 50)
}
Check 'closing brings windows back' {
	Open a | Out-Null; Open b | Out-Null; Open c | Out-Null
	taskkill /pid $wmp.Id | Out-Null
	Truly "still running" ($wmp.WaitForExit(3000)); Truly "exit code $($wmp.ExitCode)" ($wmp.ExitCode -eq 0)
	Start-Sleep 1
	'a', 'b', 'c' | % { Onscreen $_ }
	Start-Wm
}
End-Checks
