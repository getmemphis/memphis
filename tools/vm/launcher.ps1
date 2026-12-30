# Checks the launcher. Run like tiling.ps1, with memphis-launcher.exe next to
# memphis-wm.exe and without touching the keyboard. Replaces the config.
param([string]$Wm, [string]$Only = '*')
. "$PSScriptRoot\common.ps1"

$exe = Join-Path (Split-Path $Wm) 'memphis-launcher.exe'
$toggleMessage = 0x8001

# Starts the launcher without memphis-wm.exe. $stand is the process it belongs to.
function Start-Alone {
	$script:stand = Start-Process ping '-n 1000 127.0.0.1' -WindowStyle Hidden -PassThru
	$script:lp = Start-Process $exe $stand.Id -PassThru; $null = $lp.Handle
	for ($i = 0; $i -lt 50 -and [U]::FindWindow('memphis-launcher', 'memphis-launcher') -eq [IntPtr]::Zero; $i++) { Start-Sleep -Milliseconds 50 }
	$script:lw = [U]::FindWindow('memphis-launcher', 'memphis-launcher'); Truly 'no window' ($lw -ne [IntPtr]::Zero)
}
function Stop-Alone { $lp, $stand | ? { $_ -and -not $_.HasExited } | % { $_.Kill() } }
function Toggle($shown) {
	[U]::PostMessage($lw, $toggleMessage, [U]::MonitorFromWindow([IntPtr]::Zero, 1), [IntPtr]::Zero) | Out-Null
	$ms = [U]::Wait($lw, $shown, 3000); Truly "shown is not $shown" ([U]::IsWindowVisible($lw) -eq $shown); $ms
}
function Private { $lp.Refresh(); [math]::Round($lp.PrivateMemorySize64 / 1MB, 2) }

Check 'memory closed' {
	try {
		Start-Alone; Start-Sleep 1; $fresh = Private
		Toggle $true | Out-Null; Start-Sleep -Milliseconds 300; $shownSize = Private; Toggle $false | Out-Null; Start-Sleep 3; $one = Private
		$later = 1..5 | % { 1..400 | % { Toggle $true | Out-Null; Toggle $false | Out-Null }; Start-Sleep 2; Private }
		"  MiB: started $fresh, open $shownSize, closed $one, after every 400 more $later"
		Truly "closed at $one and $later MiB" ($one -le 25 -and $later[-1] -le 25)
		Truly "keeps growing: $later MiB" ($later[-1] -le $later[0] + 2)
	} finally { Stop-Alone }
}
Check 'opens fast' {
	try {
		Start-Alone; $first = Toggle $true; Toggle $false | Out-Null
		$all = 1..20 | % { Start-Sleep -Milliseconds 100; Toggle $true; Toggle $false | Out-Null } | sort
		"  ms: first $([math]::Round($first, 1)), median $([math]::Round($all[10], 1)), slowest $([math]::Round($all[-1], 1))"
		Truly "median $($all[10]) ms" ($all[10] -le 50)
	} finally { Stop-Alone }
}
Check 'idle' {
	try {
		Start-Alone; Toggle $true | Out-Null; Toggle $false | Out-Null; Start-Sleep 1; $lp.Refresh(); $before = $lp.TotalProcessorTime
		Start-Sleep 5; $lp.Refresh(); $used = ($lp.TotalProcessorTime - $before).TotalMilliseconds; Truly "used $used ms" ($used -eq 0)
	} finally { Stop-Alone }
}
Check 'ends with its parent' {
	try { Start-Alone; $stand.Kill(); Truly 'still running' ($lp.WaitForExit(2000)) } finally { Stop-Alone }
}
