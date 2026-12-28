import { vi } from "vitest";
import { backend } from "../interface/backend";

/** `printTypedQuery` for a test that states `queryOgExpressible` and `printQuery`: the macro the first one names, with
 *  the text the second one gives. The real choice is the core's (crates/tine-query/src/refused_tests.rs). */
export function typedPrintStandIn(): void {
  const host = backend();
  vi.spyOn(host, "printTypedQuery").mockImplementation(async (query, view, standsIn) => {
    const dialect = standsIn === "og" && await host.queryOgExpressible(query, view) ? "og" : "tql_macro";
    return [dialect, await host.printQuery(query, view, dialect)];
  });
}
