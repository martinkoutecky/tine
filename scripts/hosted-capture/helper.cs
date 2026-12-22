// Win32 side of the hosted Quick Capture check: real SendInput keys, the real
// foreground window, and a second app that records keys sent to it.
using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.IO;
using System.Runtime.InteropServices;
using System.Text;
using System.Threading;
using System.Windows.Forms;

static class Helper {
  delegate bool EnumProc(IntPtr h, IntPtr l);
  [StructLayout(LayoutKind.Sequential)] struct RECT { public int L, T, R, B; }
  [StructLayout(LayoutKind.Sequential)] struct KEYBDINPUT { public ushort vk, scan; public uint flags, time; public IntPtr extra; }
  [StructLayout(LayoutKind.Sequential)] struct MOUSEINPUT { public int x, y; public uint data, flags, time; public IntPtr extra; }
  [StructLayout(LayoutKind.Explicit)] struct UNION { [FieldOffset(0)] public MOUSEINPUT mi; [FieldOffset(0)] public KEYBDINPUT ki; }
  [StructLayout(LayoutKind.Sequential)] struct INPUT { public uint type; public UNION u; }
  [DllImport("user32.dll")] static extern bool EnumWindows(EnumProc p, IntPtr l);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetWindowText(IntPtr h, StringBuilder s, int n);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetClassName(IntPtr h, StringBuilder s, int n);
  [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr h);
  [DllImport("user32.dll")] static extern bool GetWindowRect(IntPtr h, out RECT r);
  [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr h, out uint p);
  [DllImport("user32.dll")] static extern IntPtr GetForegroundWindow();
  [DllImport("user32.dll")] static extern bool SetForegroundWindow(IntPtr h);
  [DllImport("user32.dll")] static extern bool PostMessage(IntPtr h, uint m, IntPtr w, IntPtr l);
  [DllImport("user32.dll")] static extern IntPtr SendMessageTimeout(IntPtr h, uint m, IntPtr w, IntPtr l, uint f, uint t, out IntPtr r);
  [DllImport("user32.dll", SetLastError = true)] static extern uint SendInput(uint n, INPUT[] i, int size);
  [DllImport("user32.dll")] static extern short VkKeyScan(char c);
  [DllImport("user32.dll")] static extern uint MapVirtualKey(uint c, uint t);

  static string Title(IntPtr h) { var s = new StringBuilder(512); GetWindowText(h, s, 512); return s.ToString(); }
  static string Json(string s) {
    var b = new StringBuilder("\"");
    foreach (char c in s) { if (c < 32 || c > 126 || c == '"' || c == '\\') b.AppendFormat("\\u{0:x4}", (int)c); else b.Append(c); }
    return b.Append('"').ToString();
  }
  static string Front() { var h = GetForegroundWindow(); uint p; GetWindowThreadProcessId(h, out p); return "{\"pid\":" + p + ",\"title\":" + Json(Title(h)) + "}"; }
  static List<IntPtr> Of(uint pid) {
    var r = new List<IntPtr>();
    EnumWindows((h, l) => { uint p; GetWindowThreadProcessId(h, out p); if (p == pid) r.Add(h); return true; }, IntPtr.Zero);
    return r;
  }
  static IntPtr Named(uint pid, bool capture) {
    foreach (var h in Of(pid)) { var t = Title(h); if (capture ? t == "Quick Capture" : (t.StartsWith("Tine") && IsWindowVisible(h))) return h; }
    return IntPtr.Zero;
  }
  static void Key(ushort vk, char uni, bool up) {
    var i = new INPUT[1]; i[0].type = 1;
    if (vk != 0) { i[0].u.ki.vk = vk; i[0].u.ki.scan = (ushort)MapVirtualKey(vk, 0); i[0].u.ki.flags = up ? 2u : 0u; }
    else { i[0].u.ki.scan = uni; i[0].u.ki.flags = up ? 6u : 4u; }
    if (SendInput(1, i, Marshal.SizeOf(typeof(INPUT))) != 1) throw new Exception("SendInput refused, error " + Marshal.GetLastWin32Error());
  }
  static void Type(string text, int gap) {
    foreach (char c in text) {
      short k = c < 127 ? VkKeyScan(c) : (short)-1;
      if (k == -1) { Key(0, c, false); Key(0, c, true); }
      else {
        bool shift = (k & 0x100) != 0;
        if (shift) Key(0x10, '\0', false);
        Key((ushort)(k & 0xff), '\0', false); Key((ushort)(k & 0xff), '\0', true);
        if (shift) Key(0x10, '\0', true);
      }
      Thread.Sleep(gap);
    }
  }
  static void Chord(string name) {
    ushort[] keys;
    switch (name) {
      case "close": keys = new ushort[] { 0x12, 0x73 }; break;            // Alt+F4
      case "submit": keys = new ushort[] { 0x11, 0x10, 0x0d }; break;     // Ctrl+Shift+Enter
      case "escape": keys = new ushort[] { 0x1b }; break;
      default: throw new Exception("chord " + name);
    }
    foreach (var k in keys) Key(k, '\0', false);
    Array.Reverse(keys);
    foreach (var k in keys) Key(k, '\0', true);
  }
  static string Activate(IntPtr h) {
    for (int i = 0; i < 10 && GetForegroundWindow() != h; i++) {
      Key(0x12, '\0', false); Key(0x12, '\0', true);
      SetForegroundWindow(h); Thread.Sleep(200);
    }
    return Front();
  }

  // Run `exe --capture`, watch for the window, and type the moment it is in
  // front. pid 0: the process started here is the app itself (a cold launch).
  static void Capture(string exe, uint pid, int timeout, int delay, int gap, string text) {
    var clock = Stopwatch.StartNew();
    var info = new ProcessStartInfo(exe, "--capture") { UseShellExecute = false };
    var proc = Process.Start(info);
    bool cold = pid == 0; if (cold) pid = (uint)proc.Id;
    long visible = -1, front = -1, typed = -1, worst = 0, exit = -1; bool stop = false, hung = false;
    var watch = new Thread(() => {
      while (!stop) {
        var main = Named(pid, false);
        if (main != IntPtr.Zero) {
          long at = clock.ElapsedMilliseconds; IntPtr r;
          if (SendMessageTimeout(main, 0, IntPtr.Zero, IntPtr.Zero, 0, 10000, out r) == IntPtr.Zero) hung = true;
          worst = Math.Max(worst, clock.ElapsedMilliseconds - at);
        }
        Thread.Sleep(20);
      }
    });
    if (!cold) watch.Start();
    IntPtr w = IntPtr.Zero;
    while (clock.ElapsedMilliseconds < timeout) {
      if (exit < 0 && proc.HasExited) exit = clock.ElapsedMilliseconds;
      if (w == IntPtr.Zero) w = Named(pid, true);
      if (w != IntPtr.Zero && visible < 0 && IsWindowVisible(w)) visible = clock.ElapsedMilliseconds;
      if (visible >= 0 && GetForegroundWindow() == w) { front = clock.ElapsedMilliseconds; break; }
      Thread.Sleep(2);
    }
    if (front >= 0) { Thread.Sleep(delay); typed = clock.ElapsedMilliseconds; Type(text, gap); }
    var after = Front(); long done = clock.ElapsedMilliseconds;
    while (exit < 0 && clock.ElapsedMilliseconds < done + 5000 && !cold) { if (proc.HasExited) exit = clock.ElapsedMilliseconds; Thread.Sleep(20); }
    Thread.Sleep(500); stop = true; if (!cold) watch.Join();
    Console.WriteLine("{\"ok\":" + (front >= 0 ? "true" : "false") + ",\"pid\":" + pid + ",\"visibleMs\":" + visible + ",\"frontMs\":" + front
      + ",\"typedMs\":" + typed + ",\"forwarderExitMs\":" + exit + ",\"mainWorstReplyMs\":" + worst + ",\"mainHung\":" + (hung ? "true" : "false") + ",\"frontAfterTyping\":" + after + "}");
  }
  [STAThread]
  static int Main(string[] a) {
    try {
      switch (a[0]) {
        case "windows":
          foreach (var h in Of(uint.Parse(a[1]))) { RECT r; GetWindowRect(h, out r); var c = new StringBuilder(256); GetClassName(h, c, 256);
            Console.WriteLine("{\"id\":" + h.ToInt64() + ",\"title\":" + Json(Title(h)) + ",\"class\":" + Json(c.ToString()) + ",\"visible\":" + (IsWindowVisible(h) ? "true" : "false") + ",\"width\":" + (r.R - r.L) + ",\"height\":" + (r.B - r.T) + "}"); }
          break;
        case "front": Console.WriteLine(Front()); break;
        case "activate": Console.WriteLine(Activate(new IntPtr(long.Parse(a[1])))); break;
        case "type": Type(File.ReadAllText(a[1], Encoding.UTF8), int.Parse(a[2])); break;
        case "chord": Chord(a[1]); break;
        case "quit": PostMessage(new IntPtr(long.Parse(a[1])), 0x10, IntPtr.Zero, IntPtr.Zero); break;
        case "capture": Capture(a[1], uint.Parse(a[2]), int.Parse(a[3]), int.Parse(a[4]), int.Parse(a[5]), File.ReadAllText(a[6], Encoding.UTF8)); break;
        case "other": {
          var box = new TextBox { Multiline = true, Dock = DockStyle.Fill };
          box.TextChanged += (s, e) => File.WriteAllText(a[1], box.Text, new UTF8Encoding(false));
          var form = new Form { Text = "Other app", Width = 700, Height = 500 }; form.Controls.Add(box);
          File.WriteAllText(a[1], "");
          Application.Run(form); break;
        }
        default: throw new Exception("unknown " + a[0]);
      }
      return 0;
    } catch (Exception e) { Console.Error.WriteLine(e.ToString()); return 1; }
  }
}
