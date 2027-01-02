icon:: 🗄️

- # Safety and command line
- ## Files, backups, and older versions
	- Your notes are ordinary `.md` and `.org` files. Tine saves automatically as you write and keeps a recovery log on this device so almost all typed words survive a crash (at most the last fraction of a second before a sudden stop may be lost).
	- Tine makes automatic backups of your notes (not `assets/`) after opening a graph and once a day when something has changed (configure how many to keep in Settings). Open **Show the backups of this graph** from Settings or `Ctrl+Shift+P` to inspect or restore pages (Undoable in one step), settings, or looks.
	- Open **Older versions…** from a page's menu or `Ctrl+Shift+P` to compare saved versions side by side, copy parts, restore an older version, or empty the page's history. Emptying history does not touch backups, trash, or Undo.
	- Open **Deleted pages and files…** to see and restore deleted pages; they lie in `logseq/.recycle` in the graph's folder (files whose original path is unknown can be copied out manually).
	- Privacy: Tine sends no report, statistics, or note text anywhere on its own. Error messages you copy may name a page, file, or part of a broken query — look before you share them.
- ## Command line (`tine-next`)
	- Run `tine-next --help` for every command and option (including `--rev`, `--author`, `--run`, and `--json`), or `tine-next --version` for the version. Pass `-g GRAPH`, set `TINE_GRAPH`, or run inside a graph folder.
	- The walk below runs against **this Guide's own graph** so your own notes are never touched, and uses `&&` so it stops at the first error.
	- Reading walk:
	  ```sh
	  GRAPH={guide}
	  tine-next -g "$GRAPH" status &&
	  tine-next -g "$GRAPH" doctor &&
	  tine-next -g "$GRAPH" pages &&
	  tine-next -g "$GRAPH" page show "Guide" &&
	  tine-next -g "$GRAPH" search "outline" &&
	  tine-next -g "$GRAPH" refs "Guide" &&
	  tine-next -g "$GRAPH" query "(task TODO)" &&
	  tine-next -g "$GRAPH" query "@block and task = 'TODO'" --tql
	  ```
	- When a Guide window is open, `tine-next -g "$GRAPH" page current` prints the active page and its `tine://` link.
	- Writing walk (stops on any error; it removes the page that it makes, and leaves one line on today's page of this Guide):
	  ```sh
	  GRAPH={guide}
	  tine-next -g "$GRAPH" add "A note from the terminal" --journal &&
	  tine-next -g "$GRAPH" journal today &&
	  tine-next -g "$GRAPH" page create "Guide CLI Scratch" &&
	  tine-next -g "$GRAPH" add "Draft note" --page "Guide CLI Scratch" &&
	  tine-next -g "$GRAPH" page rename "Guide CLI Scratch" "Guide CLI Scratchpad" --yes &&
	  tine-next -g "$GRAPH" prop set --page "Guide CLI Scratchpad" status draft &&
	  tine-next -g "$GRAPH" page delete "Guide CLI Scratchpad" --yes
	  ```
	- When Tine is closed, `tine-next serve "$GRAPH"` keeps a graph ready, so that commands answer faster. Stop it with `tine-next serve "$GRAPH" --stop`.
- Back to [[Guide]].
