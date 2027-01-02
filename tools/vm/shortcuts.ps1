# Checks every default shortcut and the config file with real key presses. Run
# like tiling.ps1, without touching the keyboard. Replaces the config.
param([string]$Wm, [string]$Only = '*')
. "$PSScriptRoot\common.ps1"

$Alt = 0x12; $Ctrl = 0x11; $Shift = 0x10; $Tab = 9
$ArrowLeft = 0x25; $ArrowUp = 0x26; $ArrowRight = 0x27; $ArrowDown = 0x28
function Letter($c) { [int][char]$c }
function Focused($want) { for ($i = 0; $i -lt 20; $i++) { if ([U]::Title() -eq $want) { return }; Start-Sleep -Milliseconds 100 }; throw "focus is on '$([U]::Title())', not $want" }
function Shows($text) { for ($i = 0; $i -lt 30; $i++) { if ([U]::Message() -like $text) { return }; Start-Sleep -Milliseconds 100 }; throw "message is '$([U]::Message())', not $text" }
function Save($text) { [IO.File]::WriteAllText($config, $text) }

Remove-Item $config -EA 0
Start-Wm

Check 'default config is created' { Truly 'no file' ((Get-Content $config -Raw) -like '*mod-key "Alt"*') ; Shows '' }
Check 'focus left and right' {
	'a', 'b', 'c' | % { Open $_ | Out-Null }
	[U]::Press($Alt, $ArrowRight); Focused c
	[U]::Press($Alt, $ArrowLeft); Focused b; [U]::Press($Alt, $ArrowLeft); Focused a; Is a $left; Offscreen c
	[U]::Press($Alt, $ArrowRight); Focused b
}
Check 'move left and right' {
	Open a | Out-Null; Open b | Out-Null
	[U]::Press($Alt, $Ctrl, $ArrowLeft); Is b $left; Is a $right
	[U]::Press($Alt, $Ctrl, $ArrowRight); Is a $left; Is b $right
}
Check 'widths' {
	Open a | Out-Null; $room = $W - $g
	[U]::Press($Alt, (Letter E)); Is a "$g,$g $([math]::Truncate($room * 2 / 3) - $g)x$tall"
	[U]::Press($Alt, (Letter E)); Is a "$g,$g $([math]::Truncate($room / 3) - $g)x$tall"
	[U]::Press($Alt, (Letter E)); Is a $left
	[U]::Press($Alt, (Letter W)); Is a "$g,$g $($W - 2 * $g)x$tall"
	[U]::Press($Alt, (Letter W)); Is a $left
}
Check 'fullscreen' {
	Open a | Out-Null
	[U]::Press($Alt, (Letter F)); Is a "0,0 $($screen.Bounds.Width)x$SH"
	[U]::Press($Alt, (Letter F)); Is a $left
}
Check 'floating' {
	Open a | Out-Null; [U]::Press($Alt, (Letter V)); Start-Sleep -Milliseconds 500
	Truly "size $(Size a)" ((Size a) -notlike "*x$tall")
	[U]::Press($Alt, (Letter V)); Is a $left
}
Check 'close' {
	$a = Open a; [U]::Press($Alt, (Letter Q)); Truly 'still open' ($a.WaitForExit(3000))
}
Check 'all nine workspaces' {
	Open a | Out-Null
	foreach ($n in (2..9) + 1) {
		$key = 0x30 + $n; $other = if ($n -eq 1) { 0x32 } else { 0x31 }
		[U]::Press($Alt, $Ctrl, $key); Is a $left
		[U]::Press($Alt, $other); Start-Sleep -Milliseconds 200; Offscreen a; Truly 'a still has the keyboard' ([U]::Title() -ne 'a')
		[U]::Press($Alt, $key); Is a $left; Focused a
	}
	[U]::Press($Alt, $ArrowDown); Start-Sleep -Milliseconds 200; Offscreen a
	[U]::Press($Alt, $ArrowUp); Is a $left; Focused a
}
Check 'monitor shortcuts with one monitor' {
	Open a | Out-Null
	foreach ($arrow in $ArrowLeft, $ArrowRight) {
		[U]::Press($Alt, $Shift, $arrow); [U]::Press($Alt, $Ctrl, $Shift, $arrow); Is a $left; Focused a
	}
}
Check 'widths with a minimum' {
	Open a min ($half + 100) | Out-Null; Start-Sleep 1; [U]::Press($Alt, (Letter E))
	Is a "$g,$g $([math]::Truncate(($W - $g) * 2 / 3) - $g)x$tall"
}
Check 'floating windows stay in front' {
	Open a | Out-Null; Open f fixed | Out-Null; [U]::Press($Alt, $ArrowLeft); Focused a; Start-Sleep -Milliseconds 500
	Truly 'a covers f' ([U]::Above('f', 'a'))
}
Check 'a growing float takes no focus' {
	$a = Open a; $f = Open f grow; [U]::Press($Alt, $ArrowLeft); Focused a; $before = Size f; Start-Sleep 3
	Truly 'f did not grow' ((Size f) -ne $before); Open b | Out-Null; [U]::Press($Alt, $ArrowLeft); Focused a
	[U]::Press($Alt, (Letter Q)); Truly 'a is still open' ($a.WaitForExit(2000)); Truly 'f got closed' (-not $f.HasExited)
}
Check 'games keep their shortcuts' {
	Open a | Out-Null; $game = Open game full; [U]::Press($Alt, (Letter Q)); [U]::Press($Alt, (Letter W)); Start-Sleep -Milliseconds 500
	Truly 'the game got closed' (-not $game.HasExited); Is game "0,0 $($screen.Bounds.Width)x$SH"
	[U]::Press($Alt, 0x32); Start-Sleep -Milliseconds 300; Truly 'cannot leave' ([U]::Title() -ne 'game'); [U]::Press($Alt, 0x31); Focused game
	$game.Kill(); Focused a; $x = $opened[0]; [U]::Press($Alt, (Letter Q)); Truly 'shortcuts did not return' ($x.WaitForExit(2000))
}
Check 'opens a terminal' {
	$before = (Get-Process powershell).Id; [U]::Press($Alt, (Letter T))
	for ($i = 0; $i -lt 50 -and -not $new; $i++) { Start-Sleep -Milliseconds 200; $new = Get-Process powershell | ? { $_.Id -notin $before -and $_.MainWindowHandle -ne 0 } }
	Truly 'nothing opened' $new; $new | Stop-Process
}
Check 'a missing program is explained' {
	Save "binds {`n Alt+T { spawn `"nope.exe`"; }`n}"; Start-Sleep 1
	[U]::Press($Alt, (Letter T)); Shows "*nope.exe*"; Remove-Item $config
	Save 'layout { gaps 10; }'; Start-Sleep 1; Shows ''
}
Check 'shortcuts leave menus closed' {
	Open t text | Out-Null; Focused t
	[U]::Press($Alt, (Letter E)); [U]::Press((Letter X)); Focused 'typed x'
}
Check 'AltGr types Polish letters' {
	Open t text | Out-Null; Focused t; [U]::Layout('00000415')
	[U]::Press(0xa2, 0xa5, (Letter A)); [U]::Press(0xa2, 0xa5, (Letter E)); Focused "typed $([char]0x105)$([char]0x119)"
}
Check 'Alt+Tab scrolls to a hidden window' {
	'a', 'b', 'c' | % { Open $_ | Out-Null }; [U]::Press($Alt, $ArrowLeft); [U]::Press($Alt, $ArrowLeft); Focused a
	[U]::Press($Alt, $ArrowRight); [U]::Press($Alt, $ArrowRight); Focused c; Offscreen a
	# From the last used on: c, b, a.
	[U]::Hold($Alt); [U]::Press($Tab); [U]::Press($Tab); [U]::Release($Alt); Focused a; Is a $left
}
Check 'saving applies new gaps' {
	Open a | Out-Null; Is a $left; Save 'layout { gaps 0; }'
	Is a "0,0 $([math]::Truncate($W / 2))x$H"; Save 'layout { gaps 10; }'; Is a $left
}
Check 'saving by replacing the file' {
	Open a | Out-Null; [IO.File]::WriteAllText("$config.new", 'layout { gaps 0; }')
	[IO.File]::Replace("$config.new", $config, [NullString]::Value); Is a "0,0 $([math]::Truncate($W / 2))x$H"
	Save 'layout { gaps 10; }'; Is a $left
}
Check 'a mistake names its line and changes nothing' {
	Open a | Out-Null; Save "layout {`n gaps 10`n new-widnow `"half`"`n}"; Shows '*line 3*new-widnow*'
	Open b | Out-Null; Is a $left; [U]::Press($Alt, $ArrowLeft); Focused a
	Save 'layout { gaps 10; }'; Shows ''
}
Check 'taken shortcuts are listed' {
	$wmp.Kill(); Truly 'cannot take it' ([U]::RegisterHotKey([IntPtr]::Zero, 7, 1, (Letter Q)))
	try { Start-Wm; Shows '*Mod+Q*' } finally { [U]::UnregisterHotKey([IntPtr]::Zero, 7) | Out-Null }
	Open a | Out-Null; Is a $left; $wmp.Kill(); Start-Sleep -Milliseconds 300; Start-Wm; Shows ''
}
Check 'config that is empty for a moment changes nothing' {
	Open a | Out-Null; $wide = "0,0 $([math]::Truncate($W / 2))x$H"
	Save 'layout { gaps 0; }'; Is a $wide
	Save ''; Start-Sleep -Milliseconds 900; Is a $wide
	Save 'layout { gaps 0; } // saved'; Start-Sleep -Milliseconds 900; Is a $wide
	Save ''; Start-Sleep 3; Is a $left
}
Check 'own config survives a restart' {
	Save '// mine'; $wmp.Kill(); Start-Sleep -Milliseconds 300; Start-Wm; Truly 'overwritten' ((Get-Content $config -Raw) -eq '// mine')
}
Check 'quit brings windows back' {
	$note = 'Untitled - Notepad'; $opened += Start-Process notepad -PassThru; Start-Sleep 2
	'b', 'c', 'd' | % { Open $_ | Out-Null }; Offscreen $note; Offscreen b
	[U]::ShowWindowAsync([U]::Find($note), 7) | Out-Null; Start-Sleep -Milliseconds 500; [U]::Press($Alt, $Shift, (Letter E))
	Truly 'still running' ($wmp.WaitForExit(3000)); Truly "exit code $($wmp.ExitCode)" ($wmp.ExitCode -eq 0); Start-Sleep 1
	[U]::ShowWindowAsync([U]::Find($note), 9) | Out-Null; Start-Sleep -Milliseconds 500
	$note, 'b', 'c', 'd' | % { Onscreen $_ }
	Stop-Process -Name notepad
}
End-Checks
