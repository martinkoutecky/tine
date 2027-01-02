// osascript -l JavaScript on-screen-mac.js PID NAME [press|cmd]: waits up to 20 s for what has this name in the windows of that
// process, as a screen reader finds it, says where its middle is, and presses it there with the mouse. Exit code 1: it isn't there.
ObjC.import("CoreGraphics");
ObjC.import("ApplicationServices");
ObjC.bindFunction("AXUIElementCopyAttributeValue", ["int", ["id", "id", "id*"]]);
ObjC.bindFunction("AXUIElementCreateApplication", ["id", ["int"]]);

function asked(element, name) {
  const value = Ref();
  return $.AXUIElementCopyAttributeValue(element, $(name), value) === 0 ? value[0] : null;
}
const text = (element, name) => {
  const value = asked(element, name);
  const js = value && ObjC.unwrap(value);
  return typeof js === "string" ? js : "";
};
/** Breadth first; the deepest is the last found, so a word wins over the page around it. */
function find(app, name) {
  let row = [app];
  let found = null;
  for (let depth = 0; row.length && depth < 60; depth++) {
    const next = [];
    for (const one of row) {
      if (["AXTitle", "AXDescription", "AXValue"].some((a) => text(one, a).includes(name))) found = one;
      const inner = asked(one, "AXChildren");
      if (inner && text(one, "AXRole") !== "AXMenuBar") for (let i = 0; i < inner.count; i++) next.push(inner.objectAtIndex(i));
    }
    row = next;
  }
  return found;
}
/** A place is told only in words that the system writes of it: {value = x:1 y:2 type = …}. */
function numbers(element, name) {
  const value = asked(element, name);
  return value ? (ObjC.unwrap(value.description).match(/[xywh]:(-?[\d.]+)/g) ?? []).map((n) => Number(n.slice(2))) : [];
}
function run([pid, name, how]) {
  const app = $.AXUIElementCreateApplication(Number(pid));
  for (let tries = 0; tries < 20; tries++) {
    const found = find(app, name);
    if (found) {
      const [x, y] = numbers(found, "AXPosition");
      const [w, h] = numbers(found, "AXSize");
      const at = $.CGPointMake(x + w / 2, y + h / 2);
      if (how) {
        for (const kind of [$.kCGEventMouseMoved, $.kCGEventLeftMouseDown, $.kCGEventLeftMouseUp]) {
          const event = $.CGEventCreateMouseEvent($(), kind, at, $.kCGMouseButtonLeft);
          if (how === "cmd") $.CGEventSetFlags(event, $.kCGEventFlagMaskCommand);
          $.CGEventPost($.kCGHIDEventTap, event);
          delay(0.1);
        }
      }
      return `${name}: ${at.x} ${at.y}`;
    }
    delay(1);
  }
  throw new Error(`nothing on the screen is called ${name}`);
}
