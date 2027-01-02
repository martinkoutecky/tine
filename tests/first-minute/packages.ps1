# What somebody does who downloads Tine Next for Windows: packs the program TINE_BIN, installs it by its installer, starts it by its entry
# in the start menu, opens a folder, types a line, closes; installs once more over it, starts, uninstalls; then the folder from the .zip;
# then without a window (/S).
# Says at the end what has stayed behind. PICTURES: a folder for what the screen showed. The exit code: how much was wrong.
# Buttons are pressed by their names, as a screen reader does it; letters come by real keys.
# Not seen here: what SmartScreen says of a file from the net, and a computer that lacks WebView2.
Add-Type -AssemblyName System.Windows.Forms, System.Drawing, UIAutomationClient, UIAutomationTypes
Add-Type -Namespace Hand -Name Mouse -MemberDefinition @'
[DllImport("user32")] public static extern void mouse_event(uint what, uint x, uint y, uint data, System.UIntPtr extra);
[DllImport("user32")] public static extern bool PostMessage(System.IntPtr window, uint what, System.IntPtr one, System.IntPtr two);
'@
$ErrorActionPreference = 'Continue' # GitHub stops at the first thing that isn't there; here the rest is looked at all the same
if (-not $env:TINE_BIN) { throw 'TINE_BIN: the program' }
$program = (Resolve-Path $env:TINE_BIN).Path
$work = Join-Path ([IO.Path]::GetTempPath()) ('packages ' + [Guid]::NewGuid().ToString('N').Substring(0, 8))
$pictures = if ($env:PICTURES) { $env:PICTURES } else { Join-Path $work 'pictures' }
$graph = Join-Path $work "Pozn$([char]0xE1)mky"
$null = New-Item -ItemType Directory -Force $pictures, (Join-Path $graph 'pages'), (Join-Path $graph 'journals')
[IO.File]::WriteAllText((Join-Path $graph 'pages/Pine.md'), "- a pine`n")
$script:wrong = 0; $script:shots = 0; $more = [char]0x2026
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
# a button or field of Tine's window by its name; $null after 20 s
function Found($name) {
  for ($i = 0; $i -lt 40; $i++) {
    foreach ($window in Shown '*Tine Next*') { $part = Part $window $name; if ($part) { return $part } }
    Start-Sleep -Milliseconds 500
  }
}
# goes through an installer's pages by the button that leads on, until its window is gone; a picture of each page
function Through($title, $name) {
  if (-not (Within 60 { (Shown $title).Count })) { Picture "$name-nothing"; Bad "$name`: no window '$title' after a minute"; return }
  $page = 0; $last = ''
  for ($i = 0; $i -lt 240; $i++) {
    $window = (Shown $title)[0]
    if (-not $window) { Right "$name`: went through its $page pages"; return }
    try {
      $parts = @($window.FindAll([Windows.Automation.TreeScope]::Descendants, [Windows.Automation.Condition]::TrueCondition))
      $now = ($parts | ForEach-Object { $_.Current.Name } | Where-Object { $_ } | Select-Object -Unique) -join ' | '
      # an installer's buttons are Windows' old ones, of which a screen reader is told the class and the name only
      $buttons = $parts | Where-Object { $_.Current.ClassName -eq 'Button' -and $_.Current.IsEnabled }
      $button = $null
      foreach ($b in 'Next >', 'Install', 'Uninstall', 'Finish', 'Close', 'OK') { if (-not $button) { $button = $buttons | Where-Object { $_.Current.Name.Replace('&', '') -eq $b } | Select-Object -First 1 } }
      if ($button -and $now -ne $last) {
        $page++; $last = $now; Picture "$name-$page"
        "$name, page $page`: $($now.Substring(0, [Math]::Min(500, $now.Length)))"; "  pressed: $($button.Current.Name)"
        $null = [Hand.Mouse]::PostMessage([IntPtr]$button.Current.NativeWindowHandle, 0xF5, [IntPtr]::Zero, [IntPtr]::Zero) # BM_CLICK
      }
    } catch { "  ($_)" } # the page went away meanwhile
    Start-Sleep -Milliseconds 500
  }
  Picture "$name-stuck"; Bad "$name`: still there after two minutes. Last seen: $now"; $parts | ForEach-Object { "  $($_.Current.ClassName) '$($_.Current.Name)'" }
}
function Ours { @(Get-Process tine-next -ErrorAction SilentlyContinue) }
function Opened($what, $name) {
  $is = Within 60 { (Ours).Count -and (Ours | Where-Object MainWindowTitle) }
  Start-Sleep 10; Picture $name
  if ($is) { Right $what } else { Bad "$what`: no window after a minute" }
}
function Closes($what) {
  $null = (Ours | Where-Object MainWindowTitle).CloseMainWindow()
  if (Within 20 { -not (Ours).Count }) { Right "$what`: closed, and it has ended" } else { Picture 'still-runs'; Bad "$what`: still runs 20 s after it was closed"; Ours | Stop-Process -Force }
}
function Types($words, $name) {
  $window = (Shown '*Tine Next*')[0]
  if (-not $window) { Bad "$name`: no window to type in"; return }
  $window.SetFocus(); Start-Sleep 1
  $at = $window.Current.BoundingRectangle
  [Windows.Forms.Cursor]::Position = New-Object Drawing.Point ([int]($at.X + $at.Width / 2)), ([int]($at.Y + $at.Height * 0.7))
  [Hand.Mouse]::mouse_event(2, 0, 0, 0, [UIntPtr]::Zero); [Hand.Mouse]::mouse_event(4, 0, 0, 0, [UIntPtr]::Zero); Start-Sleep 1
  [Windows.Forms.SendKeys]::SendWait($words)
  $is = Within 15 { Stands $words }
  Picture $name
  if ($is) { Right "$name`: what was typed is in the file" } else { Bad "$name`: what was typed is not in the file" }
}
function Stands($words) { [bool](Get-ChildItem (Join-Path $graph 'journals') -Filter *.md | Where-Object { [IO.File]::ReadAllText($_.FullName).Contains($words) }) }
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

Start-Process $setup
Through '*Tine Next*Setup*' 'install'
Opened 'the installer starts Tine Next at its end' 'first-start'
if (Test-Path $entry) { Right 'it stands in the start menu' } else { Bad 'nothing in the start menu' }
Get-ItemProperty $uninstall | Select-Object DisplayName, DisplayVersion, Publisher, InstallLocation, UninstallString, EstimatedSize | Format-List
$open = Found "Open an existing graph$more"
if ($open) {
  Push $open
  $field = Found 'Folder path'
  if ($field) { $field.SetFocus(); Set-Clipboard $graph; [Windows.Forms.SendKeys]::SendWait('^a^v'); Start-Sleep 1; Picture 'folder'; $yes = Found 'Open graph'; if ($yes) { Push $yes } }
  Start-Sleep 8; Picture 'graph-open'
} else { Bad 'the first window has no button that opens a graph' }
Types 'First1 line' 'typed'
Closes 'the first time'

Start-Process explorer.exe "`"$entry`"" # what a click on the entry does
Opened 'started by its entry in the start menu' 'by-entry'
Types 'Second2 line' 'typed-again'
Closes 'the second time'

Start-Process $setup
Through '*Tine Next*Setup*' 'install-again'
Opened 'installed once more over it, it starts' 'after-the-second'
if ((Stands 'First1 line') -and (Stands 'Second2 line')) { Right 'both lines are still there' } else { Bad 'a line is gone' }
Types 'Third3 line' 'typed-after-the-second'
Closes 'the third time'
New-Places 'installed'

$how = if (Test-Path $uninstall) { (Get-ItemProperty $uninstall).UninstallString.Trim('"') } else { "$env:LOCALAPPDATA\Tine Next\uninstall.exe" }
if (Test-Path $how) { Start-Process $how; Through '*Tine Next*Uninstall*' 'uninstall' }
$null = Within 20 { -not (Test-Path (Split-Path $how)) }
if (Test-Path (Split-Path $how)) { Bad "its folder is still there:"; Get-ChildItem -Recurse (Split-Path $how) | ForEach-Object FullName } else { Right 'its folder is gone' }
if ((Test-Path $entry) -or (Test-Path $uninstall)) { Bad 'its entry is still there' } else { Right 'its entries are gone' }
if ((Stands 'First1 line') -and (Stands 'Third3 line')) { Right 'the notes are still there' } else { Bad 'notes are gone' }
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
