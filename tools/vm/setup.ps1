# Checks setup. Takes memphis-setup.exe from tools/package.sh. Removes memphis
# from this account, so only run it where that is fine. Restore points need a
# person for the permission prompt, so they are switched off here.
param([string]$Setup, [string]$Only = '*')
. "$PSScriptRoot\common.ps1"
Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes
# Windows PowerShell doesn't read this file as UTF-8.
$q = [char]0x2019
$A = [Windows.Automation.AutomationElement]
$home0 = "$env:LOCALAPPDATA\memphis"; $settings = "$env:APPDATA\memphis"
$apps = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\memphis'
$run = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Run'
$logon = 'HKCU:\Software\Microsoft\Windows NT\CurrentVersion\Winlogon'
$link = "$([Environment]::GetFolderPath('Programs'))\memphis.lnk"

function Until($what, [scriptblock]$test, $tries = 150) { for ($i = 0; $i -lt $tries; $i++) { if (& $test) { return }; Start-Sleep -Milliseconds 100 }; throw $what }
function Window { foreach ($t in 'memphis setup', 'Uninstall memphis') { $w = [U]::FindWindow('memphis-setup', $t); if ($w -ne [IntPtr]::Zero) { return $w } }; [IntPtr]::Zero }
function Parts { $w = Window; if ($w -ne [IntPtr]::Zero) { @($A::FromHandle($w).FindAll('Children', [Windows.Automation.Condition]::TrueCondition)) } }
function Names { @(Parts | % { $_.Current.Name }) }
function Page($title) { Until "not on '$title' but on '$((Names) -join ' | ')'" { (Names) -contains $title } }
function Part($id) { $p = Parts | ? { $_.Current.AutomationId -eq $id } | select -First 1; if (-not $p) { throw "no $id" }; $p }
function Push($id) { (Part $id).GetCurrentPattern([Windows.Automation.InvokePattern]::Pattern).Invoke(); Start-Sleep -Milliseconds 150 }
function Ticked($id) { "$((Part $id).GetCurrentPattern([Windows.Automation.TogglePattern]::Pattern).Current.ToggleState)" -eq 'On' }
function Tick($id, $on) { if ((Ticked $id) -ne $on) { (Part $id).GetCurrentPattern([Windows.Automation.TogglePattern]::Pattern).Toggle(); Start-Sleep -Milliseconds 150 }; if ((Ticked $id) -ne $on) { throw "$id is not $on" } }
function Value($key, $name) { (Get-ItemProperty $key -EA 0).$name }
function Setup-Open { Start-Process $Setup; Page "Let$($q)s set up memphis" }
function To-Options { Setup-Open; Push Main; Page "It$($q)s free software"; Push Main; Page 'Make yourself at home'; Tick RestorePoint $false }
function Setup-Closed {
	Until 'setup is still open' { -not (Get-Process memphis-setup, 'memphis-uninstall-*' -EA 0) }
	# Windows writes it down a moment later.
	Start-Sleep -Milliseconds 700
	$crash = @(Crashes | ? { $_.RecordId -gt $lastCrash })
	if ($crash) {
		$script:lastCrash = $crash[0].RecordId
		throw "crashed: $(($crash[0].Message -split '\n')[0])"
	}
}
# Newest first. By number, because the clock of a VM can jump.
function Crashes { Get-WinEvent -FilterHashtable @{ LogName = 'Application'; ProviderName = 'Application Error' } -MaxEvents 50 -EA 0 | ? { $_.Message -match 'memphis' } }
$lastCrash = [long](Crashes | select -First 1).RecordId
function Install([switch]$Shell, [switch]$Now) {
	To-Options; if ($Shell) { Tick AsShell $true }; Push Main; Page 'memphis is in'; Tick Now ([bool]$Now); Push Main; Setup-Closed
}
function Uninstall($keep = $true) {
	Start-Process "$home0\uninstall.exe"; Page 'Remove memphis?'; Tick KeepSettings $keep; Push Main
	Until "not gone but on '$((Names) -join ' | ')'" { (Names) -contains 'memphis is gone' } 600; Push Main; Setup-Closed
}
function Nothing-Left {
	Truly "left: $((Get-ChildItem $home0 -Recurse -EA 0).Name)" (-not (Test-Path $home0)); Truly 'still an app' (-not (Test-Path $apps))
	Truly 'still starts' (-not (Value $run memphis)); Truly 'still in the start menu' (-not (Test-Path $link)); Truly 'still the shell' (-not (Value $logon Shell))
}
function Clean {
	Get-Process memphis-setup, 'memphis-uninstall-*' -EA 0 | Stop-Process -Force
	$w = [U]::FindWindow('memphis', 'memphis'); if ($w -ne [IntPtr]::Zero) { [U]::PostMessage($w, 0x10, [IntPtr]::Zero, [IntPtr]::Zero) | Out-Null }
	Until 'memphis is still open' { -not (Get-Process memphis, memphis-wm, memphis-bar, memphis-launcher, memphis-update -EA 0) }
	Remove-ItemProperty $logon Shell -EA 0; Remove-ItemProperty $run memphis -EA 0; Remove-Item $apps, $link, $home0 -Recurse -Force -EA 0
}

Check 'nothing changes before install' { Clean; To-Options; Push Cancel; Setup-Closed; Nothing-Left }
Check 'installs next to windows' {
	Clean
	Install
	Truly 'no files' ((Test-Path "$home0\memphis.exe") -and (Get-ChildItem "$home0\versions\*\memphis-*.exe").Count -eq 6)
	Truly 'other files' (@(Get-ChildItem $home0 | % Name) -join ' ' -eq 'versions current memphis.exe uninstall.exe')
	Truly "runs $(Value $run memphis)" ((Value $run memphis) -eq "`"$home0\memphis.exe`"")
	Truly 'it is the shell' (-not (Value $logon Shell)); Truly 'no shortcut' (Test-Path $link)
	Truly 'wrong shortcut' ((New-Object -ComObject WScript.Shell).CreateShortcut($link).TargetPath -eq "$home0\memphis.exe")
	Truly 'not an app' ((Value $apps UninstallString) -eq "`"$home0\uninstall.exe`"")
}
Check 'uninstalls everything' { Clean; Install; Uninstall; Nothing-Left }
Check 'opens memphis when done' { Clean; Install -Now; Until 'not open' { Get-Process memphis-wm -EA 0 } }
Check 'closes memphis before installing again' {
	Clean
	Install -Now; Until 'not open' { Get-Process memphis-wm -EA 0 }; Start-Sleep 1; To-Options; Push Main; Page 'memphis is still open'; Push Other; Page 'memphis is still open'
	Push Main; Page 'memphis is in'; Tick Now $true; Push Main; Setup-Closed; Until 'not open' { Get-Process memphis-wm -EA 0 }; Start-Sleep 1
}
Check 'uninstalls while it is open, with the settings' {
	Clean
	Install -Now; Until 'not open' { Get-Process memphis-wm -EA 0 }
	Until 'no config' { Test-Path "$settings\config.kdl" }; Set-Content "$settings\tray" 'app.exe'; Uninstall $false; Nothing-Left
	Truly 'settings are still there' (-not (Get-ChildItem $settings -EA 0 | ? Name -in 'config.kdl', 'tray')); Truly 'no desktop' (Get-Process explorer -EA 0)
}
Check 'as the shell, and back' {
	Clean
	Install -Shell; Truly "shell is $(Value $logon Shell)" ((Value $logon Shell) -like "*$home0\memphis.exe*--shell*")
	Truly 'also starts at sign-in' (-not (Value $run memphis))
	To-Options; Truly 'forgot that it is the shell' (Ticked AsShell); Tick NextToWindows $true; Push Main; Page 'memphis is in'; Tick Now $false; Push Main; Setup-Closed
	Truly 'still the shell' (-not (Value $logon Shell)); Truly 'does not start' (Value $run memphis)
	Install -Shell; Uninstall; Nothing-Left
}
Check 'leaves other shells alone' {
	Clean
	Set-ItemProperty $logon Shell 'C:\other\shell.exe'
	try {
		To-Options; Tick AsShell $true; Push Main; Truly 'no warning' ((Names) -contains 'Another program is your shell already.')
		Tick NextToWindows $true; Push Main; Page 'memphis is in'; Tick Now $false; Push Main; Setup-Closed; Uninstall
		Truly 'the other shell is gone' ((Value $logon Shell) -eq 'C:\other\shell.exe')
	} finally { Remove-ItemProperty $logon Shell -EA 0 }
	Nothing-Left
}
Check 'keeps files of others' {
	Clean
	Install; Set-Content "$home0\diary.txt" mine; Uninstall
	Truly 'the diary is gone' ((Get-Content "$home0\diary.txt") -eq 'mine'); Truly 'more is left' (@(Get-ChildItem $home0 -Recurse).Count -eq 1)
	To-Options; Push Main; Truly 'no warning' ((Names) -contains 'There is something else in that folder. Choose an empty one.'); Push Cancel; Setup-Closed
	Remove-Item $home0 -Recurse
}
Check 'installs again after going back to a restore point' {
	Clean
	# That only takes the programs away.
	New-Item -ItemType Directory $home0 | Out-Null; 'current', 'stub', 'update.log' | % { Set-Content "$home0\$_" 1 }
	Install; Uninstall; Nothing-Left
}
Check 'puts everything back when it fails' {
	Clean
	Install; $before = Get-ChildItem $home0 -Recurse | % { "$($_.FullName) $($_.LastWriteTimeUtc.Ticks)" }
	# A file that is held open can't be replaced.
	$file = [IO.File]::Open("$home0\uninstall.exe", 'Open', 'Read', 'Read')
	try { To-Options; Push Main; Page "That didn$($q)t work" } finally { $file.Close() }
	Push Other; Setup-Closed
	$after = Get-ChildItem $home0 -Recurse | ? { -not $_.PSIsContainer } | % { "$($_.FullName) $($_.LastWriteTimeUtc.Ticks)" }
	Truly "changed: $(Compare-Object ($before | ? { $_ -match '\.' }) $after | Out-String)" (-not ($after | ? { $before -notcontains $_ -and $_ -notmatch 'current' }))
	Uninstall; Nothing-Left
}
Check 'works with the keyboard' {
	Clean
	Setup-Open
	# Windows leaves programs behind that a script starts, until alt was pressed.
	[U]::Press(18); [void](New-Object -ComObject WScript.Shell).AppActivate('memphis setup'); Until 'setup is not in front' { [U]::GetForegroundWindow() -eq (Window) } 20
	[U]::Press(13); Page "It$($q)s free software"; [U]::Press(13); Page 'Make yourself at home'
	$seen = @(); for ($i = 0; $i -lt 14; $i++) { [U]::Press(9); $now = Parts | ? { $_.Current.HasKeyboardFocus } | % { $_.Current.AutomationId }; if ($seen -contains $now) { break }; $seen += $now }
	Truly "only $($seen -join ', ')" ($seen.Count -eq 11); [U]::Press(27); Setup-Closed; Nothing-Left
}
Clean
