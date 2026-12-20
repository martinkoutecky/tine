import { expect, it } from "vitest";
import { backendMembers } from "./backendMembers.test.support";
import { publishedBackend } from "./interface/publishedBackend";
import { PUBLISHED_ABSENT_METHODS, PUBLISHED_ANSWERED_METHODS,
  PUBLISHED_CONSTANT_METHODS, PUBLISHED_REFUSED_METHODS } from "./publishedBackend.methods.test.support";

// A newly added native Backend method needs an explicit published answer,
// quiet browser constant, absence, or refusal. The Proxy cannot make that
// decision because an accidentally refused read leaves a blank published page.
it("classifies every og Backend member and implements its browser reads", () => {
  const { declared } = backendMembers();
  const classes = [PUBLISHED_ANSWERED_METHODS, PUBLISHED_CONSTANT_METHODS,
    PUBLISHED_REFUSED_METHODS, PUBLISHED_ABSENT_METHODS].map((items) => new Set<string>(items));
  const missing = [...declared].filter((name) => !classes.some((group) => group.has(name)));
  expect(missing, "classify each new Backend method in publishedBackend.ts").toEqual([]);
  const duplicate = [...declared].filter((name) => classes.filter((group) => group.has(name)).length > 1);
  expect(duplicate).toEqual([]);
  const api = publishedBackend(async () => { throw new Error("snapshot read in classification"); });
  for (const name of declared) {
    if (classes[0].has(name) || classes[1].has(name)) {
      expect(Object.prototype.hasOwnProperty.call(api, name), name).toBe(true);
      expect(typeof Reflect.get(api, name), name).toBe("function");
    } else if (classes[3].has(name)) {
      expect(Reflect.get(api, name), name).toBeUndefined();
    }
  }
});

// An optional member is one a reader feature-tests. Refusing it throws on a read
// path instead of taking the fallback (the 0.9 query regression). Only user
// actions may be refused while optional.
it("leaves optional reader hooks absent rather than refused", () => {
  const { optional } = backendMembers();
  const userActions = new Set(["rescanGraphNow"]);
  const refused = new Set<string>(PUBLISHED_REFUSED_METHODS);
  expect([...optional].filter((name) => refused.has(name) && !userActions.has(name))).toEqual([]);
});
