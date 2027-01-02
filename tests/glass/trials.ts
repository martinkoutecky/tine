// What is tried, and what must come of it. Each trial answers with what is wrong, or with nothing.
import fs from "node:fs";
import { type Hands, type Language, wait, WORD } from "./drive.ts";

interface Trial {
  name: string;
  run(h: Hands): Promise<string | void>;
}
interface State {
  rows: { block: number; depth: number; text: string }[];
  drawn: string[];
  screen: string[];
  caret: { row: number; at: number } | null;
  target: { caret: { block: number; at: number } | null; blocks: number[] };
  composing: boolean;
  /** How many boxes stand on the screen. */
  boxes: number;
  titles: number;
  log: [number, string, string][];
}

const ROW = 100;
const say = (x: unknown): string => JSON.stringify(x);

/** Screen, cursor and rows agree, whatever has happened. */
function agree(s: State): string[] {
  const wrong: string[] = [];
  const error = s.log.find((e) => e[1] === "ERROR");
  if (error) wrong.push(`ERROR ${error[2]}`);
  const between = s.drawn.some((d) => d.length > 1000) ? "" : "\n"; // long rows are cut on the screen
  const [drawn, screen] = [s.drawn, s.screen].map((rows) => rows.map((r) => r.replaceAll(".", "").replace(/^> /gm, ""))) as [string[], string[]]; // signs, which may be hidden
  if (!(between + drawn.join(between) + between).includes(between + screen.join(between) + between)) {
    wrong.push(`the screen shows other rows: ${say(screen.filter((l) => !drawn.includes(l)).slice(0, 3))}`);
  }
  if (s.titles > 1) wrong.push(`${s.titles} titles`);
  const shown = s.target.caret && { row: s.rows.findIndex((r) => r.block === s.target.caret!.block), at: s.target.caret.at };
  if (say(shown) !== say(s.caret)) wrong.push(`cursor at ${say(shown)}, not ${say(s.caret)}`);
  return wrong;
}
async function after(h: Hands, row: number, text: string | string[], more: (s: State) => (string | false)[] = () => []): Promise<string> {
  for (let [events, before] = [0, -1]; events !== before; ) { // on a busy machine keys come late
    await wait(150);
    [events, before] = [((await h.call("state")) as State).log.length, events];
  }
  await h.call("settle");
  const s: State = await h.call("state");
  const wanted = [text].flat();
  const got = s.rows.slice(row, row + wanted.length).map((r) => r.text);
  const stale: string[] = await h.call("stale");
  return [...stale.slice(0, 2), ...(say(got) === say(wanted) ? [] : [`the row is ${say(got)}, not ${say(wanted)}`]), ...agree(s), ...more(s).filter((x) => x !== false)].join("; ");
}

/** On a busy machine the input method takes its time, and before that nothing is composed. */
async function begun(h: Hands): Promise<void> {
  for (let i = 0; i < 40 && !((await h.call("state")) as State).composing; i++) await wait(50);
}

/** What comes from elsewhere while a word is composed in "trip to |end": the row afterwards, and where it stands. */
const CHANGES: Record<string, { text?: (word: string) => string; row?: number; moves?: true; gone?: true }> = {
  none: {},
  "row above": { row: ROW + 1 },
  "row below": {},
  "row above goes": { row: ROW - 1 },
  "row below goes": {},
  "text above": {},
  "text below": {},
  "five rows far above": { row: ROW + 5 },
  "200 rows above": { row: ROW + 200 },
  depth: {},
  "moved down": { row: ROW + 3 },
  "moved up": { row: ROW - 3 },
  "moved in one change": { row: ROW + 2 },
  "removed elsewhere": {},
  "word before": { text: (w) => `journey to ${w} end` },
  "word before touching": { text: (w) => `trip into ${w} end` },
  "text behind": { text: (w) => `trip to ${w} end LATER` },
  "words sought": {},
  "text at start": { text: (w) => `TODO trip to ${w} end` },
  "page exchanged": { gone: true },
};

const type = (h: Hands, text: string, gap?: number): Promise<void> => h.keys([...text].map((c) => (c === " " ? "space" : c === "." ? "period" : c)), gap);

export function* trials(languages: readonly Language[]): Generator<Trial> {
  const persian = "سلام دنیا";
  for (const [action, keys, wanted] of [
    ["end", ["End", "x"], persian + "x"],
    ["home", ["Home", "x"], "x" + persian],
    ["split", ["End", "Return", "x"], [persian, "x"]],
    ["left", ["Home", "Left", "x"], "سxلام دنیا"],
    ["right", ["End", "Right", "x"], "سلام دنیxا"],
    ["click left", ["x"], persian + "x"],
    ["click right", ["x"], "x" + persian],
    ["shift", ["x"], "xلام دنیا"],
  ] as const) yield {
    name: `bidi Persian ${action}`,
    async run(h) {
      await h.language("none");
      await h.call("setup", { text: persian, at: action === "shift" ? 0 : 4 });
      if (action.startsWith("click")) await h.click(await h.call("where", ROW, action === "click left"));
      if (action === "shift") await h.call("held", "shift", "Left");
      await h.keys([...keys]);
      return after(h, ROW, [...[wanted].flat()]);
    },
  };
  for (const text of ["سلام abc", "abc سلام", "- سلام 12", "سلام (abc) دنیا", "abc سلام def"]) yield {
    name: `bidi Home and End are the first and the last place of ${text}`,
    async run(h) {
      await h.language("none");
      await h.call("setup", { text, at: 5 });
      await h.keys(["End", "x", "Home", "y"]);
      return after(h, ROW, `y${text}x`);
    },
  };
  yield {
    name: "bidi code says nothing, the first letter written does, and the arrows go through code as it stands on the screen",
    async run(h) {
      await h.language("none");
      const text = "`work` سلام `باغ`";
      await h.call("setup", { text, at: text.length, above: "`باغ` English" });
      const ways = async (): Promise<string> => `${await h.call("direction", ROW - 1)} ${await h.call("direction", ROW)}`;
      if ((await ways()) !== "ltr rtl") return `read ${await ways()}`;
      await h.keys(["Home", "Right", "x"]); // over the sign that opens it: that stands at the left of the code, though it is the first in its row
      const wrong = await after(h, ROW, "`xwork` سلام `باغ`");
      if (wrong) return wrong;
      await h.keys(["Home", "y"]);
      return (await after(h, ROW, "y`xwork` سلام `باغ`")) || ((await ways()) === "ltr ltr" ? "" : `then ${await ways()}`);
    },
  };
  for (const first of ["سلام", "one"]) yield {
    name: `bidi Home and End of a line on the screen, in a long row that begins with ${first}`,
    async run(h) {
      await h.language("none");
      const text = `${first} ` + "سلام abc دنیا def ".repeat(40).trim();
      const at = 300;
      await h.call("setup", { text, at });
      await h.keys(["Home", "x", "End", "y"]);
      await after(h, ROW, text); // it waits until all is done; where the screen breaks the row depends on the letters
      const now = ((await h.call("state")) as State).rows[ROW]!.text;
      const [x, y] = [now.indexOf("x"), now.indexOf("y") - 1];
      if (now.replace("x", "").replace("y", "") !== text) return `the row is ${say(now)}`;
      const isBetweenWords = (i: number): boolean => text[i - 1] === " " || text[i] === " ";
      return x > 0 && x <= at && at <= y && y < text.length && y - x < text.length / 2 && isBetweenWords(x) && isBetweenWords(y) ? "" : `from ${x} to ${y} round ${at}`;
    },
  };
  yield {
    name: "bidi across a Latin run and back through an English row",
    async run(h) {
      await h.language("none");
      await h.call("setup", { text: "سلام abc دنیا", at: 5, above: "English" });
      await h.keys(["Left", "Up", "Down", "x"]);
      return after(h, ROW - 1, ["English", "سلام abxc دنیا"]);
    },
  };
  for (const lang of languages) {
    const word = WORD[lang];
    const told = word.text + word.behind;

    const inEmbed = Object.entries(CHANGES).filter(([change]) => ["row above", "row above goes", "depth", "word before"].includes(change));
    const all = [...Object.entries(CHANGES).map((c) => [...c, undefined] as const), ...inEmbed.map((c) => [...c, [ROW - 2, ROW + 3]] as const)];
    for (const [change, { text = (w: string) => `trip to ${w} end`, row = ROW, gone }, embed] of all) {
      yield {
        name: `composing${embed ? " in an embed" : ""}, ${change}, ${lang}`,
        async run(h) {
          await h.language(lang);
          await h.call("setup", { embed });
          await h.compose(lang, 0, 2);
          await begun(h);
          const acted = h.call("act", change);
          if (gone) {
            await h.compose(lang, 2);
            await h.accept(lang);
            await acted;
            await h.language("none");
            await type(h, "xyz");
            return after(h, ROW, `xyz${ROW + 1} path that goes round the lake and back`);
          }
          const { jump } = await acted;
          const { composing }: State = await h.call("state");
          await h.compose(lang, 2);
          await h.accept(lang);
          await h.language("none");
          await type(h, ".");
          return after(h, row, text(told + ".") , () => [!composing && "the composition was ended", Math.abs(jump) >= 1 && `the row moved by ${jump} px`]);
        },
      };
    }

    yield {
      name: `composed after the word before the cursor was changed, ${lang}`,
      async run(h) {
        await h.language(lang);
        await h.call("setup");
        await h.call("act", "word before touching");
        await h.compose(lang);
        await h.accept(lang);
        return after(h, ROW, `trip into ${told} end`);
      },
    };

    for (const same of [word.text, `x${word.text.at(-1)}`, "東京"]) {
      yield {
        name: `composed right behind ${same}, ${lang}`,
        async run(h) {
          await h.language(lang);
          await h.call("setup", { text: same, at: same.length });
          await h.compose(lang);
          await h.accept(lang);
          return after(h, ROW, same + told);
        },
      };
    }

    for (const late of [0, 300]) {
      for (const gap of [0, 30, 150]) {
        yield {
          name: `word, Enter after ${gap} ms, word${late ? ", the core answers after 300 ms" : ""}, ${lang}`,
          async run(h) {
            await h.language(lang);
            await h.call("setup", { late });
            await h.compose(lang);
            await wait(150);
            if (h.isReal && gap === 0) await h.keys([...word.end, "Return"], 0);
            else {
              await h.accept(lang);
              if (gap) await wait(gap);
              await h.keys(["Return"], 0);
            }
            for (let i = 0; late && i < 500 && !(await h.call("answered")); i++) await wait(10); // composing while keys wait: G8
            await h.compose(lang);
            await h.accept(lang);
            return after(h, ROW, [`trip to ${told}`, `${told} end`]);
          },
        };
      }
    }

    for (const gap of [10, 60]) {
      yield {
        name: `ten rows by arrows, a word composed in each, ${gap} ms, ${lang}`,
        async run(h) {
          await h.language(lang);
          await h.call("setup", { row: 95, text: "short", at: 5 });
          for (let i = 0; i < 10; i++) {
            if (i) await h.keys(["Down", "End"], gap);
            await h.compose(lang);
            await h.accept(lang);
          }
          const rows = Array.from({ length: 9 }, (_, i) => `${96 + i} path that goes round the lake and back${told}`);
          return after(h, 95, [`short${told}`, ...rows]);
        },
      };
    }

    yield {
      name: `composing behind a drawn arrow, ${lang}`,
      async run(h) {
        await h.language(lang);
        await h.call("setup", { text: "one -> two ", at: 11 });
        await h.keys(["Down"]);
        await wait(100);
        await h.call("whereArrow"); // it is drawn
        await h.click(await h.call("where", ROW));
        await h.compose(lang);
        const { composing }: State = await h.call("state");
        await h.accept(lang);
        return after(h, ROW, `one -> two ${told}`, () => [!composing && "the composition has ended"]);
      },
    };

    yield {
      name: `composing right at an arrow, which shows its signs, ${lang}`,
      async run(h) {
        await h.language(lang);
        await h.call("setup", { text: "one -> two -> six", at: 17 });
        await h.keys(Array.from({ length: 11 }, () => "Left"));
        await h.compose(lang);
        const { composing }: State = await h.call("state");
        await h.accept(lang);
        return after(h, ROW, `one ->${told} two -> six`, () => [!composing && "the composition has ended"]);
      },
    };

    yield {
      name: `composing in a tag, ${lang}`,
      async run(h) {
        await h.language(lang);
        await h.call("setup", { text: "trip to #a end", at: 10 });
        await h.compose(lang);
        await h.accept(lang);
        return after(h, ROW, `trip to #a${told} end`);
      },
    };

    for (const [where, options, text] of [
      ["in a quote", { text: "said\n> trip to  end\n> more", at: 15 }, `said\n> trip to ${told} end\n> more`],
      ["between two tables", { tables: [ROW - 1, ROW + 1], text: "trip to  end" }, `trip to ${told} end`],
      ["in a table", { text: "| trip to  | end |\n|---|---|\n| 1 | 2 |", at: 10 }, `| trip to ${told} | end |\n|---|---|\n| 1 | 2 |`],
    ] as const) {
      yield {
        name: `composing ${where}, ${lang}`,
        async run(h) {
          await h.language(lang);
          await h.call("setup", options);
          await h.compose(lang);
          await h.accept(lang);
          return after(h, ROW, text);
        },
      };
    }

    for (const [where, options] of Object.entries({
      "in the row, before the word": { text: "see ![a](a.png) trip to  end", at: 24 },
      "in the row, behind the word": { text: "trip to  end ![a](a.png)" },
      "in the row above": { above: "see ![a](a.png) here" },
    })) {
      yield {
        name: `composing, a picture ${where} gets its height, ${lang}`,
        async run(h) {
          await h.language(lang);
          await h.call("setup", options);
          await h.compose(lang, 0, 2);
          const jumps: number[] = [await h.call("high", 120), await h.call("high", 300)];
          await h.compose(lang, 2);
          jumps.push(await h.call("high", 60));
          const { boxes }: State = await h.call("state");
          await h.accept(lang);
          await h.language("none");
          await type(h, ".");
          const text = "text" in options ? options.text : "trip to  end";
          return after(h, ROW, text.replace("to ", `to ${told}.`), () => [jumps.some((j) => Math.abs(j) >= 1) && `the row moved by ${say(jumps)} px`, boxes !== 1 && `${boxes} boxes`]);
        },
      };
    }
    for (const [how, options, change, row] of [
      ["the text of a picture is composed to its end", { text: "see ![a]() here", at: 9 }, "none", `see ![a](${told}) here`],
      ["a picture comes from elsewhere", {}, "picture behind", `trip to ${told} end ![b](b.png)`],
      ["a picture comes from elsewhere behind another", { text: "trip to  ![b](b.png)" }, "picture behind", `trip to ${told} ![b](b.png) ![b](b.png)`],
    ] as const) {
      yield {
        name: `composing, ${how}: its box comes afterwards, ${lang}`,
        async run(h) {
          await h.language(lang);
          await h.call("setup", options);
          const at = async (): Promise<number> => ((await h.call("state")) as State).boxes;
          const first = await at();
          await h.compose(lang, 0, 2);
          await h.call("act", change);
          const second = await at();
          await h.compose(lang, 2);
          const third = await at();
          await h.accept(lang);
          await wait(150);
          await h.call("settle");
          await h.language("none");
          await h.keys(["Home"]);
          return after(h, ROW, row, (s) => [say([second, third, s.boxes]) !== say([first, first, first + 1]) && `boxes: ${say([first, second, third, s.boxes])}`]);
        },
      };
    }
    for (const [place, at] of [["before", 0], ["behind", 11]] as const) {
      yield {
        name: `composed right ${place} a picture, ${lang}`,
        async run(h) {
          await h.language(lang);
          await h.call("setup", { text: "![a](a.png)", at });
          await h.compose(lang);
          await h.accept(lang);
          return after(h, ROW, at ? `![a](a.png)${told}` : `${told}![a](a.png)`, (s) => [s.boxes !== (at ? 1 : 0) && `${s.boxes} boxes`]); // right before it the cursor is still at it
        },
      };
    }

    yield {
      name: `pasted while a word is composed, ${lang}`,
      async run(h) {
        await h.language(lang);
        await h.call("setup");
        await h.compose(lang);
        await h.call("paste");
        await h.accept(lang);
        return after(h, ROW, `trip to ${told}PASTED end`);
      },
    };

    yield {
      name: `composing in 100,000 characters, ${lang}`,
      async run(h) {
        await h.language(lang);
        const long = "garden path ".repeat(8334);
        await h.call("setup", { text: long, at: 50_010 });
        await h.compose(lang);
        await h.accept(lang);
        return after(h, ROW, long.slice(0, 50_010) + told + long.slice(50_010));
      },
    };
  }

  for (const gap of [0, 30]) {
    for (const late of [0, 300]) {
      yield {
        name: `letters, Enter, letters, ${gap} ms apart${late ? ", the core answers after 300 ms" : ""}`,
        async run(h) {
          await h.language("none");
          await h.call("setup", { late });
          await h.keys([..."abc", "Return", ..."defgh", "Return", ..."ijk"], gap);
          await wait(2 * late + 200);
          return after(h, ROW, ["trip to abc", "defgh", "ijk end"]);
        },
      };
    }
    yield {
      name: `ten rows by arrows, ${gap} ms apart`,
      async run(h) {
        await h.language("none");
        await h.call("setup", { row: 95, text: "short", at: 5 });
        await h.keys([..."abc", ...Array.from({ length: 9 }, () => ["Down", "End", "a", "b", "c"]).flat()], gap);
        await wait(200);
        return after(h, 95, ["shortabc", ...Array.from({ length: 9 }, (_, i) => `${96 + i} path that goes round the lake and backabc`)]);
      },
    };
  }

  yield {
    name: "pasted while keys wait: in its turn",
    async run(h) {
      await h.language("none");
      await h.call("setup", { late: 300 });
      await h.keys([..."abc", "Return", "d", "F8", "e"], 0);
      await wait(800);
      return after(h, ROW, ["trip to abc", "dPASTEDe end"]);
    },
  };
  yield {
    name: "Backspace joins at the start of a row and nowhere else",
    async run(h) {
      await h.language("none");
      await h.call("setup", { text: "ab", at: 2 });
      await h.keys(["BackSpace", "BackSpace", "BackSpace", "BackSpace"]);
      return after(h, ROW - 1, [`${ROW - 1} path that goes round the lake and bac`, `${ROW + 1} path that goes round the lake and back`]);
    },
  };
  yield {
    name: "over a cut the screen makes: letters are erased, not the cut",
    async run(h) {
      await h.language("none");
      await h.call("setup", { text: "0123456789".repeat(1000), at: 4000 });
      await h.keys(["BackSpace", "x", "Delete"]);
      return after(h, ROW, "0123456789".repeat(400).slice(0, -1) + "x" + "123456789" + "0123456789".repeat(599));
    },
  };
  yield {
    name: "over cuts the screen makes: what is copied is the row's text, and what is taken away is that",
    async run(h) {
      const text = Array.from({ length: 2000 }, (_, i) => String(i).padStart(5)).join("");
      await h.language("none");
      await h.call("setup", { text, at: 7000 });
      await h.call("choose", 500, 7000);
      if ((await h.call("takeSelected")) !== text.slice(500, 7000)) return "what is copied is something else";
      return after(h, ROW, text.slice(0, 500) + text.slice(7000));
    },
  };
  yield {
    name: "signs are hidden where the cursor is not",
    async run(h) {
      await h.language("none");
      await h.call("setup", { text: "a .bold. #tag word", at: 4 });
      await type(h, "x");
      await h.keys(["Down", "End"]);
      await type(h, " .c.");
      await h.keys(["Up", "End", "y"]);
      return after(h, ROW, ["a .bxold. #tag wordy", `${ROW + 1} path that goes round the lake and back .c.`]);
    },
  };
  yield {
    name: "a click right behind an arrow puts the cursor behind its signs",
    async run(h) {
      await h.language("none");
      await h.call("setup", { text: "one -> two", at: 10 });
      await h.keys(["Down"]);
      await wait(100);
      await h.click(await h.call("whereArrow"));
      await wait(100);
      await type(h, "x");
      return after(h, ROW, "one ->x two");
    },
  };
  const [open, close] = [["parenleft", "bracketleft", "bracketleft"], ["bracketright", "bracketright", "parenright"]];
  const pairs: Record<string, readonly [text: string, at: number, keys: readonly string[], wanted: string]> = {
    "close themselves and are stepped over": ["trip to  end", 8, [...open, "a", ...close, "x"], "trip to ([[a]])x end"],
    "vanish together": ["trip to  end", 8, [...open, "BackSpace", "BackSpace", "a"], "trip to (a) end"],
    "do not close before a letter": ["trip to end", 8, ["parenleft", "x"], "trip to (xend"],
    "but those of a link always do": ["trip to end", 8, ["bracketleft", "bracketleft", "x"], "trip to [[x]]end"],
    "quotes only where a word may begin": ["trip to  end", 8, ["quotedbl", "a", "quotedbl", "x", "quotedbl"], 'trip to "a"x" end'],
    "signs that nothing has closed are letters": ["a == b", 3, ["BackSpace"], "a = b"],
    "an empty pair of formatting vanishes together": ["a ==== b", 4, ["BackSpace", "x"], "a x b"],
    "three back ticks are three": ["trip", 0, ["Home", "grave", "grave", "grave"], "```trip"],
  };
  for (const [what, [text, at, keys, wanted]] of Object.entries(pairs)) {
    for (const gap of [40, 0]) {
      yield {
        name: `brackets and quotes: ${what}, ${gap} ms apart`,
        async run(h) {
          await h.language("none");
          await h.call("setup", { text, at });
          await h.keys(keys, gap);
          return after(h, ROW, wanted);
        },
      };
    }
  }
  yield {
    name: "brackets go round what is selected, and round it again",
    async run(h) {
      await h.language("none");
      await h.call("setup", { text: "word", at: 4 });
      await h.call("choose", 0, 4);
      await h.keys(["bracketleft", "bracketleft"]);
      const said = await after(h, ROW, "[[word]]");
      await h.keys(["x"]);
      return said || after(h, ROW, "[[x]]");
    },
  };

  yield {
    name: "of a picture with the cursor at it the text is shown, and can be changed",
    async run(h) {
      await h.language("none");
      await h.call("setup", { text: "a ![a](a.png)", at: 0 });
      const boxes = async (): Promise<number> => (await wait(100), ((await h.call("state")) as State).boxes);
      const seen = [await boxes()];
      for (const key of ["End", "x", "Left", "Home"]) {
        await h.keys([key]);
        seen.push(await boxes());
      }
      await h.keys(["End", "BackSpace", "BackSpace", "BackSpace", "b"]); // x, ")" and "g"
      return after(h, ROW, "a ![a](a.pnb", () => [say(seen) !== say([1, 0, 1, 0, 1]) && `boxes ${say(seen)}`]);
    },
  };
  yield {
    name: "small things at all rows cost no change of heights while the page scrolls",
    async run(h) {
      await h.language("none");
      await h.call("setup", { text: "trip", at: 0 });
      const { heights, seen, anew }: { heights: string[]; seen: number; anew: number } = await h.call("smallThings", 17);
      return [seen < 100 && `only ${seen} were seen`, say(heights) !== say(["17px"]) && `heights ${say(heights)}`, anew !== 0 && `${anew} got another height`].filter((wrong) => wrong !== false).join("; ");
    },
  };
  yield {
    name: "a click on a picture puts the cursor at it",
    async run(h) {
      await h.language("none");
      await h.call("setup", { text: "a ![a](a.png) b", at: 0 });
      await h.call("high", 80);
      await h.click(await h.call("whereBox"));
      await wait(100);
      const { target, boxes }: State = await h.call("state");
      await type(h, "x");
      const at = target.caret?.at ?? -1;
      return after(h, ROW, at === 2 ? "a x![a](a.png) b" : "a ![a](a.png)x b", () => [at !== 2 && at !== 13 && `the cursor is at ${at}`, boxes !== 0 && `${boxes} boxes`]);
    },
  };
  for (const cursor of ["far below", "nowhere"]) yield {
    name: `a new day comes above the first one, at the very top, the cursor ${cursor}`,
    async run(h) {
      await h.language("none");
      await h.call("setup");
      if (cursor === "nowhere") await h.keys(["Escape", "Escape"]);
      const wrong: string[] = [];
      for (const day of ["a", "b"]) {
        const { moved, above }: { moved: number; above: number } = await h.call("begins", day);
        if (!(Math.abs(moved) < 1)) wrong.push(`the first row moved by ${moved} px`);
        if (above <= 0) wrong.push("nothing came above");
      }
      const { screen }: State = await h.call("state"); // no `agree`: the row with the cursor is drawn too, far below the others
      if (say(screen.slice(0, 6)) !== say(["b", "b2", "b3", "a", "a2", "a3"].map((day) => `part ${day}`))) wrong.push(`on the screen: ${say(screen.slice(0, 6))}`);
      return wrong.join("; ");
    },
  };
  for (const lang of ["none", ...languages] as const) yield {
    name: `what stands under the pages comes, goes and changes places${lang === "none" ? "" : `, while a word is composed, ${lang}`}`,
    async run(h) {
      await h.language(lang);
      await h.call("setup", { rows: 30, row: 10 });
      if (lang !== "none") await h.compose(lang, 0, 2);
      const wrong: string[] = [];
      const stands = (what: string, jump: number): void => void (Math.abs(jump) >= 1 && wrong.push(`the row moved by ${jump} px, ${what}`));
      const lists: [string[], string[]][] = [
        [["A", "b", "c", "d"], ["x"]],
        [["A", "d", "e", "b", "c"], ["Y", "x", "z"]],
        [["A", "e"], ["Y"]],
        [["A", "F"], ["z"]],
        [["b"], []],
      ];
      for (const now of lists) {
        stands(`under them ${say(now)}`, await h.call("foot", ...now));
        stands("boxes higher", await h.call("highAbove", 40 + 10 * now[0].length));
        const { boxes, drawn }: { boxes: [string, string | null][]; drawn: Record<string, number> } = await h.call("above");
        const page = "0 path that goes round the lake and back";
        const wanted = now[0].map((n, i) => [`BOX ${n}`, n === n.toLowerCase() ? `part ${n}` : (now[0].slice(i).find((m) => m === m.toLowerCase()) ?? page).replace(/^(?=.$)/, "part ")]);
        const got = boxes.slice(0, wanted.length);
        if (say(got) !== say(wanted.slice(-got.length)) && say(got) !== say(wanted)) wrong.push(`boxes ${say(boxes)}, not ${say(wanted)}`);
        if (drawn["A"] !== undefined && drawn["A"] > 1 && boxes.some(([b]) => b === "BOX A")) wrong.push(`A was drawn ${drawn["A"]} times`);
      }
      const { composing }: State = await h.call("state");
      if (lang !== "none") {
        if (!composing) wrong.push("the composition was ended");
        await h.compose(lang, 2);
        await h.accept(lang);
        await h.language("none");
      }
      await type(h, ".");
      const told = lang === "none" ? "" : WORD[lang].text + WORD[lang].behind;
      return after(h, 10, `trip to ${told}. end`, () => wrong);
    },
  };
  yield {
    name: "an embed is chosen by the block that holds it, and Enter asks for that one's text",
    async run(h) {
      await h.language("none");
      const embed = [ROW, ROW + 4]; // its rows each deeper than the one before
      const chosen = async (keys: string[]): Promise<number[]> => {
        await h.call("setup", { row: ROW - 1, embed });
        for (const key of ["Escape", ...keys]) await (key.includes("+") ? h.call("held", ...key.split("+")) : h.keys([key]));
        await wait(50);
        return ((await h.call("state")) as State).target.blocks;
      };
      await h.call("setup", { row: ROW - 1, embed });
      const HOLDER = 9_999_999;
      const wrong: string[] = [];
      const wants = async (keys: string[], rows: (number | "holder")[]): Promise<void> => {
        const got = await chosen(keys);
        const { rows: all }: State = await h.call("state");
        const wanted = rows.map((r) => (r === "holder" ? HOLDER : all[r]!.block));
        if (say(got) !== say(wanted)) wrong.push(`after ${keys} chosen ${say(got)}, not ${say(wanted)}`);
      };
      await wants(["Down"], ["holder"]);
      await wants(["Down", "Down"], [ROW + 1]);
      await wants(["shift+Down"], [ROW - 1, "holder"]);
      await wants(["shift+Down", "shift+Down", "shift+Down", "shift+Up"], [ROW - 1, "holder", ROW + 4]);
      // the block over it, the one over that, all of the page: every fourth row is a topmost one; the embed goes by its holder
      await wants(["mod+a"], [ROW - 2]);
      await wants(["mod+a", "mod+a", "mod+a"], [ROW - 4]);
      await wants(["mod+a", "mod+a", "mod+a", "mod+a"], Array.from({ length: 50 }, (_, i) => (i * 4 === ROW ? "holder" : i * 4)));
      await wants(["Down", "Down", "mod+a"], [ROW + 1]);
      await wants(["Down", "Return"], [ROW]);
      const { log }: State = await h.call("state");
      if (!log.some((e) => e[1] === "open" && e[2] === `1 ${HOLDER}`)) wrong.push("nobody asked for the text");
      return wrong.join("; ");
    },
  };
  for (const [where, embed, copies, tables] of [["", undefined], [", between tables and beside a quote", undefined, undefined, [ROW - 2, ROW - 1, ROW + 1, ROW + 4]], [", in an embed", [ROW - 2, ROW + 3]], [", in a row with copies", undefined, [ROW - 8, ROW - 1, ROW + 1, ROW + 6]]] as const) yield {
    name: `a hundred changes by chance, here and from elsewhere${where}: all rows look as if drawn anew`,
    async run(h) {
      await h.language("none");
      await h.call("setup", { text: tables ? "a .bold.\n> said ![a](a.png) word" : "a .bold. #tag ![a](a.png) word", at: 4, embed, copies, tables });
      const steps: [string, () => Promise<unknown>][] = [
        ...["x", "period", "space", "Return", "BackSpace", "Tab", "Escape", "Up", "Down", "End", "Home"].map((k): [string, () => Promise<unknown>] => [k, () => h.keys([k])]),
        ...["row above", "row below goes", "text above", "text below", "text at start", "depth", "moved down"].map((c): [string, () => Promise<unknown>] => [c, () => h.call("act", c)]),
        ["high", () => h.call("high", 40 + (chance % 200))],
        ["foot", () => h.call("foot", ...[0, 1].map((side) => [..."AbcDe"].map((n) => (side ? String.fromCodePoint(n.codePointAt(0)! + 10) : n)).filter((_, i) => (chance >> (i + 5 * side)) & 1)))],
      ];
      let chance = 7;
      const done: string[] = [];
      for (let i = 1; i <= 100; i++) {
        chance = (chance * 48_271) % 2_147_483_647;
        const [name, step] = steps[chance % steps.length]!;
        done.push(name);
        const { target }: State = await h.call("state");
        if (!target.caret) await h.keys(["Return"]); // from the selected block back into it
        await step();
        await wait(20);
        if (i % 5) continue; // drawing anew mends what was wrong
        const stale: string[] = await h.call("stale");
        if (stale.length) return `${stale[0]}, after ${done.slice(-5)}`;
      }
      return agree(await h.call("state")).join("; ");
    },
  };
  yield* copies(languages);
  yield {
    name: "a letter and its answer look at no more rows on a long page",
    async run(h) {
      await h.language("none");
      const cost = async (rows: number): Promise<number> => {
        await h.call("setup", { rows, row: rows / 2, tables: [1, rows - 2] });
        return h.call("letterCost");
      };
      const [short, long] = [await cost(200), await cost(2000)];
      return long > short ? `visited ${long} rows instead of ${short}` : "";
    },
  };
  yield* tables();
  yield* guesses();
  yield {
    name: "a saved row counts from its page even inside an embed",
    async run(h) {
      await h.language("none");
      await h.call("setup", { embed: [ROW - 2, ROW + 3] });
      await h.call("foot", ["before"], ["after"]);
      for (const row of [0, ROW, ROW + 4]) {
        const saved = await h.call("rowInSection", row);
        if (saved !== row) return `row ${row} saved as ${saved}`;
      }
      return "";
    },
  };
  yield* answers();
  yield {
    name: "Escape selects the block, letters do nothing, Enter goes back",
    async run(h) {
      await h.language("none");
      await h.call("setup");
      await h.keys(["Escape", "a", "b"]);
      const { target }: State = await h.call("state");
      await h.keys(["Return", "c"]);
      return after(h, ROW, "trip to  endc", () => [(target.caret !== null || target.blocks.length !== 1) && `selected ${say(target)}`]);
    },
  };
  yield {
    name: "a click puts the cursor there",
    async run(h) {
      await h.language("none");
      await h.call("setup");
      await h.click(await h.call("where", ROW - 2));
      await wait(30);
      await type(h, "abc");
      return after(h, ROW - 2, `${ROW - 2} path that goes round the lake and backabc`);
    },
  };

  for (const [how, isBehindTheEnd] of [["", false], [", as text of its own", true]] as const) {
    yield {
      name: `a word that a click overtakes${how}`,
      async run(h) {
        if (!h.engine.startsWith("webkit")) return; // no other takes a word out before it brings it, nor knows such an input
        await h.language("none");
        await h.call("setup");
        await h.call("taken");
        await h.click(await h.call("where", ROW + 1));
        await wait(200);
        await h.call("broughtBack", "word", isBehindTheEnd);
        await type(h, "abc");
        return after(h, ROW, ["trip to word end", `${ROW + 1} path that goes round the lake and backabc`]);
      },
    };

    yield {
      name: `a word whose row goes before it comes back${how}`,
      async run(h) {
        if (!h.engine.startsWith("webkit")) return; // no other takes a word out before it brings it, nor knows such an input
        await h.language("none");
        await h.call("setup");
        await h.call("taken");
        await h.call("act", "page exchanged");
        await h.call("broughtBack", "word", isBehindTheEnd);
        const offered = (s: State): string[] => (s.log.some((e) => e[1] === "homeless" && e[2] === "word") ? [] : ["the word is not offered back"]);
        return after(h, ROW, `${ROW + 1} path that goes round the lake and back`, offered);
      },
    };
  }

  for (const [where, leave] of [["", []], [", no cursor before", ["Escape", "Escape"]]] as const) {
    yield {
      name: `a click, and letters at once, on a busy page${where}`,
      async run(h) {
        if (h.engine === "webkit-fcitx") return; // it stamps the keys by a clock of its own, so nobody can tell their order (G20)
        await h.language("none");
        for (let i = 0; i < 10; i++) {
          await h.call("setup");
          await wait(600); // or it is a double click
          if (leave.length) await h.keys(leave);
          const place = await h.call("where", ROW - 2);
          await h.call("busy", 300);
          await wait(40);
          await h.click(place, [..."abc"]);
          await wait(400);
          const wrong = await after(h, ROW - 2, `${ROW - 2} path that goes round the lake and backabc`);
          if (wrong) return `${wrong} (time ${i + 1})`;
        }
      },
    };
  }

  for (const [what, options] of Object.entries({
    "an ordinary page": {},
    "2,000 rows": { rows: 2000, row: 1000 },
    "20,000 rows": { rows: 20_000, row: 10_000 },
    "100,000 characters": { text: "garden path ".repeat(8334), at: 50_010 },
    "100,000 characters, short pieces on the screen by newlines": { text: `${"garden path ".repeat(40)}\n`.repeat(208), at: 50_010 },
    "100,000 characters without blanks": { text: "gardenpaths-".repeat(8334), at: 50_010 },
  })) {
    yield {
      name: `time of a key: ${what}`,
      async run(h) {
        await h.language("none");
        await h.call("setup", options);
        await wait(300);
        await h.call("timing");
        await h.keys(Array<string>(80).fill("x"), 60);
        await wait(500);
        const times: [number, number][] = await h.call("times");
        const rank = (of: 0 | 1, p: number): number => Math.round(times.map((t) => t[of]).sort((a, b) => a - b)[Math.floor(times.length * p)]! * 10) / 10;
        return `ok: own ${rank(0, 0.5)} (${rank(0, 0.95)}), to painted ${rank(1, 0.5)} (${rank(1, 0.95)}) ms, n=${times.length}`;
      },
    };
  }
}

/** A block that is shown more than once: the letter is drawn at once, the other copies a frame later, and no place is ever
 *  counted in their old text (W14). */
function* copies(languages: readonly Language[]): Generator<Trial> {
  const COPY = ROW + 2;
  const all = { copies: [ROW - 4, ROW - 2, COPY, ROW + 4, ROW + 90] };
  yield {
    name: "a letter doesn't wait for the copies of its row, and they are right a frame later",
    async run(h) {
      await h.language("none");
      await h.call("setup", all);
      const wrong: string[] = [];
      for (const [letter, text] of [["x", "trip to x end"], ["y", "trip to xy end"]] as const) {
        const [now, painted, ...next]: number[] = await h.call("inFrames", letter, text, 3); // on a busy machine it can be the third
        if (now !== 1 || painted !== 1 || !next.includes(5)) wrong.push(`${letter}: ${now} at once, ${painted} in the first frame, then ${say(next)}`);
        await wait(100);
      }
      return [...wrong, await after(h, ROW, "trip to xy end")].filter((w) => w).join("; ");
    },
  };
  yield {
    name: "a fast run of letters, and as many erased: all copies are right",
    async run(h) {
      await h.language("none");
      await h.call("setup", all);
      await type(h, "abcdefghijklmnop", 5);
      await h.keys(Array(6).fill("BackSpace"), 5);
      const right = "trip to abcdefghij end";
      return after(h, ROW, right, (s) => all.copies.map((row) => s.rows[row]!.text !== right && `row ${row} is ${s.rows[row]!.text}`));
    },
  };
  // in the same moment as a letter, and then another letter: [what comes, where the first is typed, its name for the page, the text of the row and all copies]
  const cases: [string, number, string, string][] = [
    ["Undo", 8, "mod+z", "trip to y end"],
    ["Down into the copy", 0, "ArrowDown", "xytrip to  end"],
    ["a click into the copy", 8, "click", "trip to x endy"],
    ["a finger into the copy", 8, "touch", "trip to x endy"],
    ["other sections", 8, "foot", "trip to xy end"],
  ];
  const below = { copies: [ROW - 4, ROW - 2, ROW + 1, ROW + 4, ROW + 90] };
  for (const [what, at, then, text] of cases) yield {
    name: `a letter and in the same moment ${what}`,
    async run(h) {
      if (then === "touch" && h.engine.startsWith("android")) return; // its own keyboard says where the cursor is
      await h.language("none");
      await h.call("setup", { ...(then === "ArrowDown" ? below : all), at });
      const seen: string[] = await h.call("letterAnd", "x", then, COPY);
      const early = then === "mod+z" ? "trip to  end" : at ? "trip to x end" : "xtrip to  end";
      const count = seen.filter((l) => l === early).length;
      await wait(100);
      await h.keys(["y"]);
      const wrong = await after(h, ROW, text);
      return [wrong, then !== "touch" && count < 5 && `only ${count} copies were right when it was done`].filter((w) => w).join("; ");
    },
  };
  for (const lang of languages) yield {
    name: `composing in a row with copies, ${lang}`,
    async run(h) {
      await h.language(lang);
      await h.call("setup", all);
      await h.compose(lang);
      await h.accept(lang);
      await h.language("none");
      await type(h, ".");
      const right = `trip to ${WORD[lang].text}${WORD[lang].behind}. end`;
      return after(h, ROW, right, (s) => all.copies.map((row) => s.rows[row]!.text !== right && `row ${row} is ${s.rows[row]!.text}`));
    },
  };
}

/** A table stands in the place of its text as long as nobody writes in its row (W9). */
function* tables(): Generator<Trial> {
  const TEXT = "| a .b. | c |\n|---|---|\n| 1 | 2 |";
  const ways: [string, string[], number, string][] = [
    ["down into it", ["Down"], ROW + 1, `x${TEXT}`],
    ["up into it", ["Up"], ROW - 1, `${TEXT}x`],
    ["right into it", ["End", "Right"], ROW + 1, `x${TEXT}`],
    ["down through it", ["Down", "Down", "Down", "Down", "End"], ROW + 2, ""],
  ];
  for (const [name, keys, row, text] of ways) yield {
    name: `a table, ${name}`,
    async run(h) {
      await h.language("none");
      await h.call("setup", { tables: [ROW - 1, ROW + 1] });
      const before: State = await h.call("state");
      await h.keys(keys);
      await type(h, "x");
      return after(h, row, text || `${before.rows[ROW + 2]!.text}x`);
    },
  };
}

/** What is off the screen has the height it will have when it is drawn: else the page moves when one scrolls back to it. A little is free: these trials have no fonts of the app. */
function* guesses(): Generator<Trial> {
  yield {
    name: "the height of a table is known before it is drawn",
    async run(h) {
      await h.language("none");
      await h.call("setup", { tables: [ROW - 1, ROW + 1] });
      const heights: [number, number][] = await h.call("guessed");
      await type(h, "x");
      return after(h, ROW, "trip to x end", () => [
        !heights.length && "none is there",
        heights.some(([is, told]) => Math.abs(is - told) > 4) && `is and was told: ${say(heights)}`,
      ]);
    },
  };
}

/** What answers a query stands under its row, with boxes between (W14); one may stand in the place of the query's words. */
function* answers(): Generator<Trial> {
  const words = (n: number): string => `${ROW + n} path that goes round the lake and back`;
  const seen = async (h: Hands): Promise<[string, number][]> => h.call("answer");
  yield {
    name: "an answer under a row: boxes and rows in their order, and nothing moves while one writes",
    async run(h) {
      await h.language("none");
      await h.call("setup", { answer: [ROW + 1, ROW + 4] });
      const before = await seen(h);
      const all = ["trip to  end", "BOX P", "BOX Q", words(1), words(2), words(3), "BOX R", words(4)];
      const deeper = before.slice(1, 4).map(([, left]) => left > before[0]![1]);
      const jump: number = await h.call("high", 90);
      await type(h, "x");
      const after_ = (await seen(h)).map(([is]) => is);
      return after(h, ROW, "trip to x end", () => [
        say(before.map(([is]) => is)) !== say(all) && `stands: ${say(before)}`,
        deeper.includes(false) && `not under the row: ${say(before)}`,
        jump !== 0 && `the row moved by ${jump}`,
        say(after_.slice(1)) !== say(all.slice(1)) && `after a letter: ${say(after_)}`,
      ]);
    },
  };
  yield {
    name: "a box in the place of a row: arrows pass it, its words show when they are asked for",
    async run(h) {
      await h.language("none");
      await h.call("setup", { answer: [ROW + 2, ROW + 4], instead: true });
      const before = (await seen(h)).map(([is]) => is);
      await h.keys(["Down"]);
      const passed: State = await h.call("state");
      await h.keys(["Up", "End", "Right"]);
      const inside = (await seen(h)).map(([is]) => is);
      await type(h, "x");
      return after(h, ROW + 1, `x${words(1)}`, () => [
        say(before) !== say(["trip to  end", "BOX P", "BOX Q", words(2), words(3), "BOX R", words(4)]) && `stands: ${say(before)}`,
        passed.caret?.row !== ROW + 2 && `Down went to row ${passed.caret?.row}`,
        say(inside.slice(0, 3)) !== say([words(1), "BOX P", "BOX Q"]) && `with the cursor in it: ${say(inside)}`,
      ]);
    },
  };
  yield {
    name: "a website on a phone: twelve levels down a line still has words in it",
    async run(h) {
      // the sheets of a website, in the order of crates/doors/src/publish.rs
      const sheets = ["ui/src/shell/look.css", "ui/src/surface/glass/glass.css", "ui/src/shell/print.css", "crates/doors/src/site.css"];
      const style = sheets.map((sheet) => fs.readFileSync(`${import.meta.dirname}/../../${sheet}`, "utf8")).join("\n");
      const rows = Array.from({ length: 13 }, (_, depth) => `<div class="row open" style="--depth:${depth}" dir="ltr">${"some words ".repeat(9)}</div>`);
      const text = `<body class="print-sheet site"><nav></nav><main><div class="cm-content">${rows.join("")}</div></main></body>`;
      const { narrowest, over }: { narrowest: number; over: number } = await h.call("phone", style, text);
      if (narrowest < 130 || over > 0) return `a line has ${narrowest}px for its words, and ${over}px stand over the edge`;
    },
  };
}
