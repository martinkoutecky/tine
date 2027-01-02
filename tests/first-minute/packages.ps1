# What somebody does who downloads Tine Next for Windows: packs the program TINE_BIN, installs it by its installer, starts it by its entry
# in the start menu, opens a folder, types a line, closes; installs once more over it while it runs, uninstalls; then the folder from the .zip;
# then without a window (/S).
# Says at the end what has stayed behind. PICTURES: a folder for what the screen showed. The exit code: how much was wrong.
# Buttons are pressed by their names, as a screen reader does it; letters come by real keys.
# Not seen here: what SmartScreen says of a file from the net, and a computer that lacks WebView2.
Add-Type -AssemblyName System.Windows.Forms, System.Drawing, UIAutomationClient, UIAutomationTypes
Add-Type @'
using System; using System.Collections.Generic; using System.Runtime.InteropServices; using System.Text;
public static class Win {
  delegate bool Each(IntPtr window, IntPtr none);
  [DllImport("user32")] static extern bool EnumWindows(Each each, IntPtr none);
  [DllImport("user32")] static extern bool EnumChildWindows(IntPtr window, Each each, IntPtr none);
  [DllImport("user32")] static extern bool IsWindowVisible(IntPtr window);
  [DllImport("user32")] static extern bool IsWindowEnabled(IntPtr window);
  [DllImport("user32")] static extern uint GetWindowThreadProcessId(IntPtr window, out uint process);
  [DllImport("user32", CharSet = CharSet.Unicode)] static extern int GetWindowText(IntPtr window, StringBuilder text, int room);
  [DllImport("user32", CharSet = CharSet.Unicode)] static extern int GetClassName(IntPtr window, StringBuilder name, int room);
  [DllImport("user32", CharSet = CharSet.Unicode)] static extern IntPtr SendMessageTimeout(IntPtr window, uint what, IntPtr one, StringBuilder text, uint how, uint ms, out IntPtr answer);
  [DllImport("user32")] static extern bool PostMessage(IntPtr window, uint what, IntPtr one, IntPtr two);
  [DllImport("user32")] public static extern bool SetForegroundWindow(IntPtr window);
  [DllImport("user32")] static extern void mouse_event(uint what, uint x, uint y, uint data, UIntPtr extra);
  public class One { public IntPtr Handle; public uint Process; public string Kind, Text; public bool Enabled, Visible; }
  static One Of(IntPtr window, bool isPart) {
    var text = new StringBuilder(1000); var kind = new StringBuilder(200); uint process; IntPtr answer;
    if (isPart) SendMessageTimeout(window, 13, (IntPtr)1000, text, 2, 1000, out answer); else GetWindowText(window, text, 1000);
    GetClassName(window, kind, 200); GetWindowThreadProcessId(window, out process);
    return new One { Handle = window, Process = process, Kind = kind.ToString(), Text = text.ToString(), Enabled = IsWindowEnabled(window), Visible = IsWindowVisible(window) };
  }
  public static One[] All() { var all = new List<One>(); EnumWindows((w, n) => { all.Add(Of(w, false)); return true; }, IntPtr.Zero); return all.ToArray(); }
  public static One[] Parts(IntPtr window) { var all = new List<One>(); EnumChildWindows(window, (w, n) => { all.Add(Of(w, true)); return true; }, IntPtr.Zero); return all.ToArray(); }
  [DllImport("user32")] static extern bool GetWindowRect(IntPtr window, int[] box);
  [DllImport("user32")] static extern bool SetCursorPos(int x, int y);
  [DllImport("user32")] static extern int GetDlgCtrlID(IntPtr button);
  // by the mouse; the other way where the system's own screen lies over everything
  public static void Press(One dialog, One button) {
    var box = new int[4]; GetWindowRect(button.Handle, box);
    SetForegroundWindow(dialog.Handle); System.Threading.Thread.Sleep(300); SetCursorPos((box[0] + box[2]) / 2, (box[1] + box[3]) / 2); Click();
  }
  public static void Tell(One dialog, One button) { PostMessage(dialog.Handle, 0x111, (IntPtr)GetDlgCtrlID(button.Handle), button.Handle); } // WM_COMMAND
  public static void Click() { mouse_event(2, 0, 0, 0, UIntPtr.Zero); mouse_event(4, 0, 0, 0, UIntPtr.Zero); }
}
'@
$ErrorActionPreference = 'Continue' # GitHub stops at the first thing that isn't there; here the rest is looked at all the same
if (-not $env:TINE_BIN) { throw 'TINE_BIN: the program' }
$program = (Resolve-Path $env:TINE_BIN).Path
$work = Join-Path ([IO.Path]::GetTempPath()) ('packages ' + [Guid]::NewGuid().ToString('N').Substring(0, 8))
$pictures = if ($env:PICTURES) { $env:PICTURES } else { Join-Path $work 'pictures' }
$graph = Join-Path $work "Pozn$([char]0xE1)mky"
$null = New-Item -ItemType Directory -Force $pictures, (Join-Path $graph 'pages'), (Join-Path $graph 'journals')
[IO.File]::WriteAllText((Join-Path $graph 'pages/Pine.md'), "- a pine`n")
$script:wrong = 0; $script:typed = @(); $script:shots = 0; $more = [char]0x2026
$UI = [Windows.Automation.AutomationElement]

function Right($what) { "right: $what" }
function Bad($what) { "WRONG: $what"; $script:wrong++ }
function Within($seconds, [scriptblock]$is) {
  for ($i = 0; $i -lt 2 * $seconds; $i++) { if (& $is) { return $true }; Start-Sleep -Milliseconds 500 }
  $false
}
function Picture($name) {
  $script:shots++
  try {
    $size = [Windows.Forms.Screen]::PrimaryScreen.Bounds.Size
    $image = New-Object Drawing.Bitmap $size.Width, $size.Height
    [Drawing.Graphics]::FromImage($image).CopyFromScreen(0, 0, 0, 0, $size)
    $image.Save((Join-Path $pictures ('package-{0:d2}-{1}.png' -f $script:shots, $name)))
  } catch { "no picture ${name}: $_" }
}
# the windows on the screen whose title is this
function Shown($title) {
  $all = $UI::RootElement.FindAll([Windows.Automation.TreeScope]::Children, [Windows.Automation.Condition]::TrueCondition)
  @($all | Where-Object { $_.Current.Name -like $title })
}
function Part($window, $name) {
  $named = New-Object Windows.Automation.PropertyCondition $UI::NameProperty, $name
  $window.FindFirst([Windows.Automation.TreeScope]::Descendants, $named)
}
function Push($part) {
  $how = $null
  if ($part.TryGetCurrentPattern([Windows.Automation.InvokePattern]::Pattern, [ref]$how)) { $how.Invoke() } else { $part.SetFocus(); [Windows.Forms.SendKeys]::SendWait(' ') }
}
# Tine's own window, not the installer's
function Tines { @(Shown '*Tine Next') }
# a button or field of Tine's window by its name; $null after 20 s
function Found($name, $seconds = 20) {
  for ($i = 0; $i -lt 2 * $seconds; $i++) {
    foreach ($window in Tines) { $part = Part $window $name; if ($part) { return $part } }
    Start-Sleep -Milliseconds 500
  }
}
# what stands in the way: the programs of ours and of the installer, and their windows, also those that nobody sees
function Says-All {
  Get-CimInstance Win32_Process | Where-Object Name -match '^(tine|uninst|Un_)' | ForEach-Object { "  runs: $($_.Name) $($_.ProcessId), started by $($_.ParentProcessId) at $($_.CreationDate)" }
  $ids = @(Get-Process | Where-Object ProcessName -match '^(tine|uninst|Un_)' | ForEach-Object Id)
  [Win]::All() | Where-Object { $_.Process -in $ids -and $_.Text } | ForEach-Object { "  window of $($_.Process): $($_.Kind) '$($_.Text)', seen: $($_.Visible), takes keys: $($_.Enabled)" }
  Get-Service seclogon, WinDefend -ErrorAction SilentlyContinue | ForEach-Object { "  $($_.Name): $($_.Status)" }
}
# goes through an installer's pages by the button that leads on, until its window is gone; a picture of each page. Its windows are
# Windows' old ones and are asked as such: a screen reader's way holds them up
function Dialogs($title) { [Win]::All() | Where-Object { $_.Visible -and $_.Text -like $title } }
function Through($title, $name, $without = @(), $limit = 120) {
  if (-not (Within 60 { Dialogs $title })) { Picture "$name-nothing"; Bad "$name`: no window '$title' after a minute"; return }
  $page = 0; $last = ''; $pressed = Get-Date; $told = $false
  for ($i = 0; $i -lt 2000; $i++) {
    if (((Get-Date) - $pressed).TotalSeconds -gt $limit) { break }
    $window = Dialogs $title | Where-Object Enabled | Select-Object -First 1
    if (-not (Dialogs $title)) { Right "$name`: went through its $page pages; it was gone $([int]((Get-Date) - $pressed).TotalSeconds) s after the last button"; return }
    $parts = if ($window) { [Win]::Parts($window.Handle) | Where-Object Visible }
    $now = "$($window.Handle) " + (($parts | ForEach-Object Text | Where-Object { $_ } | Select-Object -Unique) -join ' | ')
    $button = $null
    foreach ($b in 'OK', 'Next >', 'Install', 'Uninstall', 'Finish', 'Close') {
      if (-not $button) { $button = $parts | Where-Object { $_.Kind -eq 'Button' -and $_.Enabled -and $_.Text.Replace('&', '') -eq $b } | Select-Object -First 1 }
    }
    if ($button -and $now -ne $last) {
      $parts | Where-Object { $_.Kind -eq 'Button' -and $_.Text.Replace('&', '') -in $without } | ForEach-Object { "  unticked: $($_.Text)"; [Win]::Press($window, $_) }; Start-Sleep -Milliseconds 300
      $page++; $last = $now; $pressed = Get-Date; $told = $false; Picture "$name-$page"
      "$name, page $page`: $($now.Substring(0, [Math]::Min(500, $now.Length)))"; "  pressed: $($button.Text)"
      [Win]::Press($window, $button); $again = $true
    } elseif ($button -and $again -and ((Get-Date) - $pressed).TotalSeconds -gt 5) {
      $again = $false; '  the mouse did nothing, so it is told'; [Win]::Tell($window, $button)
    } elseif (-not $told -and ((Get-Date) - $pressed).TotalSeconds -gt 20) { $told = $true; "  20 s after that button, still: $now"; Says-All }
    Start-Sleep -Milliseconds 500
  }
  Picture "$name-stuck"; Bad "$name`: still there $limit s after the last button. Last seen: $now"; Says-All
  # away with it, or nothing after this says anything
  Dialogs $title | ForEach-Object { Stop-Process -Id $_.Process -Force -ErrorAction SilentlyContinue }; Start-Sleep 2
}
function Ours { @(Get-Process tine-next -ErrorAction SilentlyContinue) }
function Opened($what, $name) {
  $is = Within 60 { (Ours).Count -and (Ours | Where-Object MainWindowTitle) }
  Start-Sleep 10; Picture $name
  if ($is) { Right $what } else { Bad "$what`: no window after a minute" }
}
function Closes($what) {
  Ours | Where-Object MainWindowTitle | ForEach-Object { $null = $_.CloseMainWindow() }
  if (Within 20 { -not (Ours).Count }) { Right "$what`: closed, and it has ended" } else { Picture 'still-runs'; Bad "$what`: still runs 20 s after it was closed"; Ours | Stop-Process -Force }
}
# the first window of all asks which folder; whichever start comes to it first answers
function Opens-Graph {
  if (-not (Found "Open an existing graph$more" 5)) { return }
  $null = [Win]::SetForegroundWindow([IntPtr](Tines | Select-Object -First 1).Current.NativeWindowHandle)
  foreach ($try in 1..3) { if (-not $field) { $open = Found "Open an existing graph$more"; if ($open) { Push $open }; $field = Found 'Folder path' 5 } }
  if (-not $field) { Picture 'no-field'; Bad 'no field for the folder'; return }
  $field.SetFocus(); Start-Sleep 1; [Windows.Forms.SendKeys]::SendWait(($graph -replace '[+^%~(){}\[\]]', '{$0}')); Start-Sleep 1; Picture 'folder'
  $yes = Found 'Open graph'
  if ($yes) { Push $yes } else { Bad 'no button that says yes' }
  Start-Sleep 8; Picture 'graph-open'
}
function Types($words, $name) {
  Opens-Graph
  $window = Tines | Select-Object -First 1
  if (-not $window) { Bad "$name`: no window to type in"; return }
  $null = [Win]::SetForegroundWindow([IntPtr]$window.Current.NativeWindowHandle); Start-Sleep 1
  $at = $window.Current.BoundingRectangle
  [Windows.Forms.Cursor]::Position = New-Object Drawing.Point ([int]($at.X + $at.Width / 2)), ([int]($at.Y + $at.Height * 0.7))
  [Win]::Click(); Start-Sleep 1
  [Windows.Forms.SendKeys]::SendWait($words)
  $is = Within 15 { Stands $words }
  Picture $name
  if ($is) { $script:typed += $words; Right "$name`: what was typed is in the file" } else { Bad "$name`: what was typed is not in the file" }
}
function Stands($words) { [bool](Get-ChildItem (Join-Path $graph 'journals') -Filter *.md | Where-Object { [IO.File]::ReadAllText($_.FullName).Contains($words) }) }
# whether all that had reached the file is in it
function Still-There { -not @($script:typed | Where-Object { -not (Stands $_) }).Count }
# everything of his own where a program could leave something
function Places {
  foreach ($folder in $env:APPDATA, $env:LOCALAPPDATA, "$env:LOCALAPPDATA\Programs", "$env:APPDATA\Microsoft\Windows\Start Menu\Programs", $env:USERPROFILE, [Environment]::GetFolderPath('Desktop')) {
    Get-ChildItem -Force $folder -ErrorAction SilentlyContinue | ForEach-Object FullName
  }
  foreach ($key in 'HKCU:\Software', 'HKCU:\Software\Classes', 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall', 'HKLM:\Software', 'HKLM:\Software\Microsoft\Windows\CurrentVersion\Uninstall') {
    Get-ChildItem $key -ErrorAction SilentlyContinue | ForEach-Object Name
  }
}
function New-Places($when) { "$when, new since the beginning:"; Places | Where-Object { $_ -notin $before } | Select-Object -Unique | ForEach-Object { "  $_" } }

node (Join-Path $PSScriptRoot '../../tools/package/package.ts') $program ((rustc -vV) -match '^host: ').Substring(6)
if ($LASTEXITCODE) { Bad 'packing'; exit $script:wrong }
$packages = Join-Path (Split-Path $program) 'packages'
$setup = (Get-ChildItem $packages -Filter '*-setup.exe').FullName; $zip = (Get-ChildItem $packages -Filter '*.zip').FullName
Get-ChildItem $packages -File | ForEach-Object { "$($_.Name): $([Math]::Round($_.Length / 1MB, 1)) MB" }
$before = @(Places)
$entry = Join-Path $env:APPDATA 'Microsoft\Windows\Start Menu\Programs\Tine Next.lnk'
$uninstall = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\Tine Next'

# First somebody who is no administrator: whoever uses GitHub's computers is one with all rights, for whom the installer starts programs
# in another way. He has a home of his own, which goes with the computer.
if ($env:GITHUB_ACTIONS) {
  $word = "Aa1-$([Guid]::NewGuid().ToString('N').Substring(0, 9))" # above 14 `net` asks back
  $null = net user ordinary $word /add
  $who = New-Object Management.Automation.PSCredential 'ordinary', (ConvertTo-SecureString $word -AsPlainText -Force)
  $his = Join-Path $env:PUBLIC 'setup.exe'; Copy-Item $setup $his
  Start-Process $his -Credential $who -LoadUserProfile -WorkingDirectory $env:PUBLIC
  Through '*Tine Next*Setup*' 'ordinary'
  Opened 'for one who is no administrator: installed, and the installer starts Tine Next at its end' 'ordinary-start'
  Says-All
  Closes 'his Tine'
}

Start-Process $setup
Through '*Tine Next*Setup*' 'install'
Opened 'the installer starts Tine Next at its end' 'first-start'
if (Test-Path $entry) { Right 'it stands in the start menu' } else { Bad 'nothing in the start menu' }
Get-ItemProperty $uninstall | Select-Object DisplayName, DisplayVersion, Publisher, InstallLocation, UninstallString, EstimatedSize | Format-List
Types 'First1 line' 'typed'
Closes 'the first time'

Start-Process explorer.exe "`"$entry`"" # what a click on the entry does
Opened 'started by its entry in the start menu' 'by-entry'
Types 'Second2 line' 'typed-again'
Closes 'the second time'

# once more over it, with Tine open and a line just typed: it asks, and Tine closes by itself
Start-Process explorer.exe "`"$entry`""
Opened 'started, to install over it' 'open-while-installing'
Types 'Third3 line' 'typed-before-the-second'
Says-All
[Windows.Forms.SendKeys]::SendWait(' Last3')
Start-Process $setup
Through '*Tine Next*Setup*' 'install-again'
Opened 'installed once more over it, it starts' 'after-the-second'
if ($script:typed -contains 'Third3 line') { $script:typed += 'Last3' }
if (Still-There) { Right 'all lines are still there, also what was typed just before' } else { Bad 'a line is gone' }
Closes 'the third time'
New-Places 'installed'

$how = if (Test-Path $uninstall) { (Get-ItemProperty $uninstall).UninstallString.Trim('"') } else { "$env:LOCALAPPDATA\Tine Next\uninstall.exe" }
if (Test-Path $how) { Start-Process $how; Through '*Tine Next*Uninstall*' 'uninstall' }
$null = Within 20 { -not (Test-Path (Split-Path $how)) }
if (Test-Path (Split-Path $how)) { Bad "its folder is still there:"; Says-All; Get-ChildItem -Recurse (Split-Path $how) | ForEach-Object FullName } else { Right 'its folder is gone' }
if ((Test-Path $entry) -or (Test-Path $uninstall)) { Bad 'its entry is still there' } else { Right 'its entries are gone' }
if (Still-There) { Right 'the notes are still there' } else { Bad 'notes are gone' }
New-Places 'uninstalled'
Picture 'uninstalled'

Expand-Archive $zip (Join-Path $work 'unpacked')
Start-Process explorer.exe "`"$(Join-Path $work 'unpacked\Tine Next\tine-next.exe')`""
Opened 'from the .zip it starts as it is' 'from-the-zip'
Closes 'from the .zip'

# as administrators do it, without a window
$silent = Start-Process $setup '/S' -PassThru -Wait
if ($silent.ExitCode -eq 0 -and (Test-Path $entry) -and (Test-Path $uninstall) -and -not (Ours).Count) { Right 'installed with /S: there, and not started' } else { Picture 'silent'; Bad "installed with /S: ended with $($silent.ExitCode), running: $((Ours).Count)" }
if (Test-Path $uninstall) {
  $how = (Get-ItemProperty $uninstall).UninstallString.Trim('"')
  Start-Process $how '/S'
  if (Within 30 { -not (Test-Path (Split-Path $how)) -and -not (Test-Path $entry) -and -not (Test-Path $uninstall) }) { Right 'uninstalled with /S' } else { Bad 'uninstalled with /S: something is still there' }
}
exit $script:wrong
