# Helpers for the checks in this folder.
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
	[DllImport("user32")] public static extern IntPtr GetShellWindow();
	[DllImport("user32")] public static extern bool SetProcessDpiAwarenessContext(IntPtr c);
	[DllImport("ntdll")] public static extern int NtSuspendProcess(IntPtr p);
	[DllImport("ntdll")] public static extern int NtResumeProcess(IntPtr p);
	[StructLayout(LayoutKind.Sequential)] struct AB { public int n; public IntPtr w; public int m, e; public R r; public IntPtr l; }
	[DllImport("shell32")] static extern IntPtr SHAppBarMessage(int m, ref AB d);
	[DllImport("user32")] static extern void keybd_event(byte vk, byte scan, int flags, IntPtr extra);
	[DllImport("user32")] static extern uint MapVirtualKey(uint vk, uint kind);
	static void Key(byte k, bool up) { bool ext = k >= 0x21 && k <= 0x2e || k == 0xa5; keybd_event(k, (byte)MapVirtualKey(k, 0), (ext ? 1 : 0) | (up ? 2 : 0), IntPtr.Zero); }
	public static void Hold(int k) { Key((byte)k, false); }
	public static void Release(int k) { Key((byte)k, true); }
	public static void Press(params int[] keys) { foreach (var k in keys) Key((byte)k, false); System.Threading.Thread.Sleep(30); for (int i = keys.Length - 1; i >= 0; i--) Key((byte)keys[i], true); System.Threading.Thread.Sleep(120); }
	[DllImport("user32")] static extern void mouse_event(int f, int x, int y, int d, IntPtr e);
	public static void Click() { mouse_event(2, 0, 0, 0, IntPtr.Zero); mouse_event(4, 0, 0, 0, IntPtr.Zero); System.Threading.Thread.Sleep(120); }
	[DllImport("user32")] public static extern bool RegisterHotKey(IntPtr w, int id, int m, int k);
	[DllImport("user32")] public static extern bool UnregisterHotKey(IntPtr w, int id);
	[DllImport("user32", CharSet = CharSet.Unicode)] public static extern IntPtr FindWindow(string c, string t);
	[DllImport("user32")] public static extern IntPtr MonitorFromWindow(IntPtr w, int f);
	[DllImport("user32", CharSet = CharSet.Unicode)] static extern IntPtr FindWindowEx(IntPtr p, IntPtr a, string c, string t);
	[DllImport("user32", CharSet = CharSet.Unicode)] static extern IntPtr SendMessage(IntPtr w, int m, IntPtr a, StringBuilder s);
	public static string Message() { var d = FindWindow("#32770", "memphis"); if (d == IntPtr.Zero) return ""; IntPtr c = IntPtr.Zero; var all = ""; while ((c = FindWindowEx(d, c, "Static", null)) != IntPtr.Zero) { var s = new StringBuilder(2000); SendMessage(c, 13, (IntPtr)2000, s); all += s; } return all; }
	public static bool Above(string a, string b) { IntPtr wa = Find(a), wb = Find(b); int i = 0, ia = -1, ib = -1; EnumWindows((w, l) => { if (w == wa) ia = i; if (w == wb) ib = i; i++; return true; }, IntPtr.Zero); return ia < ib; }
	public static string Title() { var s = new StringBuilder(200); GetWindowText(GetForegroundWindow(), s, 200); return s.ToString(); }
	[DllImport("user32", CharSet = CharSet.Unicode)] static extern IntPtr LoadKeyboardLayout(string id, int f);
	[DllImport("user32")] public static extern bool PostMessage(IntPtr w, int m, IntPtr a, IntPtr l);
	public static void Layout(string id) { PostMessage(GetForegroundWindow(), 0x50, IntPtr.Zero, LoadKeyboardLayout(id, 1)); System.Threading.Thread.Sleep(300); }
	public static double Wait(IntPtr w, bool shown, int limit) { var t = System.Diagnostics.Stopwatch.StartNew(); while (IsWindowVisible(w) != shown && t.ElapsedMilliseconds < limit) System.Threading.Thread.Sleep(0); return t.Elapsed.TotalMilliseconds; }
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
	[DllImport("user32", CharSet = CharSet.Unicode)] static extern bool ShutdownBlockReasonCreate(IntPtr w, string s);
	[STAThread] static void Main(string[] a) {
		SetProcessDpiAwarenessContext((IntPtr)(-4));
		var f = new Form { Text = a[0], Width = int.Parse(a[2]), Height = 400, StartPosition = FormStartPosition.Manual, Location = new Point(60, 60), AutoScaleMode = AutoScaleMode.None };
		if (a[1] == "fixed") f.FormBorderStyle = FormBorderStyle.FixedSingle;
		if (a[1] == "min") f.MinimumSize = new Size(int.Parse(a[2]), 300);
		if (a[1] == "full") { f.FormBorderStyle = FormBorderStyle.None; f.Bounds = Screen.PrimaryScreen.Bounds; }
		if (a[1] == "dialog") f.Shown += (s, e) => new Form { Text = a[0] + " dialog", Width = 500, Height = 300, AutoScaleMode = AutoScaleMode.None }.Show(f);
		if (a[1] == "slow" || a[1] == "slowmax") f.Shown += (s, e) => { f.Refresh(); System.Threading.Thread.Sleep(1200); };
		if (a[1] == "slowmax") f.WindowState = FormWindowState.Maximized;
		if (a[1] == "grow") { f.FormBorderStyle = FormBorderStyle.FixedSingle; var t = new Timer { Interval = 2500, Enabled = true }; t.Tick += (s, e) => { t.Stop(); f.Size = new Size(f.Width + 90, f.Height + 60); }; }
		if (a[1] == "block") { f.Shown += (s, e) => ShutdownBlockReasonCreate(f.Handle, "not saved"); f.FormClosing += (s, e) => e.Cancel = e.CloseReason == CloseReason.WindowsShutDown; }
		if (a[1] == "text") {
			var box = new TextBox { Multiline = true, Dock = DockStyle.Fill };
			box.TextChanged += (s, e) => f.Text = "typed " + box.Text;
			f.Controls.Add(box); f.Menu = new MainMenu(new[] { new MenuItem("&File", new[] { new MenuItem("&New") }) });
			f.Shown += (s, e) => { f.Activate(); box.Focus(); };
		}
		Application.Run(f);
	}
}
'@
}

$config = "$env:APPDATA\memphis\config.kdl"
$opened = @()
# More than we aim for is worth knowing, but nothing is broken.
function Warn-Above($most, $size) { if ($size -gt $most) { "WARNING $([math]::Round($size, 1)) MiB, more than $most" } }
function Open($title, $kind = 'normal', $width = 600) {
	$p = Start-Process $win "`"$title`"", $kind, $width -PassThru
	$script:opened += $p
	for ($i = 0; $i -lt 50 -and [U]::Find($title) -eq [IntPtr]::Zero; $i++) { Start-Sleep -Milliseconds 100 }
	Start-Sleep -Milliseconds 600
	$p
}
# Windows gives focus to whatever this script starts, but not to programs that
# open by themselves.
function Open-Background($title) {
	$r = Invoke-CimMethod -ClassName Win32_Process -MethodName Create -Arguments @{ CommandLine = "`"$win`" `"$title`" normal 600" }
	$script:opened += Get-Process -Id $r.ProcessId
	for ($i = 0; $i -lt 50 -and [U]::Find($title) -eq [IntPtr]::Zero; $i++) { Start-Sleep -Milliseconds 100 }
	Start-Sleep -Milliseconds 600
}
function Click-At($x, $y) { [Windows.Forms.Cursor]::Position = New-Object Drawing.Point $x, $y; [U]::Click(); Start-Sleep -Milliseconds 300 }
function Start-Wm { $script:wmp = Start-Process $Wm -PassThru; $null = $wmp.Handle; Start-Sleep -Milliseconds 1200 }
function Close-All {
	$script:opened | ? { -not $_.HasExited } | % { [U]::NtResumeProcess($_.Handle) | Out-Null; $_.Kill() }
	$script:opened = @(); Start-Sleep -Milliseconds 500
}

$screen = [Windows.Forms.Screen]::PrimaryScreen
$dpi = Get-Process explorer -EA 0 | ? { $_.MainWindowHandle -ne 0 } | select -First 1 | % { [U]::GetDpiForWindow($_.MainWindowHandle) }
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
function Onscreen($title) { $f = [int[]]([U]::Frame($title) -split '[, x]'); if ($f[0] -lt 0 -or $f[1] -lt 0 -or $f[0] + $f[2] -gt $W -or $f[1] + $f[3] -gt $H) { throw "$title is at $f" } }
function Truly($what, $value) { if (-not $value) { throw $what } }
function Check($name, [scriptblock]$body) {
	if ($name -notlike $Only) { return }
	try { & $body; "ok      $name" } catch { "FAILED  $name`: $_" } finally { Close-All }
}

function End-Checks {
	$wmp.Refresh(); if (-not $wmp.HasExited) { "memory: $([math]::Round($wmp.PrivateMemorySize64 / 1MB, 2)) MiB"; $wmp.Kill() }
}
