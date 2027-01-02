// osascript -l JavaScript click.js X Y: a press of the mouse there, as the hand makes one.
ObjC.import("CoreGraphics");
function run([x, y]) {
  const at = $.CGPointMake(Number(x), Number(y));
  for (const kind of [$.kCGEventMouseMoved, $.kCGEventLeftMouseDown, $.kCGEventLeftMouseUp]) {
    $.CGEventPost($.kCGHIDEventTap, $.CGEventCreateMouseEvent($(), kind, at, $.kCGMouseButtonLeft));
    delay(0.1);
  }
}
