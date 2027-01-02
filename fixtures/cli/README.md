# The command line

Spec chapter 16. `cases.json` lists commands. Each starts from a fresh copy of the graph it names (`graph/`,
`graph-org/`) and runs as `tine -g <copy> <args>`; no window and no server runs. `<GRAPH>` is the copy's path.

- `exit`: the exit code.
- `stdout`: the whole standard output; `stdout_starts`, `stderr_starts`: its beginning. Messages after the code are free.
- `json`, `stderr_json`: fields the one-line JSON must hold (it may hold more; lists must hold at least these entries).
  `names_include`: page names that must be listed.
- `files_after`: the whole content of these files afterwards; `null`: the file is gone. `recycled`: a file that must now
  lie in `logseq/.recycle/`.
- `before`: commands run first; `<FP2>`, `<FP3>` are marks taken from their output.
- `<REV>` stands for the page's revision and `<FP>` for a block's mark, whatever they look like. Lines that continue a
  block stand indented under its text; the number of leading spaces on them is not compared.
