# Checks the bar. Run like tiling.ps1, with memphis-bar.exe and
# memphis-launcher.exe next to memphis-wm.exe. Closes explorer, which comes
# back at the end.
param([string]$Wm, [string]$Only = '*')
. "$PSScriptRoot\common.ps1"

Add-Type -TypeDefinition @'
using System; using System.Runtime.InteropServices; using System.Threading;
[ComImport, Guid("BCDE0395-E52F-467C-8E3D-C4579291692E")] class Devices {}
[Guid("A95664D2-9614-4F35-A746-DE8DB63617E6"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)] interface IDevices { int a(); int Default(int flow, int role, out IDevice d); }
[Guid("D666063F-1587-4E43-81F1-B948E807363F"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)] interface IDevice { int Activate(ref Guid i, int c, IntPtr p, [MarshalAs(UnmanagedType.IUnknown)] out object o); }
[Guid("5CDF2C82-841E-4546-9722-0CF74078229A"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)] interface IVolume { int a(); int b(); int c(); int d(); int e(); int f(); int Get(out float v); int g(); int h(); int i(); int j(); int k(); int GetMute(out bool m); }
public static class M {
	[DllImport("user32")] static extern bool SystemParametersInfo(int a, int b, int[] r, int f);
	[DllImport("user32")] static extern bool SetCursorPos(int x, int y);
	[DllImport("user32")] static extern void mouse_event(int f, int x, int y, int d, IntPtr e);
	[DllImport("user32")] static extern IntPtr SendMessage(IntPtr w, int m, IntPtr a, IntPtr l);
	public static void SettingsChanged(IntPtr w) { SendMessage(w, 0x1a, IntPtr.Zero, IntPtr.Zero); }
	public static string Work() { var r = new int[4]; SystemParametersInfo(0x30, 0, r, 0); return string.Join(" ", r); }
	public static void Move(int x, int y) { SetCursorPos(x, y); mouse_event(1, 0, 0, 0, IntPtr.Zero); Thread.Sleep(150); }
	public static void Click(int x, int y) { Move(x, y); mouse_event(2, 0, 0, 0, IntPtr.Zero); mouse_event(4, 0, 0, 0, IntPtr.Zero); Thread.Sleep(500); }
	public static void Middle(int x, int y) { Move(x, y); mouse_event(0x20, 0, 0, 0, IntPtr.Zero); mouse_event(0x40, 0, 0, 0, IntPtr.Zero); Thread.Sleep(500); }
	public static void Wheel(int steps) { mouse_event(0x800, 0, 0, steps * 120, IntPtr.Zero); Thread.Sleep(400); }
	static IVolume Out() { IDevice d; ((IDevices)new Devices()).Default(0, 1, out d); var g = typeof(IVolume).GUID; object o; d.Activate(ref g, 23, IntPtr.Zero, out o); return (IVolume)o; }
	public static int Volume() { float v; Out().Get(out v); return (int)Math.Round(v * 100); }
	public static bool Muted() { bool m; Out().GetMute(out m); return m; }
}
'@

$scale = $dpi / 96
$SW = $screen.Bounds.Width
$middle = [int]($SW / 2); $row = [int]($SH - 40 * $scale)
$full = "0 0 $SW $SH"; $reserved = "0 0 $SW $($SH - [math]::Truncate(68 * $scale))"
function Tab-At($n) { [int]((12 + 70 + 36 * ($n - 1) + 16) * $scale) }
function Bar { [U]::FindWindow('memphis-bar', 'Bar') }
Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes
$A = [Windows.Automation.AutomationElement]
$Alt = 0x12
function Controls { @($A::FromHandle((Bar)).FindAll('Children', [Windows.Automation.Condition]::TrueCondition)) }
function Focused { Controls | ? { $_.Current.HasKeyboardFocus } | % { $_.Current.AutomationId } }
function Focus-Is($want) { Until "focus is on '$(Focused)', not '$want'" { (Focused) -like $want } 20 }
function Bar-Is($shown) { Until "bar is not $(if ($shown) { 'shown' } else { 'hidden' })" { [U]::IsWindowVisible((Bar)) -eq $shown } }
function Until($what, [scriptblock]$test, $tries = 50) { for ($i = 0; $i -lt $tries; $i++) { if (& $test) { return }; Start-Sleep -Milliseconds 100 }; throw $what }
function Work-Is($want) { Until "work area is $([M]::Work()), not $want" { [M]::Work() -eq $want } }
function Title-Is($want) { Until "$([U]::Title()) is in front, not $want" { [U]::Title() -eq $want } 20 }

Remove-Item $config -EA 0
Stop-Process -Name memphis-wm, memphis-bar, memphis-launcher, testwin -Force -EA 0
taskkill /f /im explorer.exe 2>&1 | Out-Null; Start-Sleep 1
$wmp = Start-Process $Wm '--shell' -PassThru; $null = $wmp.Handle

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
function Popup-Is($shown) { Until "popup is not $(if ($shown) { 'shown' } else { 'hidden' })" { [U]::IsWindowVisible([U]::FindWindow('memphis-popup', 'Volume')) -eq $shown } }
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
Stop-Process -Name memphis-wm, memphis-bar, memphis-launcher -Force -EA 0
if (-not (Get-Process explorer -EA 0)) { Start-Process explorer.exe }
