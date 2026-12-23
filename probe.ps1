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
"=== A: untouched. One handle before and after its own read, then by path"
1..5 | ForEach-Object { Save $_; $h = [K]::Read($page); "round $_"; "  before read:    $([K]::Look($h))"; "  read: $([K]::Bytes($h))"; "  after read:     $([K]::Look($h))"; $h.Dispose(); ByPath 'after'; Stat 'after' }
"=== B: replaced while open, before the handle is looked at the first time"
1..5 | ForEach-Object { Save $_; $h = [K]::Read($page); "round $_"; Replace $_; "  displaced, before read: $([K]::Look($h))"; "  read: $([K]::Bytes($h))"; "  displaced, after read:  $([K]::Look($h))"; $h.Dispose(); ByPath 'incoming'; ByPath 'incoming again'; Stat 'incoming' }
"=== C: replaced between the first look and the read"
1..5 | ForEach-Object { Save $_; $h = [K]::Read($page); "round $_"; "  before:                 $([K]::Look($h))"; Replace $_; "  read: $([K]::Bytes($h))"; "  displaced, after read:  $([K]::Look($h))"; $h.Dispose(); ByPath 'incoming'; Stat 'incoming' }
"=== D: replaced after the last look"
1..3 | ForEach-Object { Save $_; $h = [K]::Read($page); "round $_"; $null = [K]::Bytes($h); "  after read:     $([K]::Look($h))"; Replace $_; $h.Dispose(); ByPath 'incoming'; Stat 'incoming' }
"=== E: is the index steady? the same file over time, after an attribute change, an in-place write, dropped caches"
Save 9; ByPath 'fresh'; Start-Sleep 2; ByPath '2 s later'; Linux 'chmod 600 /home/probe/graph/page.md'; ByPath 'chmod'; Linux "printf -- '- more\n' >> /home/probe/graph/page.md"; ByPath 'appended'
Linux 'sync; echo 3 > /proc/sys/vm/drop_caches'; ByPath 'caches dropped'; Stat 'now'
"=== F: other names"
1..4 | ForEach-Object { [IO.File]::WriteAllText("$dir\other$_.md", 'x'); $h = [K]::Attr("$dir\other$_.md"); "other$_ $([K]::Look($h))"; $h.Dispose() }
Linux 'stat -c "%n inode=%i" /home/probe/graph/other*'
