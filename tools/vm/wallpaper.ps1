# Checks the wallpaper. Run like bar.ps1, with memphis-wallpaper.exe and the
# pictures of assets/wallpapers next to the others. Replaces the config.
param([string]$Wm, [string]$Only = '*')
. "$PSScriptRoot\common.ps1"
. "$PSScriptRoot\as-shell.ps1"
Add-Type -TypeDefinition @'
using System; using System.Runtime.InteropServices;
public static class P {
	[DllImport("user32")] public static extern IntPtr WindowFromPoint(long p);
	[DllImport("user32")] public static extern bool SetWindowPos(IntPtr w, IntPtr after, int x, int y, int cx, int cy, int f);
	[DllImport("user32", CharSet = CharSet.Unicode)] public static extern bool SystemParametersInfo(int a, int b, string c, int d);
}
'@

$folder = Split-Path $Wm
function Paper { [U]::FindWindow('memphis-wallpaper', 'memphis-wallpaper') }
function Use-Paper($line) { [IO.File]::WriteAllText($config, "$line`n") }
# How many of 60 points look like in this picture. Edges can differ a bit.
function Alike($path) {
	$picture = New-Object Drawing.Bitmap $path; $shot = New-Object Drawing.Bitmap $SW, $SH; $draw = [Drawing.Graphics]::FromImage($shot); $draw.CopyFromScreen(0, 0, 0, 0, $shot.Size)
	$zoom = [math]::Max($SW / $picture.Width, $SH / $picture.Height); $dx = ($picture.Width - $SW / $zoom) / 2; $dy = ($picture.Height - $SH / $zoom) / 2; $same = 0
	foreach ($x in 1..10) { foreach ($y in 1..6) {
		$sx = [int]($SW * $x / 11); $sy = [int](($SH - 120 * $scale) * $y / 7); $a = $shot.GetPixel($sx, $sy); $b = $picture.GetPixel([int]($dx + $sx / $zoom), [int]($dy + $sy / $zoom))
		if ([math]::Abs($a.R - $b.R) + [math]::Abs($a.G - $b.G) + [math]::Abs($a.B - $b.B) -lt 24) { $same++ }
	} }
	$draw.Dispose(); $shot.Dispose(); $picture.Dispose(); $same
}
function Shows($name) { $path = if ($name -match '\\') { $name } else { "$folder\memphis-$name.png" }; $script:n = 0; Until "doesn't show $name, $script:n of 60 points" { ($script:n = Alike $path) -ge 52 } 25 }
function Plain { $shot = New-Object Drawing.Bitmap $SW, $SH; $draw = [Drawing.Graphics]::FromImage($shot); $draw.CopyFromScreen(0, 0, 0, 0, $shot.Size); $c = 1..9 | % { $shot.GetPixel([int]($SW * $_ / 10), [int]($SH / 2)).ToArgb() } | sort -Unique; $draw.Dispose(); $shot.Dispose(); @($c).Count -eq 1 -and ($c -band 0xffffff) -ne 0 }
$theirs = (Get-ItemProperty 'HKCU:\Control Panel\Desktop').WallPaper

Check 'shows ours without being asked' { Until 'no wallpaper' { [U]::IsWindowVisible((Paper)) }; Shows 'arches' }
Check 'stays behind' {
	Open one | Out-Null; Title-Is 'one'; [M]::Click(3, 3); Start-Sleep -Milliseconds 300; [P]::SetWindowPos((Paper), [IntPtr]::Zero, 0, 0, 0, 0, 0x13) | Out-Null; Start-Sleep -Milliseconds 300
	$f = [int[]]([U]::Frame('one') -split '[, x]'); $at = [P]::WindowFromPoint(([long]($f[1] + 50) -shl 32) -bor ($f[0] + 50)); Truly 'covers a window' ($at -ne (Paper))
}
Check 'a click on it is one on the desktop' {
	Truly 'has no keyboard' ([U]::GetForegroundWindow() -eq (Paper)); Bar-Is $true; $f = [U]::Frame('one'); Open two | Out-Null; Title-Is 'two'; Is one $f
	Close-All; [U]::Press($Alt, 0x44); Until 'no launcher' { [U]::IsWindowVisible([U]::FindWindow('memphis-launcher', 'Launcher')) }; [M]::Click(200, 200)
	Until 'launcher stays open' { -not [U]::IsWindowVisible([U]::FindWindow('memphis-launcher', 'Launcher')) }; Bar-Is $true
}
Check 'changes when the config is saved' { foreach ($name in 'terrazzo', 'skyline', 'tiles') { Use-Paper "wallpaper `"$name`""; Shows $name } }
Check 'all of ours work' { foreach ($name in 'afterhours', 'arcade', 'echo', 'gallery', 'quarters') { Use-Paper "wallpaper `"$name`""; Shows $name } }
Check 'own pictures, also of other shapes' {
	foreach ($size in '900x900', '1200x300') {
		$w, $h = [int[]]($size -split 'x'); $path = "$env:TEMP\mein bild $size.jpg"; $b = New-Object Drawing.Bitmap $w, $h; $d = [Drawing.Graphics]::FromImage($b)
		$d.Clear([Drawing.Color]::Teal); $d.FillRectangle([Drawing.Brushes]::Orange, 0, 0, [int]($w / 2), $h); $d.Dispose(); $b.Save($path, [Drawing.Imaging.ImageFormat]::Jpeg); $b.Dispose()
		Use-Paper "wallpaper `"$($path -replace '\\', '\\')`""; Shows $path; Remove-Item $path
	}
}
Check 'the one of windows' {
	Use-Paper 'wallpaper "windows"'; [P]::SystemParametersInfo(20, 0, "$folder\memphis-echo.png", 3) | Out-Null; Shows "$folder\memphis-echo.png"
	[P]::SystemParametersInfo(20, 0, "$folder\memphis-arcade.png", 3) | Out-Null; Shows "$folder\memphis-arcade.png"
}
Check 'a missing or broken picture gives a plain color' {
	Use-Paper 'wallpaper "C:\\nothing\\here.png"'; Until 'not plain' { Plain } 30; Set-Content "$env:TEMP\broken.png" 'nope'
	Use-Paper "wallpaper `"$("$env:TEMP\broken.png" -replace '\\', '\\')`""; Start-Sleep 1; Until 'not plain' { Plain } 30; Truly 'ended' (Get-Process memphis-wallpaper -EA 0)
	Use-Paper 'wallpaper "arches"'; Shows 'arches'
}
Check 'comes back after a crash' { $old = (Get-Process memphis-wallpaper).Id; Stop-Process -Name memphis-wallpaper -Force; Until 'gone' { (Get-Process memphis-wallpaper -EA 0) -and (Get-Process memphis-wallpaper).Id -ne $old }; Shows 'arches' }
Check 'small and idle' {
	Start-Sleep 2; $p = Get-Process memphis-wallpaper; $size = $p.PrivateMemorySize64 / 1MB; $cpu = $p.TotalProcessorTime; Start-Sleep 4; $p.Refresh(); $used = ($p.TotalProcessorTime - $cpu).TotalMilliseconds
	"        $([math]::Round($size, 1)) MiB, $used ms in 4 s"; Truly 'too big' ($size -lt 10); Truly 'busy' ($used -lt 50)
}
Check 'ends with memphis, and leaves explorer alone' {
	Stop-Process -Id $wmp.Id -Force; Until 'still there' { -not (Get-Process memphis-wallpaper -EA 0) }
	$next = Start-Process $Wm -PassThru; Start-Sleep 2; $there = Get-Process memphis-wallpaper -EA 0; Stop-Process -Id $next.Id -Force; Truly 'runs next to explorer' (-not $there)
}
[P]::SystemParametersInfo(20, 0, $theirs, 3) | Out-Null
Remove-Item $config -EA 0
End-Shell
