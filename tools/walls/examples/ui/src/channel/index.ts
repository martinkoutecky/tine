import { invoke } from "@tauri-apps/api/core";
import type { Accepted, Answer } from "./generated/types";
export type * from "./generated/types";

export type Core = {
  wish(name: string): Promise<void>;
  ask(question: string): Promise<Answer>;
  listen(tell: (accepted: Accepted) => void): void;
};

export const core: Core = {
  wish: (name) => invoke<void>("wish", { name }),
  ask: (question) => invoke<Answer>("ask", { question }),
  listen(tell) {
    tell({ revision: 1 });
  },
};

export function isAnswer(x: unknown): x is Answer {
  return typeof x === "object" && x !== null && "rows" in x;
}

export function read(text: string): Answer {
  const answer: Answer = JSON.parse(text); //~ bag
  try {
    return answer;
  } catch (e: unknown) {
    throw new Error("broken", { cause: e });
  }
}
