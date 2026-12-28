import { bindingOwner } from "../../owned";
import { admitPageFile } from "../workingSet";
import { loadedPage, pageReadOnly } from "../model";
import { captureEmptyPage } from "../convert";
import { setPageProperty } from "./properties";

/** Write `tine.type` on the normalized property-key page. Existing pages are
 * loaded with their base revision; an absent page enters the working set as an
 * empty DTO, then the ordinary page-property edit creates its file. Cost O(one
 * page's blocks) plus one backend read. Graph change, binding collision,
 * read-only failures and a refused edit reject to the caller; this never changes the route. */
export async function ensurePagePropertyOnKeyPage(name: string, key: string, value: string | null): Promise<void> {
  name = name.trim();
  if (!name) throw new Error("A property key needs a page name.");
  const loaded = loadedPage(name);
  if (!loaded && value === null) return;
  const admitted = await admitPageFile(name, "page", bindingOwner(), captureEmptyPage(name, "page"), loaded && (loaded.id ?? null));
  if (admitted.kind === "stale") throw new Error("The graph changed before the type could be saved.");
  const page = loadedPage(name);
  if (admitted.kind === "refused" || !page || admitted.target.name !== name)
    throw new Error("The property key page changed before the type could be saved.");
  if (pageReadOnly(page) || page.guide) throw new Error("The property key page is read-only.");
  if (!setPageProperty(name, key, value)) throw new Error("The property key page does not take the type now. Try again, or set it on that page.");
}
