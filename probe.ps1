$ErrorActionPreference = 'Continue'
$dir = '\\wsl.localhost\Ubuntu\home\probe\graph'; $page = "$dir\page.md"; $tmp = "$dir\page.md.tmp"
Add-Type -TypeDefinition @'
using System; using System.Runtime.InteropServices; using Microsoft.Win32.SafeHandles;
public static class K {
  [DllImport("kernel32.dll", SetLastError=true, CharSet=CharSet.Unicode)] public static extern bool MoveFileExW(string a, string b, uint f);
  [DllImport("kernel32.dll", SetLastError=true, CharSet=CharSet.Unicode)] public static extern SafeFileHandle CreateFileW(string p, uint a, uint s, IntPtr x, uint c, uint f, IntPtr t);
  [DllImport("kernel32.dll", SetLastError=true)] public static extern bool GetFileInformationByHandleEx(SafeFileHandle h, int c, byte[] b, uint n);
  [DllImport("kernel32.dll", SetLastError=true)] public static extern bool GetFileInformationByHandle(SafeFileHandle h, byte[] b);
  [DllImport("kernel32.dll", SetLastError=true)] public static extern bool ReadFile(SafeFileHandle h, byte[] b, uint n, out uint got, IntPtr o);
  static string Err() { return "err" + Marshal.GetLastWin32Error(); }
  public static string Look(SafeFileHandle h) {
    if (h.IsInvalid) return "open failed";
    var b = new byte[40]; string s;
    s = GetFileInformationByHandleEx(h, 0, b, 40) ? "creation=" + BitConverter.ToInt64(b,0) + " write=" + BitConverter.ToInt64(b,16) + " change=" + BitConverter.ToInt64(b,24) : "basic " + Err();
    var o = new byte[52];
    s += GetFileInformationByHandle(h, o) ? " volume=" + BitConverter.ToUInt32(o,28) + " links=" + BitConverter.ToUInt32(o,40) + " index=" + (((ulong)BitConverter.ToUInt32(o,44) << 32) | BitConverter.ToUInt32(o,48)) : " older " + Err();
    var d = new byte[24];
    s += GetFileInformationByHandleEx(h, 1, d, 24) ? " stdlinks=" + BitConverter.ToUInt32(d,16) + " deletepending=" + d[20] : " standard " + Err();
    var id = new byte[24]; s += GetFileInformationByHandleEx(h, 18, id, 24) ? " id=" + BitConverter.ToString(id) : " id " + Err();
    return s; }
  public static SafeFileHandle Read(string p) { return CreateFileW(p, 0x80000000, 7, IntPtr.Zero, 3, 0, IntPtr.Zero); }
  public static SafeFileHandle Attr(string p) { return CreateFileW(p, 0x80, 7, IntPtr.Zero, 3, 0x02000000, IntPtr.Zero); }
  public static string Bytes(SafeFileHandle h) { var b = new byte[100]; uint n; return ReadFile(h, b, 100, out n, IntPtr.Zero) ? System.Text.Encoding.ASCII.GetString(b, 0, (int)n).Trim() : Err(); }
}
'@
function Linux($c) { wsl -d Ubuntu -u root -- sh -c $c }
function Stat($l) { "  linux $l " + (Linux "stat -c 'inode=%i links=%h ctime=%.Z mtime=%.Y' /home/probe/graph/page.md") }
function ByPath($l) { $h = [K]::Attr($page); "  $l path:   $([K]::Look($h))"; $h.Dispose() }
function Save($n) { [IO.File]::WriteAllText($tmp, "- mine $n`n"); $null = [K]::MoveFileExW($tmp, $page, 9) }
# Another file of the same size and modification time is renamed over the page, all on the Linux side.
function Replace($n) { Linux "cd /home/probe/graph && printf -- '- them $n\n' > in && touch -r page.md in && mv in page.md" }
[IO.File]::WriteAllText($page, "- old`n")

$in = "$dir\in"
function Bring($n) { [IO.File]::WriteAllText($in, "- them $n`n"); [IO.File]::SetLastWriteTimeUtc($in, [IO.File]::GetLastWriteTimeUtc($page)); Linux 'mv -f /home/probe/graph/in /home/probe/graph/page.md' }
function OtherRead { $o = [K]::Read($page); "  other handle, h open:  $([K]::Look($o))"; "  other handle reads: $([K]::Bytes($o))"; $o }
[IO.File]::WriteAllText($page, "- old`n")
foreach ($first in $false, $true) { foreach ($who in 'nobody','attributes','reader','reader kept open') { foreach ($when in 'before','after') { 1..2 | ForEach-Object {
  "=== h looked at first: $first; meanwhile on Windows: $who; replaced $when the read ($_)"
  Save $_; $h = [K]::Read($page); $o = $null
  if ($first) { "  h at open:             $([K]::Look($h))" }
  if ($when -eq 'after') { "  h reads: $([K]::Bytes($h))" }
  Bring $_
  if ($who -eq 'attributes') { ByPath 'attributes only, h open' }
  if ($who -like 'reader*') { $r = OtherRead; $r[0..1]; $o = $r[2]; if ($who -eq 'reader') { $o.Dispose() } }
  if ($when -eq 'before') { "  h reads: $([K]::Bytes($h))" }
  "  h at the end:          $([K]::Look($h))"
  ByPath 'path now, h open  '; $h.Dispose(); ByPath 'path now, h closed'; Stat 'now'
  if ($o) { $o.Dispose() }
} } } }
