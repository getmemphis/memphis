# Checks two monitors: the main one and a second one to its right, desktop
# extended, memphis already running with the default config. Uses workspaces 7
# and 8. Needs a second screen or a virtual display driver.
param([string]$Only = '*', [string]$Shots = '')
. "$PSScriptRoot\common.ps1"
Add-Type -TypeDefinition @'
using System; using System.Text; using System.Collections.Generic; using System.Runtime.InteropServices;
public static class M {
	struct Box { public int L, T, R, B; }
	delegate bool Each(IntPtr w, IntPtr l);
	[DllImport("user32")] static extern bool EnumWindows(Each e, IntPtr l);
	[DllImport("user32")] static extern bool IsWindowVisible(IntPtr w);
	[DllImport("user32")] static extern uint GetWindowThreadProcessId(IntPtr w, out uint p);
	[DllImport("user32")] static extern bool GetWindowRect(IntPtr w, out Box r);
	[DllImport("shcore")] static extern int GetDpiForMonitor(IntPtr m, int t, out int x, out int y);
	[DllImport("user32")] static extern IntPtr MonitorFromPoint(long p, int f);
	public static string[] Of(int pid) { var all = new List<string>(); EnumWindows((w, l) => { uint p; GetWindowThreadProcessId(w, out p); Box r; if (p == pid && IsWindowVisible(w) && GetWindowRect(w, out r) && r.R - r.L > 200) all.Add(r.L + "," + r.T + " " + (r.R - r.L) + "x" + (r.B - r.T)); return true; }, IntPtr.Zero); return all.ToArray(); }
	public static int Dpi(int x, int y) { int a, b; GetDpiForMonitor(MonitorFromPoint((long)(uint)x | ((long)y << 32), 2), 0, out a, out b); return a; }
}
'@
$one = [Windows.Forms.Screen]::PrimaryScreen; $two = [Windows.Forms.Screen]::AllScreens | ? { -not $_.Primary } | select -First 1
if (-not $two) { 'FAILED  there is no second monitor'; exit }
$Alt = 0x12; $Ctrl = 0x11; $Shift = 0x10; $L = 0x25; $R = 0x27
function Box($title) { $f = [int[]]([U]::Frame($title) -split '[, x]'); New-Object Drawing.Rectangle $f[0], $f[1], $f[2], $f[3] }
function On($title, $screen) { for ($i = 0; $i -lt 20; $i++) { if ($screen.WorkingArea.Contains((Box $title))) { return }; Start-Sleep -Milliseconds 100 }; throw "$title is at $(Box $title), not inside $($screen.WorkingArea)" }
function Hidden($title) { for ($i = 0; $i -lt 20; $i++) { $b = Box $title; if (-not ($one.Bounds.IntersectsWith($b) -or $two.Bounds.IntersectsWith($b))) { return }; Start-Sleep -Milliseconds 100 }; throw "$title shows at $b" }
# Whole on its own monitor, or nowhere.
function No-Peek($titles, $home1) { foreach ($t in $titles) { $b = Box $t; $other = if ($home1 -eq $one) { $two } else { $one }; if ($other.Bounds.IntersectsWith($b)) { throw "$t peeks over the edge: $b" } } }
function Front($want) { for ($i = 0; $i -lt 20; $i++) { if ([U]::Title() -eq $want) { return }; Start-Sleep -Milliseconds 100 }; throw "in front: $([U]::Title()), not $want" }
function Shot($name) { if (-not $Shots) { return }; $v = [Windows.Forms.SystemInformation]::VirtualScreen; $b = New-Object Drawing.Bitmap $v.Width, $v.Height; [Drawing.Graphics]::FromImage($b).CopyFromScreen($v.X, $v.Y, 0, 0, $b.Size); $b.Save("$Shots\$name.png"); $b.Dispose() }
# Workspace 7 on both, with the focus on the first.
function Fresh { [U]::Press($Alt, $Shift, $R); [U]::Press($Alt, 0x37); [U]::Press($Alt, $Shift, $L); [U]::Press($Alt, 0x37); Start-Sleep -Milliseconds 300 }

"  monitors: $($one.Bounds.Width)x$($one.Bounds.Height) at $([M]::Dpi($one.Bounds.X + 9, $one.Bounds.Y + 9)) dpi, $($two.Bounds.Width)x$($two.Bounds.Height) at $([M]::Dpi($two.Bounds.X + 9, $two.Bounds.Y + 9)) dpi"
Check 'bar on both, in the right size' {
	$bars = [M]::Of((Get-Process memphis-bar).Id); "  bars: $($bars -join ' | ')"
	foreach ($s in $one, $two) { $dpi = [M]::Dpi($s.Bounds.X + 9, $s.Bounds.Y + 9); $high = ($s.Bounds.Height - $s.WorkingArea.Height) * 96 / $dpi; Truly "$($s.DeviceName) keeps $high for the bar" ([math]::Abs($high - 68) -le 1) }
	Truly "$($bars.Count) bars" ($bars.Count -eq 2)
}
Check 'wallpaper on both' {
	$w = [M]::Of((Get-Process memphis-wallpaper).Id); "  wallpapers: $($w -join ' | ')"
	foreach ($s in $one, $two) { $b = $s.Bounds; Truly "none on $($s.DeviceName)" ($w -contains "$($b.X),$($b.Y) $($b.Width)x$($b.Height)") }
}
Check 'nothing peeks over the edge' {
	Fresh; 1..4 | % { Open "P$_" | Out-Null }; $all = 'P1', 'P2', 'P3', 'P4'
	On P4 $one; No-Peek $all $one; Shot 'four-windows'
	1..3 | % { [U]::Press($Alt, $L); Start-Sleep -Milliseconds 400; No-Peek $all $one }; On P1 $one
}
Check 'move a window over and back' {
	Fresh; Open A1 | Out-Null; Open A2 | Out-Null; On A2 $one
	[U]::Press($Alt, $Ctrl, $Shift, $R); On A2 $two; On A1 $one; Front A2; Shot 'one-each'
	[U]::Press($Alt, $Shift, $L); Front A1; [U]::Press($Alt, $Shift, $R); Front A2
	[U]::Press($Alt, $Ctrl, $Shift, $L); On A2 $one
}
Check 'new windows open on the monitor in use' {
	Fresh; Open B1 | Out-Null; On B1 $one; [U]::Press($Alt, $Shift, $R); Start-Sleep -Milliseconds 300; Open B2 | Out-Null; On B2 $two; On B1 $one
}
Check 'each has its own workspaces' {
	Fresh; Open C1 | Out-Null; Open C2 | Out-Null; [U]::Press($Alt, $Ctrl, $Shift, $R); On C2 $two; $before = Box C1
	[U]::Press($Alt, 0x38); Hidden C2; Truly "C1 moved to $(Box C1)" ((Box C1) -eq $before)
	[U]::Press($Alt, 0x37); On C2 $two; [U]::Press($Alt, $Shift, $L); [U]::Press($Alt, 0x38); Hidden C1; On C2 $two; [U]::Press($Alt, 0x37); On C1 $one
}
Check 'launcher opens on the monitor in use' {
	Fresh; foreach ($s in $two, $one) {
		[U]::Press($Alt, $Shift, $(if ($s -eq $two) { $R } else { $L })); Start-Sleep -Milliseconds 200; [U]::Press($Alt, 0x44); Start-Sleep -Milliseconds 700; $b = Box Launcher; if ($s -eq $two) { Shot 'launcher' }
		[U]::Press($Alt, 0x44); Start-Sleep -Milliseconds 300; "  launcher: $b"; Truly "launcher at $b" ($s.Bounds.Contains($b))
	}
}
[U]::Press($Alt, $Shift, $R); [U]::Press($Alt, 0x31); [U]::Press($Alt, $Shift, $L); [U]::Press($Alt, 0x31)
