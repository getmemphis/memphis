# Checks memphis as the shell on real Windows. Every phase but "clean" expects
# a fresh sign-in, so restart in between, in this order:
#   install, on, crash, unsaved, alone, again, quit, again, off, plain, clean
#   install, broken, rolled-back, stuck, recovered, refuse, clean
# -Good and -Bad are extracted packages, the bad one has to crash on start.
param([string]$Phase, [string]$Good = "$env:TEMP\mc-good", [string]$Bad = "$env:TEMP\mc-bad", [string]$Only = '*')
. "$PSScriptRoot\common.ps1"

$root = "$env:LOCALAPPDATA\memphis check"
# One file each, they start at the same time.
$ran = "$env:TEMP\mc-ran"
$tools = "$env:TEMP\mc dir"
$winlogon = 'HKCU:\Software\Microsoft\Windows NT\CurrentVersion\Winlogon'
$run = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Run'
$approved = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved'
$startup = [Environment]::GetFolderPath('Startup')
$ours = "`"$root\memphis.exe`" --shell"

function Shell { (Get-ItemProperty $winlogon).Shell }
function Shell-Is($want) { Truly "Shell is [$(Shell)]" ((Shell) -eq $want) }
function Taskbar { [U]::GetShellWindow() -ne [IntPtr]::Zero }
# A window like the one the bar gets tray icons with. It is no reason to
# believe that explorer runs.
function Open-Tray-Window {
	Set-Content "$env:TEMP\mc-tray.ps1" @'
Add-Type -AssemblyName System.Windows.Forms
Add-Type -TypeDefinition 'using System; using System.Runtime.InteropServices; public static class W { [StructLayout(LayoutKind.Sequential, CharSet = CharSet.Unicode)] struct C { public int s; public IntPtr p; public int a, b; public IntPtr i, n, c, r; public string m, k; } [DllImport("user32", CharSet = CharSet.Unicode)] static extern ushort RegisterClassW(ref C c); [DllImport("kernel32", CharSet = CharSet.Unicode)] static extern IntPtr GetModuleHandleW(string n); [DllImport("kernel32")] static extern IntPtr GetProcAddress(IntPtr m, string n); [DllImport("user32", CharSet = CharSet.Unicode)] static extern IntPtr CreateWindowExW(int e, string c, string t, uint s, int x, int y, int w, int h, IntPtr p, IntPtr m, IntPtr i, IntPtr l); public static IntPtr Make() { var c = new C { p = GetProcAddress(GetModuleHandleW("user32.dll"), "DefWindowProcW"), k = "Shell_TrayWnd" }; RegisterClassW(ref c); return CreateWindowExW(0x88, c.k, null, 0x80000000, 0, 0, 0, 0, IntPtr.Zero, IntPtr.Zero, IntPtr.Zero, IntPtr.Zero); } }'
[W]::Make(); [Windows.Forms.Application]::Run()
'@
	$script:tray = Start-Process powershell -WindowStyle Hidden -PassThru -ArgumentList '-STA', '-ExecutionPolicy', 'Bypass', '-File', "$env:TEMP\mc-tray.ps1"
	Until 'the tray window is there' 15 { [U]::FindWindow('Shell_TrayWnd', [NullString]::Value) -ne [IntPtr]::Zero }
}
function Until($what, $seconds, [scriptblock]$test) {
	$t = [Diagnostics.Stopwatch]::StartNew()
	while ($t.Elapsed.TotalSeconds -lt $seconds) { if (& $test) { return }; Start-Sleep -Milliseconds 100 }
	throw "still not: $what"
}
function Pid-Of($name) { (Get-Process $name -EA 0 | select -First 1).Id }
function All-Run { (Pid-Of memphis) -and (Pid-Of memphis-wm) -and (Pid-Of memphis-launcher) }
function Ran { (Get-ChildItem $ran -EA 0 | sort Name | Get-Content | % Trim) -join ' ' }
function Dismiss { [U]::PostMessage([U]::FindWindow('#32770', 'memphis'), 0x10, [IntPtr]::Zero, [IntPtr]::Zero) | Out-Null; Start-Sleep -Milliseconds 300 }
function Panel { [U]::IsWindowVisible([U]::FindWindow('memphis-launcher', 'Launcher')) }

# Runs a power entry of the launcher, found by its first letters.
function Power($mod, $letters) {
	Until 'launcher waits' 10 { [U]::FindWindow('memphis-launcher', 'Launcher') -ne [IntPtr]::Zero }
	Start-Sleep -Milliseconds 500
	[U]::Press($mod, 0x44); Until 'launcher opens' 5 { Panel }
	[U]::Press(0x10, 0xBA); foreach ($c in $letters.ToUpper().ToCharArray()) { [U]::Press([int]$c) }
	Start-Sleep -Milliseconds 400; [U]::Press(0x0D)
}
function Message-Says($text) { Until "message says $text, but [$([U]::Message())]" 40 { [U]::Message() -like "*$text*" }; Dismiss }
function Use($version, $from, $previous) {
	New-Item -ItemType Directory -Force "$root\versions" | Out-Null
	Copy-Item "$from\versions\$version" "$root\versions\" -Recurse -Force
	Set-Content "$root\current" $version -NoNewline
	if ($previous) { Set-Content "$root\previous" $previous -NoNewline } else { Remove-Item "$root\previous" -EA 0 }
	Remove-Item "$root\bad", "$root\next" -EA 0
}
$goodVersion = (Get-Content "$Good\current" -EA 0); $badVersion = (Get-Content "$Bad\current" -EA 0)

switch ($Phase) {
	install {
		Check 'install: turns on in the launcher' {
			Copy-Item "$Good\memphis.exe" (New-Item -ItemType Directory -Force $root); Use $goodVersion $Good
			Remove-Item $ran, "$root\autostart.log" -Recurse -EA 0; New-Item -ItemType Directory $ran | Out-Null
			Copy-Item "$env:WINDIR\System32\cmd.exe" "$(New-Item -ItemType Directory -Force $tools)\run it.exe"
			New-Item -Force "$approved\Run", "$approved\StartupFolder" -EA 0 | Out-Null
			Set-ItemProperty $run mc-on "cmd /c echo plain>>$ran\plain"
			New-ItemProperty $run mc-variable -PropertyType ExpandString -Value 'cmd /c echo variable>>%TEMP%\mc-ran\variable' -Force | Out-Null
			Set-ItemProperty $run mc-spaces "$tools\run it.exe /c echo spaces>>$ran\spaces"
			Set-ItemProperty $run mc-missing 'C:\nope\nope.exe -x'
			Set-ItemProperty $run mc-off "cmd /c echo off>>$ran\off"
			Set-ItemProperty "$approved\Run" mc-off ([byte[]](3, 0, 0, 0, 1, 2, 3, 4, 5, 6, 7, 8))
			Set-Content "$startup\mc.cmd" "@echo startup>>$ran\startup"
			Set-Content "$startup\mc-off.cmd" "@echo off2>>$ran\off2"
			Set-ItemProperty "$approved\StartupFolder" mc-off.cmd ([byte[]](3, 0, 0, 0, 1, 2, 3, 4, 5, 6, 7, 8))
			Start-Process "$root\memphis.exe"
			Power 0x12 use; Message-Says 'from the next sign-in on'; Shell-Is $ours
		}
	}
	on {
		Check 'on: memphis runs without explorer' { Until 'everything runs' 15 { All-Run }; Truly 'taskbar is open' (-not (Taskbar)) }
		Check 'on: autostart' {
			Until "all ran, only [$(Ran)]" 15 { (Ran) -eq 'plain spaces startup variable' }; Start-Sleep 2
			Truly "ran: $(Ran)" ((Ran) -eq 'plain spaces startup variable')
			$log = @(Get-Content "$root\autostart.log"); Truly "log: $log" ($log.Count -eq 1 -and $log[0] -like 'mc-missing:*')
		}
		Check 'on: tiles, and shortcuts work' {
			Open a | Out-Null; Open b | Out-Null; Is a $left; Is b $right
			[U]::Press(0x12, 0x44); Until 'launcher opens' 5 { Panel }; [U]::Press(0x1B); Until 'launcher closes' 5 { -not (Panel) }
		}
		Get-Process memphis* | % { "memory: $($_.Name) $([math]::Round($_.PrivateMemorySize64 / 1MB, 2)) MiB" }
	}
	crash {
		Check 'crash: the window manager comes back' {
			Until 'everything runs' 15 { All-Run }; Open a | Out-Null; Open b | Out-Null; Open c | Out-Null
			$old = Pid-Of memphis-wm; Stop-Process -Id $old -Force
			Until 'new window manager' 10 { (Pid-Of memphis-wm) -and (Pid-Of memphis-wm) -ne $old }; Is c $last; Is b $beforeLast
		}
		Check 'crash: memphis.exe comes back' {
			Open a | Out-Null; Open b | Out-Null; Start-Sleep 21
			$old = Pid-Of memphis; $wm = Pid-Of memphis-wm; $ranBefore = Ran; Stop-Process -Id $old -Force
			Until 'both are new' 15 { (All-Run) -and (Pid-Of memphis) -ne $old -and (Pid-Of memphis-wm) -ne $wm }
			Is a $left; Is b $right; Start-Sleep 2
			Truly 'taskbar opened' (-not (Taskbar)); Truly "ran $ranBefore, then $(Ran)" ($ranBefore -and (Ran) -eq $ranBefore)
		}
	}
	alone {
		$early = {
			Until 'everything runs' 30 { All-Run }; $wm = Pid-Of memphis-wm; Stop-Process -Id $wm -Force
			Until 'new window manager' 10 { (Pid-Of memphis-wm) -and (Pid-Of memphis-wm) -ne $wm }; Start-Sleep 1
			$script:old = Pid-Of memphis; Stop-Process -Id $old -Force; Start-Sleep 1
		}
		Check 'alone: a young window manager gets memphis.exe back later' { & $early; Until 'memphis.exe is back' 30 { (All-Run) -and (Pid-Of memphis) -ne $old }; Truly 'taskbar opened' (-not (Taskbar)) }
		Check 'alone: quitting without memphis.exe opens explorer' { & $early; [U]::Press(0x12, 0x10, 0x45); Until 'taskbar opens' 30 { Taskbar }; Shell-Is $ours }
	}
	unsaved {
		Check 'unsaved: asks before signing out, and no means no' {
			Until 'everything runs' 15 { All-Run }; Open fine | Out-Null; Open unsaved block | Out-Null
			Power 0x12 'sign'; Until "asks, but [$([U]::Message())]" 10 { [U]::Message() -like '*unsaved*anyway*' }
			Truly "asks about [$([U]::Message())]" ([U]::Message() -notlike '*fine*')
			[U]::Press(0x0D); Until 'question closes' 5 { -not [U]::Message() }; Start-Sleep 5
			Truly 'windows are gone' ([U]::Find('unsaved') -ne [IntPtr]::Zero -and [U]::Find('fine') -ne [IntPtr]::Zero); Truly 'memphis ended' (All-Run)
		}
	}
	quit {
		Check 'quit: opens explorer and keeps the setting' {
			Until 'everything runs' 15 { All-Run }; Open-Tray-Window; Start-Process C:\Users
			Until 'folder opens' 10 { [U]::FindWindow('CabinetWClass', [NullString]::Value) -ne [IntPtr]::Zero }; Start-Sleep 1
			[U]::Press(0x12, 0x10, 0x45); Until 'taskbar opens' 30 { Taskbar }; Until 'memphis ends' 5 { -not (Pid-Of memphis) }
			Shell-Is $ours
		}
		$tray.Kill()
	}
	again { Check 'again: the next sign-in is memphis' { Until 'everything runs' 15 { All-Run }; Truly 'taskbar is open' (-not (Taskbar)) } }
	off { Check 'off: turns off in the launcher' { Power 0x12 stop; Message-Says 'is back from the next sign-in on'; Shell-Is $null; Truly 'memphis ended' (All-Run) } }
	plain { Check 'plain: the next sign-in is explorer' { Until 'taskbar opens' 20 { Taskbar }; Truly 'memphis runs' (-not (Pid-Of memphis)) } }
	broken { Check 'broken: prepares a crashing version' { Get-Process memphis* | Stop-Process -Force; Start-Sleep 1; Remove-Item "$ran\*"; Use $goodVersion $Good; Use $badVersion $Bad $goodVersion; Set-ItemProperty $winlogon Shell $ours } }
	rolled-back {
		Check 'rolled-back: runs the previous version' {
			Until 'everything runs' 30 { All-Run }; Truly "current is $(Get-Content "$root\current")" ((Get-Content "$root\current") -eq $goodVersion)
			Truly 'taskbar is open' (-not (Taskbar)); Shell-Is $ours
			Until "all ran, only [$(Ran)]" 15 { (Ran) -eq 'plain spaces startup variable' }
		}
	}
	stuck { Check 'stuck: prepares a crashing version alone' { Use $badVersion $Bad } }
	recovered {
		Check 'recovered: explorer opens and says why' { Until 'taskbar opens' 40 { Taskbar }; Shell-Is $null; Message-Says 'keeps crashing' }
	}
	refuse {
		foreach ($case in @(@{ name = 'comma'; folder = "$env:LOCALAPPDATA\memphis, check"; before = $null; says = 'comma' }, @{ name = 'another shell'; folder = $root; before = 'other.exe'; says = 'other.exe'; after = 'other.exe' }, @{ name = 'its old folder is fine'; folder = $root; before = '"C:\nope\memphis.exe" --shell'; says = 'from the next sign-in on'; after = $ours }, @{ name = 'explorer is fine'; folder = $root; before = 'explorer.exe'; says = 'from the next sign-in on'; after = $ours })) {
			Check "refuse: $($case.name)" {
				$old = $root; $script:root = $case.folder
				try {
					Copy-Item "$Good\memphis.exe" (New-Item -ItemType Directory -Force $root); Use $goodVersion $Good
					if ($case.before) { Set-ItemProperty $winlogon Shell $case.before }
					Start-Process "$root\memphis.exe"; Power 0x12 use; Message-Says $case.says; Shell-Is $case.after
				} finally {
					Remove-ItemProperty $winlogon Shell -EA 0
					[U]::Press(0x12, 0x10, 0x45); Start-Sleep 2; Get-Process memphis* | Stop-Process -Force
					if ($root -ne $old) { Start-Sleep 1; Remove-Item $root -Recurse -Force }; $script:root = $old
				}
			}
		}
	}
	clean {
		Remove-ItemProperty $winlogon Shell -EA 0
		'mc-on', 'mc-variable', 'mc-spaces', 'mc-missing', 'mc-off' | % { Remove-ItemProperty $run $_ -EA 0 }
		Remove-ItemProperty "$approved\Run" mc-off -EA 0; Remove-ItemProperty "$approved\StartupFolder" mc-off.cmd -EA 0
		Get-Process memphis* | Stop-Process -Force -EA 0; Start-Sleep 1
		Remove-Item "$startup\mc.cmd", "$startup\mc-off.cmd" -EA 0; Remove-Item $root, $tools, $ran -Recurse -Force -EA 0
		"clean: Shell is [$(Shell)]"
	}
	default { throw "no phase called $Phase" }
}
