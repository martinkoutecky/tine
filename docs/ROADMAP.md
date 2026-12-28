# Roadmap

*Written by Claude (Opus 5.5), read and approved by Martin. Version status last updated 2026-12-28.*

This page says where Tine is going as Martin sees it today. It is not a promise: it changes whenever the plan
changes, and this file's git history shows every change. Each issue with a planned version carries it as a
GitHub milestone, so the issue lists linked below are always current.

Tine has three lines. **Stable** is what most people run. **Beta** is the next version, for testers.
**Development** is where new work lands first; only Martin runs it day to day. While we work through the open
reports for 0.10, Betas are made straight from development, often, with whatever is ready.

## 0.9: stable now

Stable since 16 November. It brought git sync on phones and computers, **Changed since you last looked**, encrypted
quick-share links, margin comments, and page saving tested against a published storage model.

[Issues planned for 0.9](https://github.com/martinkoutecky/tine/milestone/4)

## 0.10: in Beta now

Beta since 17 November; the fourth Beta is of 28 December.

- **The CodeMirror editor becomes the default.** It shows formatting as you type; Martin has used it daily
  since early November. The classic editor stays: **Settings → Editor → Advanced → Use classic editor**. If you
  switch back because something in the new editor is wrong, please report it: the plan is to retire the
  classic editor.
- **Margin comments, second round**: threads that collapse, next and previous comment, an "on click" mode,
  and layouts for narrow windows and phones.
- **Right-to-left languages**, Persian first ([#823](https://github.com/martinkoutecky/tine/issues/823)).
- Many smaller changes, for example a Logseq-style properties panel ([#920](https://github.com/martinkoutecky/tine/issues/920)) and several keys for one command
  ([#878](https://github.com/martinkoutecky/tine/issues/878)).

[Issues planned for 0.10](https://github.com/martinkoutecky/tine/milestone/5)

## 0.11: plugins

Plugins come first, because they let people add what they need without waiting for us. One release with everything
they need, so that "Tine has plugins" means it when it is announced: a much wider plugin API
([#790](https://github.com/martinkoutecky/tine/issues/790)), plugins that draw a whole view of the graph (for example columns, or a graph view,
[#183](https://github.com/martinkoutecky/tine/issues/183)), a plugin and theme store ([#822](https://github.com/martinkoutecky/tine/issues/822)), and a keyboard-shortcut engine shared with plugins ([#284](https://github.com/martinkoutecky/tine/issues/284), discussion
[#383](https://github.com/martinkoutecky/tine/discussions/383)).

What you want plugins to do is collected in discussion
[#728](https://github.com/martinkoutecky/tine/discussions/728); every request there gets an answer from the design.
Apart from plugins, 0.11 takes only small things and things that belong with them. The classic editor goes away in 0.11.

[Issues planned for 0.11](https://github.com/martinkoutecky/tine/milestone/6)

## 0.12: what moved behind plugins

These were planned for 0.11 until 23 December. They are still planned, after plugins:

- **MCP, first version**: agents can read and write your graph through the Model Context Protocol, with the
  same commands and the same safe save path as the `tine` command line. Off by default; you switch it on per
  graph on each device ([#109](https://github.com/martinkoutecky/tine/issues/109)).
- **Conflict review**: when two devices changed the same page, Tine shows the merged outline before you apply
  it ([#901](https://github.com/martinkoutecky/tine/discussions/901)), and conflicts can be resolved from the command line
  ([#902](https://github.com/martinkoutecky/tine/issues/902)).
- **Git sync**: merging when two devices both have new commits, and sync over ssh on computers
  ([#1048](https://github.com/martinkoutecky/tine/issues/1048)).
- **The rest of the written model of what pages, journals, names and renames mean**
  ([conceptual model](conceptual-model/SPEC.md)). The first parts are in 0.10.

[Issues planned for 0.12](https://github.com/martinkoutecky/tine/milestone/7)

## Later

- **Shared graphs**: several people writing one graph (who wrote what, what each person sees). One design
  discussion covering the related issues.
- **Supertags**, after plugins.
- [Everything else that is open](https://github.com/martinkoutecky/tine/issues?q=is%3Aissue+is%3Aopen+no%3Amilestone):
  no version yet. That is not a no; a no is said on the issue.

## How choices are made

Logseq's behaviour is the default, and a difference from it is a decision someone can name. When two good
defaults pull against each other, Martin decides. A feature some people don't need but others rely on is
something those people can switch off, rather than something removed. Speed matters at every step: each
operation should cost as little as it fundamentally can.

Martin does not read Tine's code; Claude and other AI models write and review it, against these rules and a
checklist each change is reviewed against. Keep backups of your graph (git, or a copy of the folder).

## How this page is kept

Claude updates it at every Beta release and whenever Martin changes what a version contains. The per-issue
detail lives in the milestones, not here.
