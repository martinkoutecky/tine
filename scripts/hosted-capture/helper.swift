// macOS side of the hosted Quick Capture check: CGEvent keys, the window
// server's list, accessibility focus, and a second app that records its keys.
import AppKit
import ApplicationServices

func json(_ v: Any) -> String {
  String(data: try! JSONSerialization.data(withJSONObject: v, options: [.fragmentsAllowed, .sortedKeys]), encoding: .utf8)!
}
func ax(_ e: AXUIElement, _ name: String) -> CFTypeRef? {
  var v: CFTypeRef?
  return AXUIElementCopyAttributeValue(e, name as CFString, &v) == .success ? v : nil
}
func list(_ pid: Int32) -> [[String: Any]] {
  let all = CGWindowListCopyWindowInfo([.optionAll], kCGNullWindowID) as? [[String: Any]] ?? []
  return all.filter { ($0[kCGWindowOwnerPID as String] as? Int32) == pid }.map { w in
    let b = w[kCGWindowBounds as String] as? [String: Double] ?? [:]
    return ["id": w[kCGWindowNumber as String] ?? 0, "title": w[kCGWindowName as String] ?? "", "layer": w[kCGWindowLayer as String] ?? 0,
            "visible": w[kCGWindowIsOnscreen as String] as? Bool ?? false, "width": b["Width"] ?? 0, "height": b["Height"] ?? 0,
            "x": b["X"] ?? 0, "y": b["Y"] ?? 0]
  }
}
// The capture window is 600 wide; nothing else of the app's is.
func isCapture(_ w: [String: Any]) -> Bool { (w["width"] as? Double) == 600 }
func front() -> [String: Any] {
  let sys = AXUIElementCreateSystemWide()
  AXUIElementSetMessagingTimeout(sys, 1)
  guard let app = ax(sys, kAXFocusedApplicationAttribute) else {
    // No accessibility answer: ask the window server who is frontmost.
    let p = NSWorkspace.shared.frontmostApplication
    return ["pid": Int(p?.processIdentifier ?? 0), "title": "", "ax": false]
  }
  var pid: pid_t = 0
  AXUIElementGetPid(app as! AXUIElement, &pid)
  var out: [String: Any] = ["pid": Int(pid), "title": "", "ax": true]
  if let w = ax(app as! AXUIElement, kAXFocusedWindowAttribute) {
    out["title"] = ax(w as! AXUIElement, kAXTitleAttribute) as? String ?? ""
    if let s = ax(w as! AXUIElement, kAXSizeAttribute) { var size = CGSize.zero; AXValueGetValue(s as! AXValue, .cgSize, &size); out["width"] = Double(size.width) }
  }
  return out
}
func focus() -> [String: Any] {
  let sys = AXUIElementCreateSystemWide()
  guard let e = ax(sys, kAXFocusedUIElementAttribute) else { return [:] }
  let el = e as! AXUIElement
  var out: [String: Any] = ["role": ax(el, kAXRoleAttribute) as? String ?? "", "value": ax(el, kAXValueAttribute) as? String ?? ""]
  if let r = ax(el, kAXSelectedTextRangeAttribute) { var range = CFRange(); AXValueGetValue(r as! AXValue, .cfRange, &range); out["caret"] = range.location; out["selected"] = range.length }
  return out
}
let source = CGEventSource(stateID: .hidSystemState)
func key(_ code: CGKeyCode, _ flags: CGEventFlags = [], _ text: String? = nil) {
  for down in [true, false] {
    let e = CGEvent(keyboardEventSource: source, virtualKey: code, keyDown: down)!
    e.flags = flags
    if let text { let u = Array(text.utf16); e.keyboardSetUnicodeString(stringLength: u.count, unicodeString: u) }
    e.post(tap: .cghidEventTap)
  }
}
let codes: [Character: CGKeyCode] = ["a":0,"s":1,"d":2,"f":3,"h":4,"g":5,"z":6,"x":7,"c":8,"v":9,"b":11,"q":12,"w":13,"e":14,"r":15,"y":16,"t":17,
  "1":18,"2":19,"3":20,"4":21,"6":22,"5":23,"9":25,"7":26,"8":28,"0":29,"o":31,"u":32,"i":34,"p":35,"l":37,"j":38,"k":40,"n":45,"m":46," ":49]
func type(_ text: String, _ gap: UInt32) {
  for c in text { if let k = codes[c] { key(k) } else { key(0, [], String(c)) }; usleep(gap * 1000) }
}
// Modifiers go down and up as keys of their own, as on a keyboard; a flag
// alone would leave the system believing the key is still held.
func chord(_ name: String) {
  let mods: [(CGKeyCode, CGEventFlags)], code: CGKeyCode
  switch name {
  case "close": mods = [(55, .maskCommand)]; code = 13                       // Cmd+W
  case "submit": mods = [(55, .maskCommand), (56, .maskShift)]; code = 36    // Cmd+Shift+Enter
  case "escape": mods = []; code = 53
  default: fatalError(name)
  }
  var flags: CGEventFlags = []
  func one(_ k: CGKeyCode, _ down: Bool) { let e = CGEvent(keyboardEventSource: source, virtualKey: k, keyDown: down)!; e.flags = flags; e.post(tap: .cghidEventTap); usleep(20_000) }
  for (k, f) in mods { flags.insert(f); one(k, true) }
  one(code, true); one(code, false)
  for (k, f) in mods.reversed() { flags.remove(f); one(k, false) }
}
/// The menu item that carries Cmd+W: its name, whether it is enabled, and press it.
func closeItem(_ pid: Int32) -> [String: Any] {
  let app = AXUIElementCreateApplication(pid)
  guard let bar = ax(app, kAXMenuBarAttribute) else { return ["found": false] }
  func kids(_ e: AXUIElement) -> [AXUIElement] { ax(e, kAXChildrenAttribute) as? [AXUIElement] ?? [] }
  for top in kids(bar as! AXUIElement) { for menu in kids(top) { for item in kids(menu) {
    if ax(item, kAXMenuItemCmdCharAttribute) as? String == "W", (ax(item, kAXMenuItemCmdModifiersAttribute) as? Int ?? 0) == 0 {
      let enabled = ax(item, kAXEnabledAttribute) as? Bool ?? false
      let r = AXUIElementPerformAction(item, kAXPressAction as CFString)
      return ["found": true, "title": ax(item, kAXTitleAttribute) as? String ?? "", "enabled": enabled, "press": Int(r.rawValue)]
    }
  } } }
  return ["found": false]
}
/// Press the first menu item whose name starts with `prefix`.
func pressItem(_ pid: Int32, _ prefix: String) -> [String: Any] {
  guard let bar = ax(AXUIElementCreateApplication(pid), kAXMenuBarAttribute) else { return ["found": false] }
  func kids(_ e: AXUIElement) -> [AXUIElement] { ax(e, kAXChildrenAttribute) as? [AXUIElement] ?? [] }
  for top in kids(bar as! AXUIElement).dropFirst() { for menu in kids(top) { for item in kids(menu) {
    guard let title = ax(item, kAXTitleAttribute) as? String, title.hasPrefix(prefix) else { continue }
    return ["found": true, "title": title, "press": Int(AXUIElementPerformAction(item, kAXPressAction as CFString).rawValue)]
  } } }
  return ["found": false]
}
func now() -> Int { Int(DispatchTime.now().uptimeNanoseconds / 1_000_000) }
func read(_ path: String) -> String { try! String(contentsOfFile: path, encoding: .utf8) }

func capture(_ exe: String, _ given: Int32, _ timeout: Int, _ delay: Int, _ gap: UInt32, _ text: String) {
  let start = now()
  let proc = Process()
  proc.executableURL = URL(fileURLWithPath: exe); proc.arguments = ["--capture"]
  proc.standardOutput = FileHandle.nullDevice; proc.standardError = FileHandle.nullDevice
  try! proc.run()
  let pid = given == 0 ? proc.processIdentifier : given
  var visible = -1, front_ = -1, typed = -1, exit = -1
  while now() - start < timeout {
    if exit < 0 && !proc.isRunning { exit = now() - start }
    if visible < 0 && list(pid).contains(where: { isCapture($0) && $0["visible"] as! Bool }) { visible = now() - start }
    if visible >= 0 {
      let f = front()
      if (f["pid"] as? Int) == Int(pid) && ((f["title"] as? String) == "Quick Capture" || f["ax"] as? Bool == false) { front_ = now() - start; break }
    }
    usleep(3000)
  }
  if front_ >= 0 { usleep(UInt32(delay) * 1000); typed = now() - start; type(text, gap) }
  usleep(300_000)
  let after = front(), element = focus()
  let done = now()
  while given != 0 && exit < 0 && now() - done < 5000 { if !proc.isRunning { exit = now() - start }; usleep(20_000) }
  print(json(["ok": front_ >= 0, "pid": Int(pid), "visibleMs": visible, "frontMs": front_, "typedMs": typed, "forwarderExitMs": exit,
              "frontAfterTyping": after, "focusedElement": element] as [String: Any]))
}

final class Other: NSObject, NSApplicationDelegate, NSTextViewDelegate {
  let out: String; let window = NSWindow(contentRect: NSRect(x: 60, y: 60, width: 500, height: 300), styleMask: [.titled], backing: .buffered, defer: false)
  let view = NSTextView(frame: NSRect(x: 0, y: 0, width: 500, height: 300))
  init(_ out: String) { self.out = out }
  func applicationDidFinishLaunching(_ n: Notification) {
    window.title = "Other app"; window.level = .floating; view.delegate = self; window.contentView = view
    window.makeKeyAndOrderFront(nil); window.makeFirstResponder(view); NSApp.activate(ignoringOtherApps: true)
    try! "".write(toFile: out, atomically: true, encoding: .utf8)
  }
  func textDidChange(_ n: Notification) { try! view.string.write(toFile: out, atomically: true, encoding: .utf8) }
}

setbuf(stdout, nil)
let a = CommandLine.arguments
switch a[1] {
case "trust": print(json(["accessibility": AXIsProcessTrusted(), "postEvents": CGPreflightPostEventAccess(), "screen": CGPreflightScreenCaptureAccess()]))
case "windows": for w in list(Int32(a[2])!) { print(json(w)) }
case "front": print(json(front()))
case "focus": print(json(focus()))
case "click":
  // A click is how a person moves to another app; activation by request alone can be refused.
  let p = CGPoint(x: Double(a[2])!, y: Double(a[3])!)
  for t in [CGEventType.mouseMoved, .leftMouseDown, .leftMouseUp] { CGEvent(mouseEventSource: source, mouseType: t, mouseCursorPosition: p, mouseButton: .left)!.post(tap: .cghidEventTap); usleep(60_000) }
  usleep(400_000); print(json(front()))
case "type": type(read(a[2]), UInt32(a[3])!); usleep(200_000)
case "closeitem": print(json(closeItem(Int32(a[2])!)))
case "pressitem": print(json(pressItem(Int32(a[2])!, a[3])))
case "chord": chord(a[2]); usleep(200_000)
case "capture": capture(a[2], Int32(a[3])!, Int(a[4])!, Int(a[5])!, UInt32(a[6])!, read(a[7]))
case "other":
  let d = Other(a[2]); let app = NSApplication.shared; app.setActivationPolicy(.regular); app.delegate = d; app.run()
default: fatalError(a[1])
}
