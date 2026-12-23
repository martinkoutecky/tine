param([string]$Dir)
$ErrorActionPreference = 'Continue'
Add-Type -TypeDefinition @'
using System; using System.IO; using System.Runtime.InteropServices; using Microsoft.Win32.SafeHandles;
public static class K {
  [DllImport("kernel32.dll", SetLastError=true, CharSet=CharSet.Unicode)] public static extern bool MoveFileExW(string a, string b, uint f);
  [DllImport("kernel32.dll", SetLastError=true, CharSet=CharSet.Unicode)] public static extern bool ReplaceFileW(string to, string from, string backup, uint f, IntPtr x, IntPtr y);
  [DllImport("kernel32.dll", SetLastError=true, CharSet=CharSet.Unicode)] public static extern SafeFileHandle CreateFileW(string p, uint a, uint s, IntPtr x, uint c, uint f, IntPtr t);
  [DllImport("kernel32.dll", SetLastError=true)] public static extern bool GetFileInformationByHandleEx(SafeFileHandle h, int c, byte[] b, uint n);
  [DllImport("kernel32.dll", SetLastError=true)] public static extern bool FlushFileBuffers(SafeFileHandle h);
  // FileBasicInfo: creation, access, write, change (100 ns ticks); FileIdInfo: volume, 16-byte id
  public static string Basic(SafeFileHandle h) { var b = new byte[40]; if (!GetFileInformationByHandleEx(h, 0, b, 40)) return "err " + Marshal.GetLastWin32Error();
    return "creation=" + BitConverter.ToInt64(b,0) + " write=" + BitConverter.ToInt64(b,16) + " change=" + BitConverter.ToInt64(b,24); }
  public static string Id(SafeFileHandle h) { var b = new byte[24]; if (!GetFileInformationByHandleEx(h, 18, b, 24)) return "err " + Marshal.GetLastWin32Error();
    return BitConverter.ToString(b).Replace("-", ""); }
  public static SafeFileHandle Open(string p) { return CreateFileW(p, 0x80000000, 7, IntPtr.Zero, 3, 0x02000000, IntPtr.Zero); }
}
'@
function Show($label, $p) {
  $h = [K]::Open($p)
  if ($h.IsInvalid) { "$label open failed"; return }
  "$label handle: $([K]::Basic($h)) id=$([K]::Id($h))"
  $i = [IO.FileInfo]::new($p); "$label path:   creation=$($i.CreationTimeUtc.ToFileTimeUtc()) write=$($i.LastWriteTimeUtc.ToFileTimeUtc()) size=$($i.Length)"
  $h.Dispose()
}
"=== $Dir"
New-Item -ItemType Directory -Force $Dir | Out-Null
$page = Join-Path $Dir 'page.md'; $tmp = Join-Path $Dir 'page.md.tmp'
[IO.File]::WriteAllText($page, "- old`n")
1..4 | ForEach-Object {
  [IO.File]::WriteAllText($tmp, "- round $_`n")
  $ok = [K]::MoveFileExW($tmp, $page, 9); "round $_ rename ok=$ok err=$([Runtime.InteropServices.Marshal]::GetLastWin32Error())"
  $h = [K]::Open($page); $first = [K]::Basic($h); $null = [IO.File]::ReadAllBytes($page); $second = [K]::Basic($h)
  $by = [IO.FileInfo]::new($page)
  "  handle before read: $first"; "  handle after read:  $second"; "  by path, handle open: creation=$($by.CreationTimeUtc.ToFileTimeUtc()) write=$($by.LastWriteTimeUtc.ToFileTimeUtc())"
  $h.Dispose(); Start-Sleep -Milliseconds 1200
  Show "  later" $page
}
"--- folder, five looks one second apart"
1..5 | ForEach-Object { $h = [K]::Open($Dir); "folder $([K]::Basic($h)) id=$([K]::Id($h)) flush=$([K]::FlushFileBuffers($h)) err=$([Runtime.InteropServices.Marshal]::GetLastWin32Error())"; $h.Dispose(); [IO.File]::WriteAllText((Join-Path $Dir "other$_.md"), "x"); Start-Sleep 1 }
"--- ReplaceFileW with a backup"
[IO.File]::WriteAllText($tmp, "- replaced`n"); $bak = Join-Path $Dir 'page.md.bak'
$ok = [K]::ReplaceFileW($page, $tmp, $bak, 0, [IntPtr]::Zero, [IntPtr]::Zero); "replace ok=$ok err=$([Runtime.InteropServices.Marshal]::GetLastWin32Error())"
Get-ChildItem $Dir | ForEach-Object { "$($_.Name) $($_.Length)" }
if (Test-Path $bak) { "backup holds: $([IO.File]::ReadAllText($bak).Trim())" }; "page holds: $([IO.File]::ReadAllText($page).Trim())"
