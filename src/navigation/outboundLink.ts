import { backend } from "../interface";
import { pushToast } from "../toasts";
import { msg } from "../i18n";
import { bindingOwner, graphOwner, ownedWhen, readOwned } from "../owned";
import { captureShowSignal } from "../captureShow";
import { withFileConsent } from "./fileConsent";
import { anchorDecision, linkScheme, refusedLinkScheme, rememberableLinkScheme } from "../names";
import { loadLinkSchemeSettings, rememberedLinkSchemes, setLinkSchemeRemembered } from "../prefs/state";
import { askLinkScheme } from "../linkSchemePrompt";

/** The one owner of "open this outbound link" for graph content (I-12). http(s),
 *  mailto and `tine:` open directly, as before; a `file:` target outside the
 *  graph asks first (tine#985, `withFileConsent`). Another app's scheme
 *  (GH #503: `zotero://`, `obsidian://`, `shortcuts://` …) opens only after the
 *  user confirms a prompt naming the scheme and the URL the OS receives, or remembers
 *  that exact scheme on this device (D-20261103-S503): a link in a
 *  note is untrusted content (malformed or imported Markdown, a synced note),
 *  and the prompt is the boundary before an arbitrary registered app launches.
 *  The native opener re-checks that the confirmed scheme is the link's. Code-
 *  or content-carrying schemes are never opened. Every refusal or failure is
 *  shown while the graph that showed the link is still bound (`graphScoped`,
 *  the default) or always (a caret-followed URL, which stays meaningful across
 *  a graph switch). Resolves when handled; never rejects. */
export async function openOutboundLink(dest: string, graphScoped = true): Promise<void> {
  const decision = anchorDecision(dest);
  const scheme = linkScheme(dest);
  if (scheme === "file" && decision !== "drop") return openFileLink(dest);
  const owner = ownedWhen(...(graphScoped ? [graphOwner()] : []));
  try {
    if (scheme && refusedLinkScheme(scheme)) throw new Error(`${scheme}: links are never opened`);
    if (decision === "drop") throw new Error("that link does not name a valid destination");
    if (scheme && rememberableLinkScheme(scheme)) {
      // The prompt names, and the opener receives, the serialised URL the OS gets (D-20261220-QA6 IZ2);
      // the native opener refuses a confirmed link in any other spelling.
      let url = dest;
      try { url = new URL(dest).href; } catch { /* the opener refuses it */ }
      if ((await readOwned(owner, loadLinkSchemeSettings())).kind === "stale") return;
      if (!rememberedLinkSchemes().includes(scheme)) {
        const answer = await readOwned(owner, askLinkScheme(scheme, url, owner));
        if (answer.kind === "stale" || answer.value === "cancel") return;
        if (answer.value === "always") setLinkSchemeRemembered(scheme, true);
      }
      await readOwned(owner, backend().openExternal(url, scheme));
      return;
    }
    await readOwned(owner, backend().openExternal(dest));
  } catch (error) {
    let current = true;
    try { current = owner(); } catch { /* an unknowable owner still reports */ }
    if (current) reportLinkOpenFailure(dest, error);
  }
}

/** tine#985: a `file:` gesture is owned by this graph binding (and, in Quick
 * Capture, this show) on every route, the caret route included, so a late
 * reply after a switch shows no prompt and an agreed call cannot open in
 * another graph. A failure is shown only while that owner is current. */
async function openFileLink(dest: string): Promise<void> {
  const signal = captureShowSignal();
  const owner = bindingOwner(...(signal ? [() => !signal.aborted] : []));
  try {
    const api = backend(), bindingGeneration = api.graphBindingGeneration();
    await withFileConsent(owner, (purpose, show) => api.openExternal(dest, undefined, { purpose, bindingGeneration, show }),
      { signal, remember: !signal });
  } catch (error) {
    let current = true;
    try { current = owner(); } catch { /* an unknowable owner still reports */ }
    if (current) reportLinkOpenFailure(dest, error);
  }
}

/** Every refused or failed outbound open is shown to the initiating user: a
 *  refused scheme, a missing file and a platform with no file manager otherwise
 *  all look like a dead link (GH #444, master c817fb150). */
export function reportLinkOpenFailure(dest: string, error: unknown): void {
  pushToast(msg("external-link-couldn-t-open", { dest: String(dest), error: String(error) }), "error");
}
