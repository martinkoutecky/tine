# Contributing to Tine

Thanks for your interest. Tine is a **single-maintainer project**, and the way it
takes contributions is deliberately a little unusual — please read this before
opening a pull request.

## The most valuable contributions

1. **Testing on your setup and reporting back.** Tine targets Linux (primary),
   macOS, and Windows, across many distros, GPUs, and Logseq graphs. Real-world
   reports — "it won't start on Wayland + NVIDIA", "this `.org` page loads
   read-only", "rename mangled a `#tag` inside a URL" — are genuinely the highest-
   value thing you can send. Use the **bug report** form; for a startup/crash
   problem, a `TINE_DEBUG=1` log (see the README) is usually enough to diagnose it.
2. **Feature requests and design proposals.** See below — for Tine, a well-described
   proposal *is* the contribution.
3. **Weighing in on other people's feature requests.** See
   [How feature requests get accepted](#how-feature-requests-get-accepted).

## How feature requests get accepted

A new feature request starts with the label `feedback-wanted`. Anyone can help it
along by commenting that:

- you'd like the same problem solved, and/or
- you agree with a particular way of solving it: the one in the original post, or one
  suggested in the comments. The same problem can often be solved in several ways, so
  saying which one you prefer helps.

A 👍 on the post helps too. Disagreement is just as useful: if you think a request,
or a proposed way of doing it, is a bad idea, say so and why.

Once a request has enough support it gets `issue-accepted`, which means it will be
built (without a promised date). Requests to match Logseq usually go straight in; just
say how Logseq does it. A request can also be accepted directly when it plainly makes
sense.

**The easiest way to help:** look through the
[open `feedback-wanted` issues](https://github.com/martinkoutecky/tine/issues?q=is%3Aissue+is%3Aopen+label%3Afeedback-wanted)
and say what you think. That is what moves them.

## Helping with your own AI assistant

If you use an AI assistant (Claude Code, Codex or similar), it can do work that saves Tine a lot of effort. The most
useful things, in this order:

1. **Reproduce a bug.** Have it build the smallest made-up graph that shows the problem, and write down the exact
   steps. Then follow those steps in Tine yourself and check that the problem really appears. Attach the graph as a
   `.zip`.
2. **Find out what Logseq does.** For a "Logseq does this differently" report, have it find the place in
   [Logseq's source](https://github.com/logseq/logseq) that decides the behavior, and link to it.
3. **Write a proposal.** Have it read [`docs/PRINCIPLES.md`](docs/PRINCIPLES.md) and the
   [decision records](docs/adr/) first, and then draft the points listed under
   [propose, don't patch](#how-code-changes-work-here-propose-dont-patch).

Three requests:

- **Say what was tried and what is a guess.** "I followed these steps in 0.9.3 on Windows" is worth more than a page
  of likely causes.
- **Keep it short,** and search the existing issues first.
- **Keep your notes private.** Use invented content in the sample graph, never your real pages. Remember that an online
  assistant sees whatever you let it read.

Please don't send the code it writes; the section below explains why.

## How code changes work here: propose, don't patch

**Tine does not merge externally-written code into the app.** Instead of a code PR,
open an issue that describes the change as a **specification**:

- the problem / desired behavior,
- the key **design decisions** (where data is stored, what the format is, how it
  behaves at the edges, how it interacts with Logseq round-tripping),
- and how Logseq does it, if it mirrors a Logseq behavior.

Tine's AI agents then implement it under the maintainer's direction (see
[`docs/PRINCIPLES.md`](docs/PRINCIPLES.md)), and the proposal's author is credited.

**Why this way?** Tine reads and writes your real notes with your filesystem
privileges, and a single maintainer cannot honestly security-review arbitrary
incoming code. Reviewing a *human-readable design* is tractable in a way that
reviewing an obfuscated diff is not — a risky decision ("cache rendered notes to a
world-readable file") is visible in a spec. It also keeps provenance clean and
leaves an auditable trail of *why* (see [`docs/adr/`](docs/adr/)). The honest limit:
this shrinks the attack surface to design decisions a maintainer can read and
reason about — it does **not** make every security-relevant choice obvious, so
proposals touching the **filesystem, network, credentials, or config** get extra
scrutiny. Flag those explicitly.

The trade-off is real: a perfectly good patch you wrote still has to be
re-described and re-implemented, which is slower and gives the contributor's code
itself no direct path in. For a project whose bottleneck is maintainer review time,
that's the honest order of things.

### The exception: docs and trivial fixes

Documentation fixes, typos, and other **non-code** changes can come straight in as
an ordinary pull request — use the PR template.

### Interface checks

`npm run check:window` checks the window code's module boundaries (`.dependency-cruiser.cjs`; also part of
`npm test`). `scripts/check-crate-api.sh` checks each listed crate's public interface against its
`crates/<crate>/public-api.txt`, the raw-material rules in `scripts/arch/` and the bans in `clippy.toml`; its
header says how to install the one tool it needs and when to run it with `--bless`. The raw-material rules see
the target of a `pub use` re-export, but not a `pub extern crate`, not the items inside a re-exported module,
crate or glob of another crate, and not which target belongs to which of two re-exports printed at one path.

## Licensing

Tine is licensed **[GNU AGPL-3.0-only](LICENSE)**. By contributing — whether a
proposal, a docs PR, or a rare accepted patch — you agree your contribution is
licensed under AGPL-3.0 (inbound = outbound). There is **no CLA**. If you like, sign
off your commits (`git commit -s`, a [DCO](https://developercertificate.org/)
`Signed-off-by` line); it's welcome but not required.

## Why things are the way they are

The architecture (Tauri/WebKitGTK over Electron, a pure-Rust core, in-browser WASM
parsing, the data-safety invariants, operating directly on the Logseq format) is
documented as short decision records in **[`docs/adr/`](docs/adr/)**. If a proposal
runs against one of those, that's worth saying out loud in the issue.
