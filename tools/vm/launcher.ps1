# Checks the launcher. Run like tiling.ps1, with memphis-launcher.exe next to
# memphis-wm.exe and without touching the keyboard. Replaces the config.
# "alone *" are the slow ones that need no memphis-wm.exe, "keys *" the others.
param([string]$Wm, [string]$Only = '*')
. "$PSScriptRoot\common.ps1"

$exe = Join-Path (Split-Path $Wm) 'memphis-launcher.exe'
$toggleMessage = 0x8001
# Bigger text shows fewer rows.
Remove-ItemProperty HKCU:\Software\Microsoft\Accessibility TextScaleFactor -EA 0

Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes
$A = [Windows.Automation.AutomationElement]
$Alt = 0x12; $Ctrl = 0x11; $Shift = 0x10; $Enter = 13; $Esc = 27; $Down = 0x28; $Up = 0x26
function Letter($c) { [int][char]([string]$c).ToUpper() }

# Types on a US keyboard.
function Enter-Text($text) {
	foreach ($c in $text.ToCharArray()) {
		switch -CaseSensitive ($c) {
			'>' { [U]::Press($Shift, 0xbe) } '=' { [U]::Press(0xbb) } ':' { [U]::Press($Shift, 0xba) }
			'+' { [U]::Press($Shift, 0xbb) } '*' { [U]::Press($Shift, 0x38) } '.' { [U]::Press(0xbe) } ' ' { [U]::Press(0x20) }
			'-' { [U]::Press(0xbd) } '/' { [U]::Press(0xbf) } '\' { [U]::Press(0xdc) }
			default { [U]::Press((Letter $c)) }
		}
	}
}
function Window { [U]::FindWindow('memphis-launcher', 'Launcher') }
function Panel-Is($shown) {
	for ($i = 0; $i -lt 40; $i++) { $w = Window; if (($w -ne [IntPtr]::Zero -and [U]::IsWindowVisible($w)) -eq $shown) { return }; Start-Sleep -Milliseconds 50 }
	throw "panel is not $(if ($shown) { 'open' } else { 'closed' })"
}
function Open-Panel { if ([U]::IsWindowVisible((Window))) { [U]::Press($Alt, (Letter D)); Panel-Is $false }; [U]::Press($Alt, (Letter D)); Panel-Is $true; Start-Sleep -Milliseconds 150 }
function Part($id) { $A::FromHandle((Window)).FindFirst('Descendants', (New-Object Windows.Automation.PropertyCondition $A::AutomationIdProperty, $id)) }
function Text { (Part 'text').GetCurrentPattern([Windows.Automation.ValuePattern]::Pattern).Current.Value }
function Items { @((Part 'results').FindAll('Children', [Windows.Automation.Condition]::TrueCondition) | % { $_.Current.Name }) }
function Detail($name) { ((Part 'results').FindAll('Children', [Windows.Automation.Condition]::TrueCondition) | ? { $_.Current.Name -eq $name } | select -First 1).Current.ItemStatus }
function Chosen { (Part 'results').GetCurrentPattern([Windows.Automation.SelectionPattern]::Pattern).Current.GetSelection() | % { $_.Current.Name } }
function Until($what, [scriptblock]$test, $tries = 40) { for ($i = 0; $i -lt $tries; $i++) { if (& $test) { return }; Start-Sleep -Milliseconds 100 }; throw $what }
function Text-Is($want) { Until "text is '$(Text)', not '$want'" { (Text) -ceq $want } 10 }
function Focused($want) { Until "keyboard is in '$([U]::Title())', not $want" { [U]::Title() -eq $want } 20 }

# Starts the launcher without memphis-wm.exe. $stand is the process it belongs to.
function Start-Alone {
	$script:stand = Start-Process ping '-n 1000 127.0.0.1' -WindowStyle Hidden -PassThru
	$script:lp = Start-Process $exe $stand.Id -PassThru; $null = $lp.Handle
	for ($i = 0; $i -lt 50 -and [U]::FindWindow('memphis-launcher', 'Launcher') -eq [IntPtr]::Zero; $i++) { Start-Sleep -Milliseconds 50 }
	$script:lw = [U]::FindWindow('memphis-launcher', 'Launcher'); Truly 'no window' ($lw -ne [IntPtr]::Zero)
}
function Stop-Alone { $lp, $stand | ? { $_ -and -not $_.HasExited } | % { $_.Kill() } }
function Toggle($shown) {
	[U]::PostMessage($lw, $toggleMessage, [U]::MonitorFromWindow([IntPtr]::Zero, 1), [IntPtr]::Zero) | Out-Null
	$ms = [U]::Wait($lw, $shown, 3000); Truly "shown is not $shown" ([U]::IsWindowVisible($lw) -eq $shown); $ms
}
function Private { $lp.Refresh(); [math]::Round($lp.PrivateMemorySize64 / 1MB, 2) }

Check 'alone memory closed' {
	try {
		Start-Alone; Start-Sleep 1; $fresh = Private
		Toggle $true | Out-Null; Start-Sleep -Milliseconds 300; $shownSize = Private; Toggle $false | Out-Null; Start-Sleep 3; $one = Private
		$later = 1..4 | % { 1..400 | % { Toggle $true | Out-Null; Toggle $false | Out-Null }; Start-Sleep 2; Private }
		"  MiB: started $fresh, open $shownSize, closed $one, after every 400 more $later"
		Truly "closed at $one and $later MiB" ($one -le 25 -and $later[-1] -le 25)
		Truly "keeps growing: $later MiB" ($later[-1] -le $later[0] + 5)
	} finally { Stop-Alone }
}
Check 'alone opens fast' {
	try {
		Start-Alone; $first = Toggle $true; Toggle $false | Out-Null
		$all = 1..20 | % { Start-Sleep -Milliseconds 100; Toggle $true; Toggle $false | Out-Null } | sort
		"  ms: first $([math]::Round($first, 1)), median $([math]::Round($all[10], 1)), slowest $([math]::Round($all[-1], 1))"
		Truly "median $($all[10]) ms" ($all[10] -le 50)
	} finally { Stop-Alone }
}
Check 'alone idle' {
	try {
		Start-Alone; Toggle $true | Out-Null; Toggle $false | Out-Null; Start-Sleep 1; $lp.Refresh(); $before = $lp.TotalProcessorTime
		Start-Sleep 5; $lp.Refresh(); $used = ($lp.TotalProcessorTime - $before).TotalMilliseconds; Truly "used $used ms" ($used -eq 0)
	} finally { Stop-Alone }
}
Check 'alone ends with its parent' {
	try { Start-Alone; $stand.Kill(); Truly 'still running' ($lp.WaitForExit(2000)) } finally { Stop-Alone }
}

if ('keys' -notlike $Only.Split(' ')[0]) { return }

# From here on with memphis-wm.exe and real key presses.
Remove-Item "$env:APPDATA\memphis\*" -EA 0
Start-Wm
Until 'the launcher does not start' { (Window) -ne [IntPtr]::Zero }
[U]::Layout('00000409')

Check 'keys opens and types' {
	Open a | Out-Null; Open-Panel; $at = (Part 'text').Current.BoundingRectangle.Left; Truly "text starts at $at" ([math]::Abs($at - 73 * $dpi / 96 - ($screen.Bounds.Width - 610 * $dpi / 96) / 2) -lt 3)
	Enter-Text 'note 12'; Text-Is 'note 12'; Focused 'Launcher'
}
Check 'keys second press closes' { Open a | Out-Null; Open-Panel; [U]::Press($Alt, (Letter D)); Panel-Is $false; Focused a; Open-Panel; Text-Is '' }
Check 'keys esc clears, then closes' {
	Open a | Out-Null; Open-Panel; Enter-Text 'ab'; [U]::Press($Esc); Text-Is ''; Panel-Is $true; [U]::Press($Esc); Panel-Is $false; Focused a
}
Check 'keys click elsewhere closes' {
	Open a | Out-Null; Open-Panel; [Windows.Forms.Cursor]::Position = New-Object Drawing.Point 30, ($H - 60); [U]::Click(); Panel-Is $false; Focused a
}
Check 'keys editing keys' {
	Open-Panel; Enter-Text 'one two'; [U]::Press($Ctrl, 8); Text-Is 'one '; [U]::Press(0x24); Enter-Text 'x'; Text-Is 'xone '
	[U]::Press($Ctrl, (Letter A)); [U]::Press($Ctrl, (Letter X)); Text-Is ''; [U]::Press($Ctrl, (Letter V)); [U]::Press($Ctrl, (Letter V)); Text-Is 'xone xone '
	[U]::Press($Shift, 0x24); [U]::Press(0x2e); Text-Is ''
}
Check 'keys altgr types letters' {
	Open-Panel; [U]::Layout('00000415'); [U]::Press(0xa5, (Letter L)); [U]::Press(0xa5, (Letter A)); $text = Text; [U]::Layout('00000409'); Truly "text is '$text'" ($text -ceq "$([char]0x142)$([char]0x105)")
}
Check 'keys power list and selection' {
	Open-Panel; Enter-Text ':'; Truly "items: $(Items)" (((Items) -join ',') -eq 'Lock,Sleep,Sign out,Restart,Shut down,Back to the Windows desktop')
	Truly "chosen: $(Chosen)" ((Chosen) -eq 'Lock'); [U]::Press($Down); [U]::Press(9); Truly "chosen: $(Chosen)" ((Chosen) -eq 'Sign out')
	[U]::Press($Shift, 9); Truly "chosen: $(Chosen)" ((Chosen) -eq 'Sleep'); $f = $A::FocusedElement.Current.Name; Truly "a screen reader reads $f" ($f -eq 'Sleep')
	Enter-Text 'sh'; Truly "items: $(Items)" (@(Items)[0] -eq 'Shut down'); $f = $A::FocusedElement.Current.Name; Truly "reads $f" ($f -eq 'Open something')
}
Check 'keys copies a sum' {
	Open a | Out-Null; Open-Panel; Enter-Text '=1234*10'; Truly "items: $(Items)" ((Items) -eq '12340'); [U]::Press($Enter); Panel-Is $false; Focused a
	Truly "clipboard: $([Windows.Forms.Clipboard]::GetText())" ([Windows.Forms.Clipboard]::GetText() -eq '12340')
}
Check 'keys tiles stay' {
	Open a | Out-Null; Open b | Out-Null; $before = [U]::Frame('a') + [U]::Frame('b'); Open-Panel; Start-Sleep -Milliseconds 400
	Truly 'moved while open' ($before -eq [U]::Frame('a') + [U]::Frame('b')); [U]::Press($Esc); Panel-Is $false; Start-Sleep -Milliseconds 300
	Truly 'moved after closing' ($before -eq [U]::Frame('a') + [U]::Frame('b')); Focused b
}
Check 'keys on an empty workspace' { [U]::Press($Alt, 0x35); Open-Panel; Enter-Text 'x'; Text-Is 'x'; [U]::Press($Esc); [U]::Press($Esc); Panel-Is $false; [U]::Press($Alt, 0x31) }
Check 'keys not in a fullscreen program' { Open g full | Out-Null; [U]::Press($Alt, (Letter D)); Start-Sleep -Milliseconds 500; Panel-Is $false }
Check 'keys comes back after a crash, and waits after three' {
	$old = (Get-Process memphis-launcher).Id; Stop-Process -Name memphis-launcher -Force; Until 'not back' { $p = Get-Process memphis-launcher -EA 0; $p -and $p.Id -ne $old }
	# Pressed before it is ready.
	[U]::Press($Alt, (Letter D)); Panel-Is $true; Start-Sleep -Milliseconds 500; Panel-Is $true; [U]::Press($Esc)
	Stop-Process -Name memphis-launcher -Force; Start-Sleep 1; Stop-Process -Name memphis-launcher -Force -EA 0; Start-Sleep 1
	Truly 'still restarting' (-not (Get-Process memphis-launcher -EA 0)); Open-Panel; [U]::Press($Esc); Panel-Is $false
}
Check 'keys no shortcut, no launcher' {
	$text = Get-Content $config -Raw; [IO.File]::WriteAllText($config, $text.Replace('open-launcher', 'close-window')); Until 'still running' { -not (Get-Process memphis-launcher -EA 0) }
	[IO.File]::WriteAllText($config, $text); Until 'not started again' { Get-Process memphis-launcher -EA 0 }
}
Check 'keys ends with memphis-wm' {
	Stop-Process -Name memphis-wm -Force; Until 'still running' { -not (Get-Process memphis-launcher -EA 0) }; Start-Wm; Until 'no window' { (Window) -ne [IntPtr]::Zero }
}
Check 'keys back to the desktop' { Open-Panel; Enter-Text ':back'; [U]::Press($Enter); Truly 'memphis still runs' ($wmp.WaitForExit(4000)); Until 'launcher still runs' { -not (Get-Process memphis-launcher -EA 0) }; Start-Wm; Until 'no window' { (Window) -ne [IntPtr]::Zero } }
End-Checks
