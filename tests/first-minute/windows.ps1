# The first minute on real Windows, by real keys: TINE_BIN is the program, PICTURES a folder for what the screen showed. The file
# on the disk is the proof. The exit code: how much was wrong. Nobody may touch keys or mouse meanwhile.
Add-Type -AssemblyName System.Windows.Forms, System.Drawing
Add-Type @'
using System; using System.Collections.Generic; using System.Runtime.InteropServices;
public static class Win {
  delegate bool Each(IntPtr window, IntPtr none);
  [DllImport("user32")] static extern bool EnumWindows(Each each, IntPtr none);
  [DllImport("user32")] static extern bool IsWindowVisible(IntPtr window);
  [DllImport("user32", CharSet = CharSet.Unicode)] static extern int GetWindowText(IntPtr window, System.Text.StringBuilder text, int room);
  [DllImport("user32")] static extern uint GetWindowThreadProcessId(IntPtr window, out uint process);
  [DllImport("user32")] public static extern bool SetWindowPos(IntPtr window, IntPtr after, int x, int y, int wide, int high, uint how);
  [DllImport("user32")] public static extern bool SetForegroundWindow(IntPtr window);
  [DllImport("user32")] public static extern IntPtr GetForegroundWindow();
  [DllImport("user32")] static extern bool SetCursorPos(int x, int y);
  [DllImport("user32")] static extern void mouse_event(uint what, uint x, uint y, uint data, UIntPtr extra);
  public static string Title(IntPtr window) { var text = new System.Text.StringBuilder(200); GetWindowText(window, text, 200); return text.ToString(); }
  // what nobody sees has no title: tao keeps such a window for its messages and calls it visible
  public static IntPtr[] Of(int process) {
    var found = new List<IntPtr>();
    EnumWindows((window, none) => { uint its; GetWindowThreadProcessId(window, out its); if (its == process && IsWindowVisible(window) && Title(window) != "") found.Add(window); return true; }, IntPtr.Zero);
    return found.ToArray();
  }
  [StructLayout(LayoutKind.Sequential)] public struct Hands { public int size; public uint flags; public IntPtr active, focus, capture, menu, move, caret; public int left, top, right, bottom; }
  [DllImport("user32")] static extern bool GetGUIThreadInfo(uint thread, ref Hands hands);
  [DllImport("user32", CharSet = CharSet.Unicode)] static extern int GetClassName(IntPtr window, System.Text.StringBuilder name, int room);
  static string Kind(IntPtr window) { var name = new System.Text.StringBuilder(200); GetClassName(window, name, 200); return name.ToString(); }
  // who is in front, and which of its parts has the keyboard
  public static string Front() {
    IntPtr front = GetForegroundWindow(); uint its; uint thread = GetWindowThreadProcessId(front, out its);
    var hands = new Hands(); hands.size = Marshal.SizeOf(hands); GetGUIThreadInfo(0, ref hands);
    return "in front " + front + " '" + Title(front) + "' of process " + its + ", flags " + hands.flags + " (4: in a menu), active " + hands.active + ", the keyboard at " + hands.focus + " '" + Kind(hands.focus) + "'";
  }
  [DllImport("user32")] static extern void keybd_event(byte key, byte scan, uint how, UIntPtr extra);
  // as a hand does it: SendKeys lets go in the same moment, when the window that the key opens is not there yet
  public static void Held(byte with, byte key) {
    keybd_event(with, 0, 0, UIntPtr.Zero); System.Threading.Thread.Sleep(80); keybd_event(key, 0, 0, UIntPtr.Zero); System.Threading.Thread.Sleep(80);
    keybd_event(key, 0, 2, UIntPtr.Zero); System.Threading.Thread.Sleep(600); keybd_event(with, 0, 2, UIntPtr.Zero);
  }
  public static void Click(int x, int y) { SetCursorPos(x, y); mouse_event(2, 0, 0, 0, UIntPtr.Zero); mouse_event(4, 0, 0, 0, UIntPtr.Zero); }
}
'@
if (-not $env:TINE_BIN) { throw 'TINE_BIN: the program' }
$program = (Resolve-Path $env:TINE_BIN).Path
$work = Join-Path ([IO.Path]::GetTempPath()) ('first minute ' + [Guid]::NewGuid().ToString('N').Substring(0, 8))
$pictures = if ($env:PICTURES) { $env:PICTURES } else { Join-Path $work 'pictures' }
$null = New-Item -ItemType Directory -Force $work, $pictures
# a space and a letter beyond ASCII, as in many a user's path; a page with one block, so that low in the window is below the last
$graph = Join-Path $work "Pozn$([char]0xE1)mky"
Copy-Item -Recurse (Join-Path $PSScriptRoot '../../fixtures/graphs/notebook') $graph
$file = Join-Path $graph 'pages/First minute.md'
[IO.File]::WriteAllText($file, "- first`n")
Remove-Item (Join-Path $graph 'logseq/custom.css') # with it Tine asks about his styles when it is started twice in a row
$script:wrong = 0; $script:shots = 0; $began = Get-Date

function Text { try { [IO.File]::ReadAllText($file) } catch { "($_)" } }
function Keys($keys) { [Windows.Forms.SendKeys]::SendWait($keys); Start-Sleep -Milliseconds 400 }
function Picture($name) {
  $script:shots++
  try {
    $size = [Windows.Forms.Screen]::PrimaryScreen.Bounds.Size
    $image = New-Object Drawing.Bitmap $size.Width, $size.Height
    [Drawing.Graphics]::FromImage($image).CopyFromScreen(0, 0, 0, 0, $size)
    $image.Save((Join-Path $pictures ('{0:d2}-{1}.png' -f $script:shots, $name)))
  } catch { "no picture ${name}: $_" }
}
function Titles { ([Win]::Of($script:tine.Id) | ForEach-Object { "'$([Win]::Title($_))'" }) -join ', ' }
function Right($what) { "right: $what" }
function Bad($what) { "WRONG: $what"; 'the file:'; Text; $script:wrong++ }
function Within($seconds, [scriptblock]$is) {
  for ($i = 0; $i -lt 2 * $seconds; $i++) { if (& $is) { return $true }; Start-Sleep -Milliseconds 500 }
  $false
}
# this line has to stand in the file within 15 s
function Stands($what, $name, $line) {
  $found = Within 15 { (Text).Split("`n").TrimEnd("`r") -ccontains $line }
  Picture $name
  if ($found) { Right $what } else { Bad "$what. Wanted: $line" }
}
function Windows($many, $what, $name) {
  $found = Within 20 { [Win]::Of($script:tine.Id).Count -eq $many }
  Start-Sleep 2; Picture $name
  if ($found) { Right $what } else { Bad "$what. Windows: $(Titles)" }
}
# keys or mouse have closed one window, so that so many are left. If not: does it hear the same once more, after a click into it?
# `$known`: that it needs the click is known and not counted.
function Closes($many, $what, $name, [scriptblock]$does, $known = $false) {
  $before = "$([Win]::Front()); all: $([Win]::Of($script:tine.Id))"
  & $does
  if (Within 20 { [Win]::Of($script:tine.Id).Count -eq $many }) { Picture $name; Right $what; return }
  Picture $name; if ($known) { "known: not at once: $what" } else { Bad "$what. Windows: $(Titles)" }
  "before: $before"; "now: $([Win]::Front())"
  [Win]::Click(450, 440); Start-Sleep 1; "after a click: $([Win]::Front())"
  & $does
  if (Within 20 { [Win]::Of($script:tine.Id).Count -eq $many }) { Right "$what, after that click" } else { Bad "$what, after that click neither" }
}
function Start-Tine($arguments, $name, $clicks = $true) {
  $how = @{ FilePath = $program; PassThru = $true }
  if ($arguments) { $how.ArgumentList = $arguments }
  $script:tine = Start-Process @how
  $null = $script:tine.Handle # without it the exit code is not kept
  $opened = Within 60 { [Win]::Of($script:tine.Id).Count -eq 1 }
  Start-Sleep 15 # a click before the page is drawn goes nowhere, and the first start of all is slow
  if (-not $opened) { Picture $name; Bad "$name`: not one window after a minute: $(Titles)"; return }
  $window = [Win]::Of($script:tine.Id)[0]
  $null = [Win]::SetWindowPos($window, [IntPtr]::Zero, 10, 10, 1000, 640, 0x40)
  $null = [Win]::SetForegroundWindow($window)
  Start-Sleep 1; if ($clicks) { [Win]::Click(450, 440); Start-Sleep 1 }
  Picture $name
  if ([Win]::GetForegroundWindow() -eq $window) { Right "$name`: its window is in front" } else { Bad "$name`: another window is in front" }
}
function Ended($what, $name) {
  if ($script:tine.WaitForExit(20000)) {
    if ($script:tine.ExitCode -eq 0) { Right "$what`: it has ended" } else { Bad "$what`: it ended with $($script:tine.ExitCode)" }
  } else { Picture $name; Bad "$what`: it still runs after 20 s"; $script:tine.Kill() }
}

Start-Tine "open `"$graph`" --page `"First minute`"" 'start'
Keys 'One "two" three3'
Stands 'typed letters reach the file' 'typed' '- One "two" three3'
Keys '^+{LEFT}'; Keys '^b'
Stands 'Ctrl+B makes the selected word bold' 'bold' '- One "two" **three3**'
Keys '^z'
Stands 'Ctrl+Z takes it back' 'undone' '- One "two" three3'
Keys '{END}'; Keys '{ENTER}'
Set-Clipboard "Pasted $([char]0xFC)"
Keys '^v'
Stands 'Ctrl+V pastes' 'pasted' "- Pasted $([char]0xFC)"
Keys '{ENTER}'
Set-Clipboard 'Plain2 words'
Keys '^+v'
Stands 'Ctrl+Shift+V pastes: here the program asks for it, as from a menu' 'pasted-plain' '- Plain2 words'
Keys '{ENTER}'; Keys 'Cut3 me'
Stands 'a block to cut' 'to-cut' '- Cut3 me'
Keys '{ESC}'; Keys '^x'
if (Within 15 { (Text) -cnotmatch 'Cut3 me' }) { Right 'Ctrl+X takes the block away' } else { Bad 'Ctrl+X has taken nothing away' }
Picture 'cut'
if ((Get-Clipboard -Raw) -cmatch 'Cut3 me') { Right 'and the clipboard has it' } else { Bad "the clipboard has: $(Get-Clipboard -Raw)" }
Keys '^z'
Stands 'Ctrl+Z brings it back' 'cut-undone' '- Cut3 me'

$paper = Join-Path $work 'page.pdf'
Keys '^p'; Start-Sleep 1; Keys '{ENTER}'; Start-Sleep 4; Picture 'pdf-box'
Set-Clipboard ($paper -replace '\.pdf$'); Keys '^v'; Keys '{ENTER}' # the system adds the ending; typed, a letter was lost once
if (Within 30 { (Test-Path $paper) -and (Get-Item $paper).Length -gt 1000 }) { Right 'a page is saved as a PDF' } else { Bad 'no PDF is written' }
Start-Sleep 1; Picture 'pdf-saved'
Keys '^p'; Start-Sleep 1; Keys '+{TAB}'; Keys '{ENTER}'; Start-Sleep 8; Picture 'print-window'
if ((Test-Path $paper) -and [Win]::Of($script:tine.Id).Count -eq 2) { Right 'the window for printing stays until he answers' } else { Bad "no window for printing. Windows: $(Titles)" }
Keys '{ESC}'
Windows 1 'Escape closes it' 'print-left'
$null = [Win]::SetForegroundWindow([Win]::Of($script:tine.Id)[0]); [Win]::Click(450, 440); Start-Sleep 1

[Win]::Held(0x11, 0x4E) # Ctrl+N
Windows 2 'Ctrl+N opens a second window' 'second-window'
Closes 1 'Alt+F4 closes one of them' 'one-window' { Keys '%{F4}' }
$second = Start-Process $program "open `"$graph`"" -PassThru
Windows 2 'started once more, it opens a window in the Tine that runs' 'started-twice'
if ($second.WaitForExit(5000)) { Right 'the second start has ended' } else { Bad 'the second start still runs'; $second.Kill() }
Start-Sleep 5
$top = [Win]::Of($script:tine.Id)[0]
$null = [Win]::SetWindowPos($top, [IntPtr]::Zero, 10, 10, 1000, 640, 0x40); $null = [Win]::SetForegroundWindow($top); Start-Sleep 1
Closes 1 'the cross of the window closes it too' 'one-again' { [Win]::Click(979, 25) }

$null = [Win]::SetForegroundWindow([Win]::Of($script:tine.Id)[0])
[Win]::Click(450, 440); Start-Sleep 1
[Windows.Forms.SendKeys]::SendWait('Last1 words%{F4}')
Ended 'Alt+F4 on the last window' 'closed'
if ((Text) -cmatch 'Last1 words') { Right 'what was typed just before is in the file' } else { Bad 'what was typed just before is lost' }

Start-Tine "open `"$graph`" --page `"First minute`"" 'again'
Get-CimInstance Win32_Process -Filter "Name='msedgewebview2.exe'" | Where-Object CommandLine -match '--type=renderer' | ForEach-Object { Stop-Process -Id $_.ProcessId -Force }
Start-Sleep 8; Picture 'page-died'; [Win]::Click(450, 440); Start-Sleep 1; Keys '{ENTER}'; Keys 'Alive1'
Stands 'a page whose process has died comes back' 'page-again' '- Alive1'
[Windows.Forms.SendKeys]::SendWait('Last2 words^q')
Ended 'Ctrl+Q' 'quit'
if ((Text) -cmatch 'Last1 words' -and (Text) -cmatch 'Last2 words') { Right 'the words of both times are in the file' } else { Bad 'words are lost' }

Add-Content -Encoding ascii (Join-Path $env:LOCALAPPDATA 'net.tine.next\settings.jsonl') '{"CaptureKey": "Ctrl+Alt+N"}'
Start-Tine $null 'without-a-name' $false # its page has to have the keys by itself
$null = [Win]::SetWindowPos([Win]::Of($script:tine.Id)[0], [IntPtr]::Zero, 10, 10, 1000, 330, 0x40); Start-Sleep 1; Picture 'low' # both halves scroll: their bars
[Win]::Click(1017, 600); Start-Sleep 1; Keys '^%n' # another program is in front
Windows 2 'the key for a capture opens its box from any program' 'capture'
Keys '{ESC}'; Windows 1 'Escape closes the box' 'capture-left'
# a Tine of another account's folder wants the same key
$first = $script:tine; $account = $env:LOCALAPPDATA; $env:LOCALAPPDATA = Join-Path $work 'account'
$null = New-Item -ItemType Directory -Force (Join-Path $env:LOCALAPPDATA 'net.tine.next'); Copy-Item -Recurse $graph (Join-Path $work 'other')
Add-Content -Encoding ascii (Join-Path $env:LOCALAPPDATA 'net.tine.next\settings.jsonl') '{"CaptureKey": "Ctrl+Alt+N"}'
$script:tine = Start-Process $program "open `"$(Join-Path $work 'other')`"" -PassThru -RedirectStandardError (Join-Path $work 'said.txt'); $null = $script:tine.Handle
Windows 1 'a second Tine for another account' 'second-account'; Start-Sleep 10
$null = [Win]::SetForegroundWindow([Win]::Of($script:tine.Id)[0]); Start-Sleep 1; Keys '^,'; Start-Sleep 2; Keys 'capture'; Start-Sleep 2; Picture 'key-is-taken'
if ((Get-Content -Raw (Join-Path $work 'said.txt')) -match 'no key for captures') { Right 'a key that another program holds is not taken for ours' } else { Bad 'it says nothing of a key that another program holds' }
$script:tine.Kill(); $script:tine = $first; $env:LOCALAPPDATA = $account
$null = [Win]::SetForegroundWindow([Win]::Of($script:tine.Id)[0]); [Win]::Click(450, 200); Start-Sleep 1
Keys '%{F4}'
Ended 'started without a name, and closed' 'closed-again'
'the file at the end:'; Text
'what else lies in the graph:'; Get-ChildItem -Recurse -File $graph | Where-Object LastWriteTime -gt $began | ForEach-Object { $_.FullName.Substring($graph.Length) }
exit $script:wrong
