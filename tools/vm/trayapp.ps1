# A program with tray icons, for tray.ps1. Open-Tray starts it, and every click
# it hears about ends up in $trayLog, as the number of the icon and the event.
$trayExe = "$env:TEMP\trayapp.exe"; $trayLog = "$env:TEMP\trayapp.txt"
Remove-Item $trayExe -EA 0
Add-Type -ReferencedAssemblies System.Windows.Forms, System.Drawing -OutputType WindowsApplication -OutputAssembly $trayExe -TypeDefinition @'
using System; using System.Drawing; using System.IO; using System.Runtime.InteropServices; using System.Windows.Forms;
[assembly: System.Reflection.AssemblyTitle("Tray test")]
class T : Form {
	[StructLayout(LayoutKind.Sequential, CharSet = CharSet.Unicode)] struct D { public int size; public IntPtr window; public int id, flags, callback; public IntPtr icon; [MarshalAs(UnmanagedType.ByValTStr, SizeConst = 128)] public string tip; public int state, mask; [MarshalAs(UnmanagedType.ByValTStr, SizeConst = 256)] public string info; public int version; [MarshalAs(UnmanagedType.ByValTStr, SizeConst = 64)] public string title; public int infoFlags; public Guid guid; public IntPtr big; }
	[DllImport("shell32", CharSet = CharSet.Unicode)] static extern bool Shell_NotifyIconW(int what, ref D d);
	[DllImport("user32", CharSet = CharSet.Unicode)] static extern int RegisterWindowMessage(string s);
	[DllImport("user32")] static extern bool DestroyIcon(IntPtr i);
	[DllImport("user32")] static extern bool SetForegroundWindow(IntPtr w);
	[DllImport("user32")] static extern IntPtr CreatePopupMenu();
	[DllImport("user32", CharSet = CharSet.Unicode)] static extern bool AppendMenu(IntPtr m, int f, IntPtr id, string s);
	[DllImport("user32")] static extern int TrackPopupMenu(IntPtr m, int f, int x, int y, int r, IntPtr w, IntPtr p);
	static Guid own = new Guid("6f1c2a54-93d8-4f0e-8a6b-2d7e5b1c9a30");
	static string log; static int created = RegisterWindowMessage("TaskbarCreated");
	int version, count, step; bool hidden; string mode;
	static void Log(string s) { for (int i = 0; i < 20; i++) try { File.AppendAllText(log, s + "\r\n"); return; } catch (IOException) { System.Threading.Thread.Sleep(5); } }
	IntPtr Picture(int n) { using (var b = new Bitmap(16, 16)) { using (var g = Graphics.FromImage(b)) g.Clear(Color.FromArgb(255, n * 40 % 256, 120, 255 - n * 7 % 256)); return b.GetHicon(); } }
	D Data(int n) { var d = new D { window = Handle, id = n, callback = 0x8001, tip = "Tray test - icon " + n }; d.size = Marshal.SizeOf(d); if (mode == "guid") { d.flags = 0x20; d.guid = own; } return d; }
	void Send(int what, int n, int flags, int picture) { var d = Data(n); d.flags |= flags; d.icon = Picture(picture); if (hidden) { d.flags |= 8; d.state = d.mask = 1; } if (what == 4) d.version = version; if (!Shell_NotifyIconW(what, ref d)) Log("refused " + what); DestroyIcon(d.icon); }
	void Add() { for (int n = 1; n <= count; n++) { Send(0, n, 7, n); if (version > 0) Send(4, n, 0, n); } }
	T(string[] a) {
		version = int.Parse(a[0]); count = int.Parse(a[1]); mode = a[2]; hidden = mode == "hidden"; Text = "tray owner"; ShowInTaskbar = false; var h = Handle; Add();
		if (mode == "busy") { var t = new Timer { Interval = 50, Enabled = true }; t.Tick += (s, e) => Send(1, 1, 2, step++); }
		if (mode == "flood") { var t = new Timer { Interval = 1500, Enabled = true }; t.Tick += (s, e) => { t.Stop(); for (int i = 0; i < 1000; i++) Send(1, 1, 6, i); Log("done"); }; }
		if (mode == "notice") { var t = new Timer { Interval = 1000, Enabled = true }; t.Tick += (s, e) => { t.Stop(); var d = Data(1); d.flags = 0x10; d.info = "something happened"; d.title = "hello"; Shell_NotifyIconW(1, ref d); Log("noticed"); }; }
		if (mode == "guid") { var t = new Timer { Interval = 1000, Enabled = true }; t.Tick += (s, e) => { t.Stop(); var d = Data(0); d.window = IntPtr.Zero; d.flags |= 0x10; d.info = "something happened"; Log(Shell_NotifyIconW(1, ref d) ? "noticed" : "refused"); }; }
		if (mode == "changing") { var t = new Timer { Interval = 2500, Enabled = true }; t.Tick += (s, e) => { if (step++ == 0) Send(0, 2, 7, 2); else { t.Stop(); Send(2, 2, 0, 2); } }; }
	}
	protected override void SetVisibleCore(bool v) { base.SetVisibleCore(false); }
	protected override void WndProc(ref Message m) {
		if (m.Msg == created) Add();
		if (m.Msg == 0x8001) {
			int what = (int)(m.LParam.ToInt64() & 0xffff), n = version >= 4 ? (int)(m.LParam.ToInt64() >> 16 & 0xffff) : m.WParam.ToInt32();
			Log(n + " " + what.ToString("x"));
			if (mode == "menu" && what == 0x205) { var menu = CreatePopupMenu(); AppendMenu(menu, 0, (IntPtr)1, "Quit"); SetForegroundWindow(Handle); var p = Cursor.Position; Log("menu opens"); TrackPopupMenu(menu, 0x20, p.X, p.Y, 0, Handle, IntPtr.Zero); Log("menu closed"); }
		}
		base.WndProc(ref m);
	}
	[STAThread] static void Main(string[] a) { log = a[3]; Application.Run(new T(a)); }
}
'@

function Open-Tray($version = 0, $count = 1, $mode = 'plain') {
	Remove-Item $trayLog -EA 0
	$p = Start-Process $trayExe $version, $count, $mode, "`"$trayLog`"" -PassThru; $script:opened += $p
	Start-Sleep -Milliseconds 700
	$p
}
function Tray-Log { @(Get-Content $trayLog -EA 0) -join ',' }
function Tray-Says($want) { Until "the app heard '$(Tray-Log)', not '$want'" { (Tray-Log) -eq $want } 20 }
