# Checks the Wi-Fi page. Run like quick.ps1, but with a memphis-quick.exe built
# with --features pretend-wifi, which has made-up networks.
param([string]$Wm, [string]$Only = '*')
. "$PSScriptRoot\common.ps1"
. "$PSScriptRoot\as-shell.ps1"
Add-Type -AssemblyName System.Windows.Forms

$apostrophe = [char]0x2019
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
function Connected-To($name) { Until "not connected to $name" { (Find 'disconnect').Current.ItemStatus -eq $name } 40 }
function Open-Page { Close-Quick; [U]::Press($Alt, 0x41); Quick-Is $true; Click-Part 'open-wi-fi'; Part 'network-Home' | Out-Null }
Bar-Is $true

Check 'opens and goes back' {
	Open-Page; Connected-To 'Home 5G'; Click-Part 'back'; Part 'open-wi-fi' | Out-Null
	Click-Part 'open-wi-fi'; Part 'network-Home' | Out-Null; [U]::Press(27); Part 'open-wi-fi' | Out-Null; [U]::Press(27); Quick-Is $false
}
Check 'joins with a password' {
	Open-Page; Click-Part 'network-Upstairs'; Has-Focus 'password'
	Send 'short'; [U]::Press(13); Says 'It has at least 8 characters.'
	Send ' but wrong'; Truly "shows '$(Value 'password')'" ((Value 'password') -eq ([string][char]0x2022 * 15)); [U]::Press(13)
	Says "That password didn${apostrophe}t work. Check capital letters."; Has-Focus 'password'
	Click-Part 'show'; Truly "is '$(Value 'password')'" ((Value 'password') -eq 'short but wrong')
	Click-Part 'password'; Send '^a'; Send 'right-password'; [U]::Press(13); Connected-To 'Upstairs'
}
Check 'pastes, and keeps secrets off the clipboard' {
	[Windows.Forms.Clipboard]::SetText('right-password'); Open-Page; Click-Part 'network-Upstairs'; Has-Focus 'password'
	Send '^v'; Send '^a'; [Windows.Forms.Clipboard]::SetText('other'); Send '^c'; Truly 'was copied' ([Windows.Forms.Clipboard]::GetText() -eq 'other')
	Click-Part 'show'; Truly "is '$(Value 'password')'" ((Value 'password') -eq 'right-password')
}
Check 'edits in the middle' {
	Open-Page; Click-Part 'network-Upstairs'; Click-Part 'show'; Click-Part 'password'; Send 'ab{(}d'; Send '{LEFT}c{HOME}+{RIGHT}X{END}{BACKSPACE}'
	Truly "is '$(Value 'password')'" ((Value 'password') -ceq 'Xb(c')
	Click-Part 'password' 0.02; Send 'Y'; Truly "is '$(Value 'password')'" ((Value 'password') -ceq 'YXb(c')
}
Check 'an open network' { Open-Page; Click-Part 'network-Kebab Corner Guest'; (Part 'go').Current.Name | % { Truly $_ ($_ -eq 'Join anyway') }; Click-Part 'go'; Connected-To 'Kebab Corner Guest' }
Check 'a hidden network' { Open-Page; 1..20 | % { [M]::Wheel(-1) }; Click-Part 'hidden'; Has-Focus 'name'; Send 'secret{TAB}'; Has-Focus 'password'; Send '{TAB}{TAB}{TAB}'; Has-Focus 'cancel'; [U]::Press(13); Part 'hidden' | Out-Null }
Check 'forgets and disconnects' {
	Open-Page; Click-Part 'forget'; Click-Part 'cancel'; Connected-To 'Home 5G'; Click-Part 'disconnect'; Until 'still connected' { -not (Find 'disconnect') } 30
	Click-Part 'network-Home'; Connected-To 'Home'; Click-Part 'forget'; Click-Part 'go'; Until 'still there' { -not (Find 'disconnect') -and -not (Find 'network-Home') } 30
}
Check 'works with the keyboard' {
	Close-Quick; [U]::Press($Alt, 0x41); Quick-Is $true; [U]::Press(9); [U]::Press(9); Has-Focus 'open-wi-fi'; [U]::Press(13); Part 'network-Home' | Out-Null
	1..5 | % { [U]::Press(9) }; Has-Focus 'network-Home'; 1..18 | % { [U]::Press(40) }; Has-Focus 'hidden'; 1..18 | % { [U]::Press(38) }; Has-Focus 'network-Home'
	[U]::Press(46); Has-Focus 'go'; [U]::Press(27); Part 'network-Home' | Out-Null
}
Check 'screen readers can fill it in' {
	Open-Page; (Part 'network-Upstairs').GetCurrentPattern([Windows.Automation.InvokePattern]::Pattern).Invoke(); $field = Part 'password'
	Truly 'is not secret' $field.Current.IsPassword; $field.GetCurrentPattern([Windows.Automation.ValuePattern]::Pattern).SetValue('right-password'); Start-Sleep -Milliseconds 300
	(Part 'go').GetCurrentPattern([Windows.Automation.InvokePattern]::Pattern).Invoke(); Connected-To 'Upstairs'
}
Check 'a click elsewhere closes it, and it stays small' {
	Open-Page; $size = (Get-Process memphis-quick).PrivateMemorySize64 / 1MB; "        $([math]::Round($size, 1)) MB"; Truly "$size MB" ($size -lt 10)
	[M]::Click(200, 200); Quick-Is $false
}
End-Shell
