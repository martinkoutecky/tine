// A column of a table (chapter 09): what it shows of each row is a field.
import type { Field, PropertyName } from "../../../channel";
import { say } from "../../../speech";
import { addColumn, remove, rename, type TableQuery } from "../../columns";
import { computed } from "../../computed";
import type { Now } from "../command";
import type { OnThing } from "./thing";

export interface OfColumn {
  readonly query: TableQuery;
  readonly field: Field;
}

const propertyOf = ({ field }: OfColumn): PropertyName | null => (typeof field === "object" && "Property" in field ? field.Property : null);
/** What a column reckons, by its name; `source` null: the block says it no more. */
const formulaOf = ({ query, field }: OfColumn): { readonly name: PropertyName; readonly was: string | null } | null =>
  typeof field === "object" && "Formula" in field ? { name: field.Formula, was: query.asked().looks.expressions.find((one) => one.name === field.Formula)?.source ?? null } : null;
const isOwn = (it: OfColumn): Now => (propertyOf(it) === null ? { not: say("column.isFixed") } : {});

export const fields: readonly OnThing[] = [
  { name: "field/formula", field: (frame, it) => computed(frame, it.query, formulaOf(it)!.was === null ? "new" : formulaOf(it)!.name), now: (_, it) => (formulaOf(it) ? {} : null) },
  { name: "field/rename", field: (frame, it) => rename(frame, it.query, propertyOf(it)!), now: (_, it) => (formulaOf(it) ? null : isOwn(it)) },
  { name: "field/new", field: (_, { query }) => addColumn(query) },
  { name: "field/new-computed", field: (frame, { query }) => computed(frame, query, "new") },
  {
    name: "field/delete",
    field(frame, it) {
      const formula = formulaOf(it);
      if (formula) return it.query.change({ Expression: { ...formula, source: null } });
      return remove(frame, it.query, propertyOf(it)!);
    },
    now: (_, it) => (formulaOf(it) ? {} : isOwn(it)),
  },
];
