# Colours of code

Spec chapter 03 ("Code": "See it coloured for its language").

| File | What it shows |
|---|---|
| `names.json` | What stands behind the fence, and the language it means by its name in `@codemirror/language-data` 6.5.2; `null`: none, the code stays plain. |
| `pieces.json` | A piece of code and its coloured stretches: `from` and `to` in units of a JavaScript string, `kind` as `classHighlighter` of `@lezer/highlight` 1.2.5 names it. What is in no stretch has the colour of the text. |

Made by running these libraries. If a later version of them colours a piece otherwise, the file may follow it; `names.json` is ours.
