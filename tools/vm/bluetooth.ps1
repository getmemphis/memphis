# Checks the bluetooth page. Run like quick.ps1, but with a memphis-quick.exe built
# with --features pretend, which has made-up devices.
param([string]$Wm, [string]$Only = '*')
. "$PSScriptRoot\common.ps1"
. "$PSScriptRoot\as-shell.ps1"
Add-Type -AssemblyName System.Windows.Forms

function Quick { [U]::FindWindow('memphis-quick', 'Quick settings') }
function Quick-Is($open) { Until "quick settings are not $(if ($open) { 'open' } else { 'closed' })" { ((Get-Process memphis-quick -EA 0) -and [U]::IsWindowVisible((Quick))) -eq $open -or (-not $open -and -not (Get-Process memphis-quick -EA 0)) } }
function Close-Quick { if (Get-Process memphis-quick -EA 0) { [U]::PostMessage((Quick), 0x10, [IntPtr]::Zero, [IntPtr]::Zero) | Out-Null }; Quick-Is $false }
function Parts { @($A::FromHandle((Quick)).FindAll('Children', [Windows.Automation.Condition]::TrueCondition)) }
function Find($id) { Parts | ? { $_.Current.AutomationId -eq $id } | select -First 1 }
function Part($id) { Until "no $id, only $((Parts | % { $_.Current.AutomationId }) -join ', ')" { Find $id } 40; Find $id }
function Has-Focus($id) { Until "$((Parts | ? { $_.Current.HasKeyboardFocus } | % { $_.Current.AutomationId })) has the keyboard, not $id" { (Part $id).Current.HasKeyboardFocus } 20 }
function Click-Part($id, $share = 0.5) { $r = (Part $id).Current.BoundingRectangle; [M]::Click([int]($r.X + $r.Width * $share), [int]($r.Y + $r.Height / 2)) }
function Says($text) { Until "doesn't say '$text' but '$((Parts | % { $_.Current.Name }) -join ' | ')'" { (Parts | % { $_.Current.Name }) -contains $text } 40 }
function Value($id) { (Part $id).GetCurrentPattern([Windows.Automation.ValuePattern]::Pattern).Current.Value }
function Send($text) { [Windows.Forms.SendKeys]::SendWait($text); Start-Sleep -Milliseconds 200 }
function Connected-To($name) { Until "$name is not in the card" { (Find 'forget').Current.ItemStatus -eq $name } 40 }
function Gone($id) { Until "$id is still there" { -not (Find $id) } 40 }
function Status($name, $text) { Until "$name says '$((Find "device-$name").Current.ItemStatus)', not '$text'" { (Find "device-$name").Current.ItemStatus -eq $text } 40 }
function Open-Page { Close-Quick; [U]::Press($Alt, 0x41); Quick-Is $true; Click-Part 'open-bluetooth'; Part 'device-Pixel' | Out-Null }
Bar-Is $true

Check 'opens and goes back' {
	Open-Page; Connected-To 'Headphones'; Status 'Mouse' 'Connected, battery 45%'; Click-Part 'back'; Part 'open-bluetooth' | Out-Null; Has-Focus 'open-bluetooth'
	Click-Part 'open-bluetooth'; Part 'device-Pixel' | Out-Null; [U]::Press(27); Part 'open-bluetooth' | Out-Null; [U]::Press(27); Quick-Is $false
}
Check 'a number to type' { Open-Page; Click-Part 'device-Keyboard K2'; Says 'Type this on the keyboard Then press Enter on it'; Connected-To 'Keyboard K2' }
Check 'a number to compare' {
	Open-Page; Click-Part 'device-Pixel'; Says '715 024 Does your phone show the same number?'; Click-Part 'cancel'; Status 'Pixel' 'Ready to pair'
	Click-Part 'device-Pixel'; Part 'go' | Out-Null; Click-Part 'go'; Connected-To 'Pixel'
}
Check 'pairing that fails' { Open-Page; Click-Part 'device-Broken'; Part 'go' | Out-Null; Truly (Part 'go').Current.Name ((Part 'go').Current.Name -eq 'Try again'); Click-Part 'cancel'; Status 'Broken' 'Ready to pair' }
Check 'connects and disconnects' {
	Open-Page; Click-Part 'disconnect'; Status 'Headphones' 'Click to connect'; Click-Part 'device-Kitchen speaker'; Connected-To 'Kitchen speaker'
	Click-Part 'device-Old speaker'; Part 'go' | Out-Null; Click-Part 'cancel'; Until 'no question' { (Find 'cancel').Current.Name -eq 'Keep it' } 30
	Click-Part 'go'; Gone 'device-Old speaker'; Part 'device-Pixel' | Out-Null
}
Check 'a mouse can only be forgotten' { Open-Page; Click-Part 'device-Mouse'; Connected-To 'Mouse'; Truly 'has a button to disconnect' (-not (Find 'disconnect')); Click-Part 'forget'; Click-Part 'go'; Gone 'device-Mouse'; Connected-To 'Headphones' }
Check 'works with the keyboard' {
	Close-Quick; [U]::Press($Alt, 0x41); Quick-Is $true; 1..4 | % { [U]::Press(9) }; Has-Focus 'open-bluetooth'; [U]::Press(13); Part 'device-Pixel' | Out-Null
	1..5 | % { [U]::Press(9) }; Has-Focus 'device-Mouse'; 1..2 | % { [U]::Press(40) }; Has-Focus 'device-Old speaker'
	[U]::Press(46); Has-Focus 'go'; [U]::Press(27); Part 'device-Pixel' | Out-Null
}
Check 'a click elsewhere closes it, and it stays small' {
	Open-Page; $size = (Get-Process memphis-quick).PrivateMemorySize64 / 1MB; "        $([math]::Round($size, 1)) MB"; Truly "$size MB" ($size -lt 10)
	[M]::Click(200, 200); Quick-Is $false
}
End-Shell
