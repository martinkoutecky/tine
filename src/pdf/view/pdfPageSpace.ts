import { windowOf } from "../../windowRealm";

/** Where things stand on a PDF page, in the page's own CSS px. The browser is asked how its rects and
 * pointer relate to those under CSS zoom: Chromium reports rects in painted px and WebKit in unzoomed
 * ones, and both report the pointer in painted px. Cost O(ancestors). */
export function pdfPageSpace(page: HTMLElement) {
  const realm = windowOf(page);
  const box = page.getBoundingClientRect();
  const perCssPx = box.width / parseFloat(realm.getComputedStyle(page).width) || 1; // 1 without a layout
  let zoom = 1;
  for (let el: Element | null = page; el; el = el.parentElement) zoom *= Number(realm.getComputedStyle(el).zoom) || 1;
  return {
    width: box.width / perCssPx,
    height: box.height / perCssPx,
    rect: (r: DOMRect) => ({ left: (r.left - box.left) / perCssPx, top: (r.top - box.top) / perCssPx,
      width: r.width / perCssPx, height: r.height / perCssPx }),
    point: (clientX: number, clientY: number) => ({
      x: clientX / zoom - box.left / perCssPx, y: clientY / zoom - box.top / perCssPx }),
  };
}
