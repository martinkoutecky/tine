icon:: 🧮

- # Math and calculations
- ## Live calculator
	- Start a fenced `calc` block (three backticks followed by `calc`, or choose **Calculation** from `/`). Each line shows its result (or an error mark) beside it, variables carry down, `last` holds the previous result, `%` is percent, and clicking any result copies it.
	- ```calc
	  price = 120
	  price * 21%
	  last + price
	  ```
- ## Offline LaTeX formulas
	- Wrap inline math in `$...$` and display math on lines of its own in `$$...$$` (or use `#+BEGIN_EXPORT latex`). Formulas render offline with KaTeX and support chemistry via `\ce{...}`.
	- Inline formula: the hypotenuse satisfies $a^2 + b^2 = c^2$, and water is $\ce{H2O}$.
	- Display formula with a manual equation tag:
	  $$
	  \sum_{k=1}^{n} k = \frac{n(n+1)}{2} \tag{1}
	  $$
	- What is not typeset: equations do not get automatic numbering — write `\tag{1}` yourself. Unsafe commands (`\href`, `\url`, `\includegraphics`, `\htmlData`) stay plain text, `\def` macros apply only inside their own formula, and formulas inside `{{cloze ...}}` stay plain text.
- ## Pictures and links
	- Paste, drop, or choose a picture via `/Insert a picture or file`. Resize it by dragging its bottom-right grip or from its right-click menu (25%, 50%, 75%, 100%, or own size). Click a picture to view it large, or remove it (its file goes to trash too if no other page uses it).
	- Plain `http`, `https`, and `mailto` links open in your browser or mail app; unsafe schemes such as `javascript:` are refused, and other links show the full address and ask before opening.
- Back to [[Guide]].
