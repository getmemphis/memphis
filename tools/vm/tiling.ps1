# Checks tiling on real Windows. Run in a normal session with memphis-wm.exe
# as the first argument. Prints "ok" or "FAILED" for every check.
param([string]$Wm, [string]$Only = '*')

Add-Type -AssemblyName System.Windows.Forms, System.Drawing
Add-Type -ReferencedAssemblies System.Windows.Forms, System.Drawing -TypeDefinition @'
using System; using System.Text; using System.Runtime.InteropServices;
public static class U {
	public struct R { public int L, T, Ri, B; }
	delegate bool Each(IntPtr w, IntPtr l);
	[DllImport("user32")] static extern bool EnumWindows(Each e, IntPtr l);
	[DllImport("user32", CharSet = CharSet.Unicode)] static extern int GetWindowText(IntPtr w, StringBuilder s, int n);
	[DllImport("user32")] public static extern bool IsWindowVisible(IntPtr w);
	[DllImport("dwmapi")] static extern int DwmGetWindowAttribute(IntPtr w, int a, out R r, int n);
	[DllImport("user32")] public static extern int GetDpiForWindow(IntPtr w);
	[DllImport("user32")] public static extern bool ShowWindowAsync(IntPtr w, int c);
	[DllImport("user32")] public static extern IntPtr GetForegroundWindow();
	[DllImport("user32")] public static extern bool SetProcessDpiAwarenessContext(IntPtr c);
	[DllImport("ntdll")] public static extern int NtSuspendProcess(IntPtr p);
	[DllImport("ntdll")] public static extern int NtResumeProcess(IntPtr p);
	[StructLayout(LayoutKind.Sequential)] struct AB { public int n; public IntPtr w; public int m, e; public R r; public IntPtr l; }
	[DllImport("shell32")] static extern IntPtr SHAppBarMessage(int m, ref AB d);
	public static void AutoHide(bool on) { var d = new AB(); d.n = Marshal.SizeOf(d); d.l = (IntPtr)(on ? 1 : 0); SHAppBarMessage(10, ref d); }
	public static IntPtr Find(string t) { IntPtr f = IntPtr.Zero; EnumWindows((w, l) => { var s = new StringBuilder(200); GetWindowText(w, s, 200); if (s.ToString() == t) { f = w; return false; } return true; }, IntPtr.Zero); return f; }
	public static string Frame(string t) { R r; var w = Find(t); if (w == IntPtr.Zero || DwmGetWindowAttribute(w, 9, out r, 16) != 0) return "none"; return r.L + "," + r.T + " " + (r.Ri - r.L) + "x" + (r.B - r.T); }
}
'@
[U]::SetProcessDpiAwarenessContext([IntPtr]-4) | Out-Null

# One small program that opens whatever window a check needs.
$win = "$env:TEMP\testwin.exe"
if (-not (Test-Path $win)) {
	Add-Type -ReferencedAssemblies System.Windows.Forms, System.Drawing -OutputType WindowsApplication -OutputAssembly $win -TypeDefinition @'
using System; using System.Drawing; using System.Windows.Forms; using System.Runtime.InteropServices;
static class P {
	[DllImport("user32")] static extern bool SetProcessDpiAwarenessContext(IntPtr c);
	[STAThread] static void Main(string[] a) {
		SetProcessDpiAwarenessContext((IntPtr)(-4));
		var f = new Form { Text = a[0], Width = int.Parse(a[2]), Height = 400, StartPosition = FormStartPosition.Manual, Location = new Point(60, 60), AutoScaleMode = AutoScaleMode.None };
		if (a[1] == "fixed") f.FormBorderStyle = FormBorderStyle.FixedSingle;
		if (a[1] == "min") f.MinimumSize = new Size(int.Parse(a[2]), 300);
		if (a[1] == "full") { f.FormBorderStyle = FormBorderStyle.None; f.Bounds = Screen.PrimaryScreen.Bounds; }
		if (a[1] == "dialog") f.Shown += (s, e) => new Form { Text = a[0] + " dialog", Width = 500, Height = 300, AutoScaleMode = AutoScaleMode.None }.Show(f);
		Application.Run(f);
	}
}
'@
}

$opened = @()
function Open($title, $kind = 'normal', $width = 600) {
	$p = Start-Process $win "`"$title`"", $kind, $width -PassThru
	$script:opened += $p
	for ($i = 0; $i -lt 50 -and [U]::Find($title) -eq [IntPtr]::Zero; $i++) { Start-Sleep -Milliseconds 100 }
	Start-Sleep -Milliseconds 600
	$p
}
function Start-Wm { $script:wmp = Start-Process $Wm -PassThru; $null = $wmp.Handle; Start-Sleep -Milliseconds 1200 }
function Close-All {
	$script:opened | ? { -not $_.HasExited } | % { [U]::NtResumeProcess($_.Handle) | Out-Null; $_.Kill() }
	$script:opened = @(); Start-Sleep -Milliseconds 500
}

$screen = [Windows.Forms.Screen]::PrimaryScreen
$dpi = [U]::GetDpiForWindow((Get-Process explorer | ? { $_.MainWindowHandle -ne 0 } | select -First 1).MainWindowHandle)
if (-not $dpi) { $dpi = [Drawing.Graphics]::FromHwnd([IntPtr]::Zero).DpiX }
$g = [math]::Truncate(10 * $dpi / 96)
$W = $screen.WorkingArea.Width; $H = $screen.WorkingArea.Height; $SH = $screen.Bounds.Height
$half = [math]::Truncate(($W - $g) / 2) - $g
$tall = $H - 2 * $g
$left = "$g,$g ${half}x$tall"
$right = "$($g * 2 + $half),$g ${half}x$tall"

# The last column touches the right side, so rounding ends up on the left.
$last = "$($W - $g - $half),$g ${half}x$tall"
$beforeLast = "$($W - 2 * $g - 2 * $half),$g ${half}x$tall"

function Is($title, $want) {
	for ($i = 0; $i -lt 20; $i++) { $got = [U]::Frame($title); if ($got -eq $want) { return }; Start-Sleep -Milliseconds 100 }
	throw "$title is at $got, not $want"
}
function Size($title) { [U]::Frame($title).Split(' ')[1] }
function Offscreen($title) { $f = [U]::Frame($title) -split '[, x]'; if ([int]$f[1] -lt $SH -and [int]$f[0] -lt $screen.Bounds.Width -and [int]$f[0] + [int]$f[2] -gt 0) { throw "$title is on screen: $($f -join ' ')" } }
function Truly($what, $value) { if (-not $value) { throw $what } }
function Check($name, [scriptblock]$body) {
	if ($name -notlike $Only) { return }
	try { & $body; "ok      $name" } catch { "FAILED  $name`: $_" } finally { Close-All }
}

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
Check 'fullscreen window is left alone' {
	Open a | Out-Null; Open game full | Out-Null
	Is game "0,0 $($screen.Bounds.Width)x$SH"; Is a $left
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
	'a', 'b', 'c' | % { $f = [U]::Frame($_) -split '[, x]'; Truly "$_ is at $f" ([int]$f[0] -ge 0 -and [int]$f[1] -ge 0 -and [int]$f[1] -lt $H) }
	Start-Wm
}
$wmp.Refresh(); "memory: $([math]::Round($wmp.PrivateMemorySize64 / 1MB, 2)) MiB"
if (-not $wmp.HasExited) { $wmp.Kill() }
