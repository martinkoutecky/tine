# Formulas, column totals and the calculator

Spec chapter 09 ("Formulas" and the Exact lines on columns); chapter 03 ("A calculator").

| File | What it shows |
|---|---|
| `expressions.json` | An expression, the row it is worked out for, the result. `row.properties` are the block's `name:: value` lines; `state`, `priority`, `tags`, `scheduled`, `deadline`, `page` are its built-in columns. Dates in `row` are days. `formulas`: other named formulas of the same view. |
| `stored-lines.json` | An expression and how it stands after `tine.formula.<name>::` in a file; reading undoes it. |
| `filters.json` | `tine.filter` over three rows (each key a column), and the rows that stay, named by `item`. |
| `column-totals.json` | A column's cells, the function, the total. |
| `calculator.json` | Lines of a `calc` block and the result beside each; `null`: nothing is shown; `error`: the line is marked. |
