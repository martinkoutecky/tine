# Tine Next

This branch is an attempt to write [Tine](https://github.com/martinkoutecky/tine) again from scratch: a fast, local outliner that reads and writes the same Markdown and Org files as Logseq. If it works out, it becomes the next Tine.

**It is not released yet.** A first preview for Linux, Windows and macOS is being prepared. There are no instructions for building it here yet either; they come with the preview.

- It is written by AI agents. They worked from a description of what Tine does for its user, without reading the code of today's Tine (except for its style sheets, so that it looks the same). Martin Koutecký decides what Tine should do and tries it out. He doesn't read the code, and no other human has reviewed it.
- It is young and can lose text. If you try it, keep backups, or use a copy of your notes.
- It is a separate program ("Tine Next") with its own settings. It opens the same folders, and your files stay ordinary Logseq files.
- What is here is a copy of the code as it stands, updated from time to time. Pull requests against this branch can't be taken yet. Questions and impressions are welcome in the [discussions](https://github.com/martinkoutecky/tine/discussions).

| Folder | What it holds |
|---|---|
| `crates/` | The core, in Rust: pages, edits, queries, saving |
| `app/` | The desktop program around it (Tauri) |
| `ui/` | The window (TypeScript, SolidJS, CodeMirror) |
| `lsdoc/` | The parser for Logseq's Markdown and Org, from [its own repository](https://github.com/martinkoutecky/lsdoc) |
| `words/`, `guide/` | The texts of the interface and the Guide |
| `tests/`, `sim/`, `fixtures/`, `perf/`, `tools/` | Tests, a simulator of disks and crashes, example files, measurements |

License: AGPL-3.0, like Tine. Licences of what is bundled are in `licences/`.
