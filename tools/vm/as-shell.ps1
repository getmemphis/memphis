# Starts memphis as the shell, for the checks of the bar and quick settings.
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
	[DllImport("powrprof")] static extern int CallNtPowerInformation(int what, IntPtr i, int n, out int o, int m);
	/// Whether some program keeps the screen on.
	public static bool Awake() { int o; CallNtPowerInformation(16, IntPtr.Zero, 0, out o, 4); return (o & 2) != 0; }
	public static string Work() { var r = new int[4]; SystemParametersInfo(0x30, 0, r, 0); return string.Join(" ", r); }
	public static void Move(int x, int y) { SetCursorPos(x, y); mouse_event(1, 0, 0, 0, IntPtr.Zero); Thread.Sleep(150); }
	public static void Click(int x, int y) { Move(x, y); mouse_event(2, 0, 0, 0, IntPtr.Zero); mouse_event(4, 0, 0, 0, IntPtr.Zero); Thread.Sleep(500); }
	public static void Middle(int x, int y) { Move(x, y); mouse_event(0x20, 0, 0, 0, IntPtr.Zero); mouse_event(0x40, 0, 0, 0, IntPtr.Zero); Thread.Sleep(500); }
	public static void Right() { mouse_event(8, 0, 0, 0, IntPtr.Zero); mouse_event(16, 0, 0, 0, IntPtr.Zero); }
	public static void Down() { mouse_event(2, 0, 0, 0, IntPtr.Zero); Thread.Sleep(80); }
	public static void Up() { mouse_event(4, 0, 0, 0, IntPtr.Zero); Thread.Sleep(400); }
	public static void Drag(int x, int y, int tox, int toy) { Move(x, y); Down(); for (int i = 1; i <= 8; i++) { SetCursorPos(x + (tox - x) * i / 8, y + (toy - y) * i / 8); mouse_event(1, 0, 0, 0, IntPtr.Zero); Thread.Sleep(30); } }
	struct CD { public IntPtr what; public int n; public IntPtr p; }
	[DllImport("user32", EntryPoint = "SendMessageW")] static extern IntPtr SendData(IntPtr w, int m, IntPtr a, ref CD d);
	/// Sends this many bytes that mean nothing.
	public static int Data(IntPtr w, int what, int n) { var b = Marshal.AllocHGlobal(n + 1); for (int i = 0; i < n; i++) Marshal.WriteByte(b, i, 0x77); var d = new CD { what = (IntPtr)what, n = n, p = b }; var r = (int)SendData(w, 0x4a, IntPtr.Zero, ref d); Marshal.FreeHGlobal(b); return r; }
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
Stop-Process -Name memphis-wm, memphis-bar, memphis-quick, memphis-launcher, memphis-wallpaper, testwin -Force -EA 0
taskkill /f /im explorer.exe 2>&1 | Out-Null; Start-Sleep 1
$wmp = Start-Process $Wm '--shell' -PassThru; $null = $wmp.Handle
# Windows can hold programs it has never seen for a while.
Until 'no bar' { [U]::IsWindowVisible((Bar)) } 200

function End-Shell {
	Stop-Process -Name memphis-wm, memphis-bar, memphis-quick, memphis-launcher, memphis-wallpaper -Force -EA 0
	if (-not (Get-Process explorer -EA 0)) { Start-Process explorer.exe }
}
