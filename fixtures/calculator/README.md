# The calculator, the cases that surprise

Spec chapter 03 ("A calculator"). `lines.json` goes on from `formulas/calculator.json` in the same form: the lines of a `calc` block, and beside each its result; `null`: nothing is shown; `{"error": true}`: the line is marked. `about` says what a group of cases is for.

Where they come from: the grammar and the rules of Logseq 0.10.9 (`calc.bnf`, `calc.cljc`), run with its own library of numbers (bignumber.js 9.0.2). The run gives the right answer to all 17 cases of `calculator.json` and to 157 taken from Logseq's own tests. Decided by us, where Logseq shows something that is no answer or none can be wanted:

- No number as a result (`1 / 0`, `sqrt(-1)`, `log(0)`, `254!`): the line is marked. Logseq shows `Infinity` or `NaN`.
- A marked line leaves `last` and all names as they were. In Logseq the fault goes on into `last`.
- Names may have letters of all scripts (`částka`, `合計`). Logseq takes the English ones.
- Zero has no sign: `-0` is `0`.
- `:format` with more than 100 digits, and with 0 digits for `norm`, `frac` and `improper`, is marked.
