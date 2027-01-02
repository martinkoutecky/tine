import type { Answer } from "../channel";

type Loose = Record<string, any>; //~ bag
type Looser = { [name: string]: unknown }; //~ bag
type Names = Record<string, number>;
type Empty = {}; //~ bag
type Call = Function; //~ bag

function turn(answer: Answer, names: Names): number {
  const wrong = answer as unknown as Names; //~ bag
  const worse = answer as never; //~ bag
  const rows = answer.rows as readonly string[];
  // @ts-expect-error ~ hidden
  const hidden: number = "text";
  return names["a"] ?? rows.length;
}

async function fetched(): Promise<Answer> {
  const response = await fetch("x");
  return await response.json(); //~ bag
}
