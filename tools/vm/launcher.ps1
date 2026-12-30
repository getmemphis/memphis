# Checks the launcher. Run like tiling.ps1, with memphis-launcher.exe next to
# memphis-wm.exe and without touching the keyboard. Replaces the config.
# "alone *" are the slow ones that need no memphis-wm.exe, "keys *", "apps *" and "files *" the others.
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
			'-' { [U]::Press(0xbd) } '/' { [U]::Press(0xbf) } '\' { [U]::Press(0xdc) } '%' { [U]::Press($Shift, 0x35) } '"' { [U]::Press($Shift, 0xde) }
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
	foreach ($open in $false, $true) {
		try {
			Start-Alone; if ($open) { Toggle $true | Out-Null }
			$stand.Kill(); Truly 'still running' ($lp.WaitForExit(3000)); Truly "open: $open, exit code $($lp.ExitCode)" ($lp.ExitCode -eq 0)
		} finally { Stop-Alone }
	}
}

if ('keys' -notlike $Only.Split(' ')[0] -and 'apps' -notlike $Only.Split(' ')[0] -and 'files' -notlike $Only.Split(' ')[0]) { return }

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
$menu = "$env:APPDATA\Microsoft\Windows\Start Menu\Programs"
$history = "$env:APPDATA\memphis\history"
function Shortcut($name, $target, $arguments = '') {
	$l = (New-Object -ComObject WScript.Shell).CreateShortcut("$menu\$name.lnk"); $l.TargetPath = $target; $l.Arguments = $arguments; $l.Save()
}
function Close-Panel { if ([U]::IsWindowVisible((Window))) { [U]::Press($Alt, (Letter D)); Panel-Is $false } }
function Finds($text, $name) { Open-Panel; Enter-Text $text; Until "'$text' finds $(Items)" { @(Items)[0] -eq $name } 30 }
function Has-Window($title) { Until "no window $title" { [U]::Find($title) -ne [IntPtr]::Zero } 80 }

if ('apps' -like $Only.Split(' ')[0]) {
	Shortcut 'Qwerty One' $win '"qone" normal 600'; Shortcut 'Qwerty Two' $win '"qtwo" normal 600'; Copy-Item $win "$env:TEMP\gone.exe"; Shortcut 'Zxcv' "$env:TEMP\gone.exe" '"gone" normal 600'; Shortcut 'Qwerty manual' 'C:\Windows\System32\license.rtf'
	Shortcut 'Uninstall Qwerty' 'C:\Windows\System32\msiexec.exe'; "[InternetShortcut]`r`nURL=https://example.com/`r`n" | Set-Content "$menu\Qwerty website.url"
	# Lists them in the background, for the next time.
	Open-Panel; Start-Sleep 3; Close-Panel
}
Check 'apps finds them' { Finds 'notep' 'Notepad'; Finds 'get star' 'Get Started'; Finds 'psh' 'Windows PowerShell'; Close-Panel }
Check 'apps leaves out the rest' { Finds 'qwerty' 'Qwerty One'; Truly "finds $(Items)" (((Items) -join ',') -eq 'Qwerty One,Qwerty Two'); Close-Panel }
Check 'apps enter starts it with the keyboard' {
	Finds 'qwerty o' 'Qwerty One'; [U]::Press($Enter); Has-Window qone; Focused qone; Panel-Is $false
	Finds 'qwerty o' 'Qwerty One'; Truly "detail: $(Detail 'Qwerty One')" ((Detail 'Qwerty One') -eq 'Running'); Close-Panel
}
Check 'apps last opened comes first' {
	Finds 'qwerty t' 'Qwerty Two'; [U]::Press($Enter); Has-Window qtwo; Open-Panel; $i = Items
	Truly "first: $i" ($i[0] -eq 'Qwerty Two' -and $i[1] -eq 'Qwerty One'); Truly 'not marked' ((Detail 'Qwerty Two') -eq 'Last opened')
	Truly "history: $(Get-Content $history)" (@(Get-Content $history).Count -eq 2); Close-Panel
}
Check 'apps ctrl+enter shows the folder' {
	Finds 'qwerty o' 'Qwerty One'; [U]::Press($Ctrl, $Enter); Until "in front: $([U]::Title())" { [U]::Title() -match '^Temp' } 80; $w = [U]::Find([U]::Title()); [U]::PostMessage($w, 0x10, [IntPtr]::Zero, [IntPtr]::Zero) | Out-Null; Start-Sleep 1
}
Check 'apps survive memphis' {
	Finds 'qwerty o' 'Qwerty One'; [U]::Press($Enter); Has-Window qone; Stop-Process $wmp.Id -Force; Until 'launcher still runs' { -not (Get-Process memphis-launcher -EA 0) }
	Truly 'gone' ([U]::Find('qone') -ne [IntPtr]::Zero); Start-Wm; Until 'no window' { (Window) -ne [IntPtr]::Zero }
}
Check 'apps history off' {
	$text = Get-Content $config -Raw; $old = Get-Content $history -Raw; [IO.File]::WriteAllText($config, ($text -replace '(?m)^(\s*)history on', '$1history off')); Truly 'not changed' ((Get-Content $config -Raw) -ne $text); Start-Sleep 1
	Finds 'qwerty t' 'Qwerty Two'; [U]::Press($Enter); Has-Window qtwo; Truly 'written' ((Get-Content $history -Raw) -eq $old); Open-Panel; $i = Items; Close-Panel; [IO.File]::WriteAllText($config, $text); Start-Sleep 1; Truly "still used: $($i[0])" ($i[0] -ne 'Qwerty One')
}
# Windows' own message, which offers to delete the shortcut.
Check 'apps missing program says so once' {
	Remove-Item "$env:TEMP\gone.exe"; Finds 'zxcv' 'Zxcv'; [U]::Press($Enter); Focused 'Problem with Shortcut'; [U]::Press($Esc); Start-Sleep 1; Truly "then says $([U]::Title()): $([U]::Message())" ([U]::Message() -eq '' -and [U]::Title() -ne 'Problem with Shortcut')
}
Check 'apps removed ones are gone' { Remove-Item "$menu\Qwerty Two.lnk"; Start-Sleep 6; Open-Panel; Start-Sleep 1; Enter-Text 'qwerty'; Truly "finds $(Items)" (((Items) -join ',') -eq 'Qwerty One'); Close-Panel }
if ('apps' -like $Only.Split(' ')[0]) { Get-Process testwin -EA 0 | Stop-Process; Remove-Item "$menu\*Qwerty*", "$menu\Zxcv.lnk" }

$docs = [Environment]::GetFolderPath('MyDocuments'); $many = "$env:USERPROFILE\many"; $steam = "$env:TEMP\steam"
function Help { (Part 'text').Current.HelpText }
if ('files' -like $Only.Split(' ')[0]) {
	# A Steam with one game, whose links open a test window.
	New-Item -ItemType Directory -Force "$steam\steamapps\common\Wobbly", "$steam\appcache\librarycache\570", "$docs\qqfolder", 'HKCU:\Software\Valve\Steam', 'HKCU:\Software\Classes\steam\shell\open\command' | Out-Null
	Set-ItemProperty HKCU:\Software\Valve\Steam SteamPath $steam.Replace('\', '/'); Set-ItemProperty HKCU:\Software\Classes\steam 'URL Protocol' ''; Set-ItemProperty HKCU:\Software\Classes\steam\shell\open\command '(default)' "`"$win`" `"%1`" normal 600"
	[IO.File]::WriteAllText("$steam\steamapps\libraryfolders.vdf", '"libraryfolders" { "0" { "path" "Q:\\gone" } "1" { "path" "' + $steam.Replace('\', '\\') + '" } }')
	[IO.File]::WriteAllText("$steam\steamapps\appmanifest_570.acf", '"AppState" { "appid" "570" "name" "Wobbly Game" "StateFlags" "4" "installdir" "Wobbly" }')
	[IO.File]::WriteAllText("$steam\steamapps\appmanifest_228980.acf", '"AppState" { "appid" "228980" "name" "Wobbly Redist" "StateFlags" "4" }')
	$b = New-Object Drawing.Bitmap 32, 32; [Drawing.Graphics]::FromImage($b).Clear([Drawing.Color]::Green); $b.Save("$steam\appcache\librarycache\570\0bbb630d63262dd66d2fdd0f7d37e8661a410075.jpg", [Drawing.Imaging.ImageFormat]::Jpeg)
	"[InternetShortcut]`r`nURL=steam://rungameid/570`r`n" | Set-Content "$menu\Wobbly Game.url"
	[IO.File]::WriteAllText("$docs\qqfolder\qqnote.txt", 'x'); if (-not (Test-Path "$docs\qqhidden.txt")) { [IO.File]::WriteAllText("$docs\qqhidden.txt", 'x') }; attrib +h "$docs\qqhidden.txt"
	if (-not (Test-Path "$docs\qqlink")) { cmd /c mklink /J "$docs\qqlink" C:\Windows\Media | Out-Null }
	if (-not (Test-Path "$many\d49")) {
		Add-Type -TypeDefinition 'public static class M { public static void Make(string at) { System.Threading.Tasks.Parallel.For(0, 50, d => { var f = at + "\\d" + d; System.IO.Directory.CreateDirectory(f); for (int i = 0; i < 1000; i++) System.IO.File.Create(f + "\\holiday picture " + d + " " + i + ".jpg").Dispose(); }); } }'
		[M]::Make($many)
	}
	Open-Panel; Start-Sleep 3; Close-Panel
}
function With-Folder($folder, [scriptblock]$body) {
	$text = Get-Content $config -Raw; [IO.File]::WriteAllText($config, ($text -replace '(?m)^(\s*)history on', "`$1history on`n`$1folder `"$($folder.Replace('\', '\\'))`"")); Truly 'not changed' ((Get-Content $config -Raw) -ne $text)
	try { Start-Sleep 1; & $body } finally { Close-Panel; [IO.File]::WriteAllText($config, $text); Start-Sleep 1 }
}
Check 'files steam game once' { Finds 'wobb' 'Wobbly Game'; Start-Sleep 1; Truly "finds $(Items)" (((Items) -join ',') -eq 'Wobbly Game'); Close-Panel }
Check 'files starts it through steam' { Finds 'wobb' 'Wobbly Game'; [U]::Press($Enter); Has-Window 'steam://rungameid/570'; Open-Panel; Truly "first: $(Items)" (@(Items)[0] -eq 'Wobbly Game'); Close-Panel }
Check 'files finds and opens a file' {
	Open-Panel; Enter-Text 'qq'; Until "finds $(Items)" { @(Items).Count -ge 2 }; Start-Sleep 1; Truly "finds $(Items)" (((Items) -join ',') -eq 'qqfolder,qqnote.txt'); Truly "detail $(Detail 'qqnote.txt')" ((Detail 'qqnote.txt') -eq 'qqfolder')
	Close-Panel; Finds 'qqn' 'qqnote.txt'; [U]::Press($Enter); Until "in front: $([U]::Title())" { [U]::Title() -like 'qqnote*' } 80; Stop-Process -Name notepad -Force; Start-Sleep 1
	Open-Panel; Truly "first: $(Items)" (@(Items)[0] -eq 'qqnote.txt' -and (Detail 'qqnote.txt') -eq 'Last opened'); Close-Panel
}
Check 'files apps come first' { Finds 'no' 'Notepad'; Close-Panel }
Check 'files 50000 are quick' {
	With-Folder $many {
		Open-Panel; [U]::Press((Letter H)); [U]::Press((Letter O)); $t = [Diagnostics.Stopwatch]::StartNew(); Until 'nothing' { @(Items) -like 'holiday*' } 100; "  ms: first results $($t.ElapsedMilliseconds)"
		Enter-Text 'liday 49 99'; $t.Restart(); Until "finds $(Items)" { @(Items)[0] -like 'holiday picture 49 99*' } 100; "  ms: after typing more $($t.ElapsedMilliseconds)"
		Truly "help: $(Help)" ((Help) -like 'Searching the first 50 000 files'); $p = Get-Process memphis-launcher; "  MiB open: $([math]::Round($p.PrivateMemorySize64 / 1MB, 1))"; Close-Panel; Start-Sleep 1; $p.Refresh(); "  MiB closed: $([math]::Round($p.PrivateMemorySize64 / 1MB, 1))"
	}
}
# Nothing has this address, so Windows waits 21 s for it.
Check 'files missing share is no problem' {
	With-Folder '\\10.0.2.77\share' { foreach ($i in 1..3) { Finds 'qqn' 'qqnote.txt'; Close-Panel }; Open-Panel; Enter-Text 'qqzz'; Start-Sleep 1; Truly "help: $(Help)" ((Help) -eq 'Searching'); $n = (Get-Process memphis-launcher).Threads.Count; Truly "$n threads" ($n -lt 25) }
}
Check 'files are there after opening twice quickly' {
	With-Folder $many { foreach ($i in 1..5) { [U]::PostMessage((Window), $toggleMessage, [U]::MonitorFromWindow([IntPtr]::Zero, 1), [IntPtr]::Zero) | Out-Null }; Panel-Is $true; Enter-Text 'holiday 49 99'; Until "finds $(Items)" { @(Items)[0] -like 'holiday picture 49 99*' } }

}
Check 'files runs commands' {
	Remove-Item "$env:TEMP\ran" -EA 0; Open-Panel; Enter-Text '>cmd /c mkdir %temp%\ran'; Until "finds $(Items)" { @(Items).Count -eq 2 }; Truly "finds $(Items), $(Detail 'cmd')" ((Items)[0] -eq 'cmd' -and (Detail 'cmd') -eq 'Windows Command Processor'); [U]::Press($Enter); Until 'did not run' { Test-Path "$env:TEMP\ran" }; Remove-Item "$env:TEMP\ran"
	Open-Panel; Enter-Text '>%temp%\testwin.exe typed normal 600'; Truly "finds $(Items)" (@(Items).Count -eq 1); [U]::Press($Enter); Has-Window typed
	Open-Panel; Enter-Text '>qqnothing'; [U]::Press($Enter); Focused memphis; $said = [U]::Message(); [U]::Press($Esc); Truly "says $said" ($said -like "Couldn't start qqnothing.*")
	Truly 'commands are in the history' (-not (Select-String -Quiet -SimpleMatch 'mkdir' $history))
}
if ('files' -like $Only.Split(' ')[0]) { Get-Process testwin -EA 0 | Stop-Process; Remove-Item "$menu\Wobbly Game.url" }

Check 'keys back to the desktop' { Open-Panel; Enter-Text ':back'; [U]::Press($Enter); Truly 'memphis still runs' ($wmp.WaitForExit(4000)); Until 'launcher still runs' { -not (Get-Process memphis-launcher -EA 0) }; Start-Wm; Until 'no window' { (Window) -ne [IntPtr]::Zero } }
End-Checks
