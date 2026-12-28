import { backend } from "../interface";
import { t } from "../i18n";
import { bindingOwner, graphOwner, readOwned } from "../owned";
import type { WrittenLink } from "../names";
import { withFileConsent } from "./fileConsent";
import { openOutboundLink, reportLinkOpenFailure } from "./outboundLink";
import { openPdf } from "./panes";

type OpenedLink = Extract<WrittenLink, { kind: "outsidePdf" | "pdf" | "asset" | "file" }> | { kind: "url"; dest: string };

/** Open the file or address a written link names. A file that cannot be proven
 * inside the graph asks first, whichever gesture came here (tine#985); a failure
 * is shown, for an address only while its graph is bound unless `graphScoped` is
 * false. Cost: one native command, two when the user is asked. */
export function openWrittenLink(link: OpenedLink, label?: string, graphScoped = true): void {
  const api = backend();
  switch (link.kind) {
    case "pdf":
      if (link.page) openPdf(link.name, label || link.label, link.page);
      else openPdf(link.name, label || link.label);
      return;
    case "outsidePdf": {
      const generation = api.graphBindingGeneration();
      // Only this host-made closure can authorize the outside-file source: raw HTML
      // and plugin decorations cannot attach it. The read asks first; the prompt and
      // the read belong to the pending document (`signal`): when its last view
      // closes, the prompt is cancelled and nothing is read.
      openPdf(link.dest, label ?? link.label, undefined, undefined, { externalRead: async (signal) => {
        if (!api.readExternalPdf) throw new Error(t("pdf-external-desktop-only"));
        const read = api.readExternalPdf.bind(api);
        const result = await withFileConsent(bindingOwner(() => !signal.aborted),
          purpose => read(link.dest, generation, purpose), { signal });
        if (result.kind === "current") return result.value;
        throw new Error(result.kind === "cancelled" ? "external-pdf-not-opened" : "stale PDF graph binding");
      } });
      return;
    }
    case "asset":
      void readOwned(graphOwner(), api.openAsset(link.name, api.graphBindingGeneration())).catch((error) => reportLinkOpenFailure(link.dest, error));
      return;
    case "url": void openOutboundLink(link.dest, graphScoped); return;
    case "file": {
      const { url, target } = link;
      if (url !== null) { void openOutboundLink(url); return; }
      const generation = api.graphBindingGeneration();
      // A path that leaves the graph and may come back asks through the same
      // consent; both calls carry this gesture's path and binding generation.
      void withFileConsent(bindingOwner(), purpose => api.openGraphFile(target.path, generation, purpose))
        .catch((error) => reportLinkOpenFailure(link.dest, error));
    }
  }
}
