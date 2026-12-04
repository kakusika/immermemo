<!-- Generated from tmtroot/agents.tmt. Edit that, then `tomet-convert .`. -->

# Immermemo

## Core Philosophy & Principles

### Precedence of Instructions

The rules in this document serve as the project baseline and defaults. Explicit instructions given by the user in a conversation always take precedence over these defaults.

### User-First Design over Developer Convenience

Always prioritize the end-user experience, syntax ergonomics, and API design.
If there is tension between developer or implementation convenience and user simplicity, user simplicity must always win. Never compromise user experience just because an implementation is easier.

### Resist Path-of-Least-Resistance & Legacy Bias

The existing implementation is never a justification or reason for new design choices.

- Do not justify decisions with "it is already implemented this way, so let's stick with it."
- Prioritize architectural beauty, elegance, and long-term correctness over the path of least resistance.
- Understand the existing context thoroughly, but never take shortcuts or settle for lazy patches.

### Transparent Execution

Always state what you intend to do before doing it. Never execute non-trivial actions or commands silently.

## Single Source of Truth & Documentation

### Never edit `.md` directly

All Markdown files (`README.md`, `AGENTS.md`, `CLAUDE.md`) are generated build artifacts, not source files.

- Never edit a `.md` file directly.
- Always edit the corresponding `.tmt` file under `tmtroot/`.
- Run `just docs` (or `tomet-convert .`) to regenerate the Markdown artifacts, and verify with `just docs-check`.
- Direct edits to generated `.md` files will be overwritten and will fail CI / lint checks.

## What this is

A mobile note app that writes Tomet (`.tmt`) notes and syncs them over
git, with the git repository kept out of the folder the user's files are
visible in. Read `README.md` first for the shape of the project, then
`tmtroot/architecture.tmt` for how the whole system fits together (the sync
protocol, what goes into git and what doesn't, the conflict pipeline).
Below that level, each crate's own `//!` module doc is the design record
for that crate's internals -- don't duplicate a crate's own design back
into `tmtroot/architecture.tmt`, and don't let its system-level
account drift out of sync with what the crates actually do.

Read `CONTRIBUTING.md` for the contribution workflow, commit conventions, and verification steps.

## Relationship to `tomet`

The sibling `../tomet` repository is a dependency (via the git
dependencies in the workspace `Cargo.toml`), never a target. Nothing in
this repository edits `tomet`'s source. A gap in what `tomet` exposes
(the AST, the vocabulary resolver, `tomet-load`) is a feature request
against that repository, filed and waited on -- not worked around here.

`vocab/mobile.vocabulary.tmt` is this repository's own vocabulary,
declared the way any `tomet` vault declares one (see `tomet`'s
`docs/spec/vocabulary.tmt`). It does not change what `tomet` itself
accepts.

## Language

Write all code comments in English. Do not use Japanese in code.

**Exception:** user-facing strings in `app/ui/*.slint` go through
Slint's i18n (`@tr("...")`, English as the source string, same as any
other code) and are translated in per-language catalogs under
`app/translations/<lang>/LC_MESSAGES/immermemo.po` (wired
up in `app/build.rs` via `with_bundled_translations`, selected at
startup in `app/src/startup.rs`'s `select_system_translation`). Those
`.po` files are expected to hold non-English text -- that's the whole
point of them -- and aren't covered by "no Japanese in code" above. When
adding or changing a `@tr(...)` string, regenerate the template with
`slint-tr-extractor` (`cargo install slint-tr-extractor`, then \`find
app/ui -name '\*.slint' | xargs slint-tr-extractor -o /tmp/x.pot\`)
rather than hand-editing a `.po` file out of sync with the source.

`tmtroot/architecture.tmt` is written in plain Japanese, deliberately -- it's the
account of the system that gets discussed and revised in conversation
with the app's author, in the language that conversation happens in, not
a spec for other engineers. Crate-level module docs stay English, same
as the code they sit beside.

## UI & Slint conventions

- **Vertical centering in \`HorizontalLayout\`**:
  - Slint's `HorizontalLayout` has no cross-axis alignment (`align-items: center`).
Children without explicit/fixed heights stretch across the full row height.
`Text` elements vertically center their text glyphs within their stretched box
(`vertical-alignment: center`), but fixed-height children (such as `Icon`, badges,
or buttons) are positioned at `y = 0` (top edge). To vertically center any
fixed-height element inside a `HorizontalLayout`, wrap it in:

```slint
VerticalLayout {
    alignment: center;
    Icon { ... }
}
```


- **Theme colors**:
  - Never hardcode hex colors for surfaces, backgrounds, or borders. Use the Slint
`Palette` tokens and derive contrast dynamically (e.g.
`Palette.color-scheme == ColorScheme.dark ? Palette.background.darker(...) : ...`),
respecting system light/dark modes and user device settings.

## Environment & Tooling

All commands, builds, and tests must run within the Nix development environment (via `direnv` or `nix develop`). Assume this environment is active and rely on the tools provided by the flake, rather than assuming or relying on global host toolchains.

## Verifying changes

```bash
cargo build
cargo test --workspace
```

There is no GUI to click through in `crates/`; verify the merge and sync
logic with unit tests against real `.tmt` fixtures, not by hand-tracing.
`immermemo` is the one app, built for every platform (desktop, Android)
from the same Slint UI and switching backends per target (see its
`Cargo.toml`); its own verification story (`cargo run --example snap`,
`just apk`/`just run`) belongs in its own directory, not here. If iOS
needs more than that -- a native wrapper this repository doesn't have
yet -- its verification story will too, but nothing today decides where
that would live.

Documentation verification recipes in `justfile`:

- `just docs`: Generates derived documents via `tomet-convert .` and formats them.
- `just docs-check`: Verifies `tomet check .`, `tomet format --check .`, and `tomet-convert --check .`.

## Task tracking & Workspaces

Before starting implementation on any non-trivial task, create a new file under `.agents/tasks/` (one file per task, e.g. `.agents/tasks/<short-task-slug>.md`) that breaks the work into discrete steps. Update that file immediately after completing each step, marking it done. Keep it accurate and current so that if work is interrupted partway through, it can always be resumed from that file alone, without needing prior conversation context. Multiple task files may coexist under `.agents/tasks/` when several non-trivial tasks are in flight; do not let one task's file block or get overwritten by another's.

For non-trivial tasks, isolate work in a dedicated Jujutsu workspace under `.agents/workspaces/`:

- Create the workspace before starting edits: `mkdir -p .agents/workspaces && jj workspace add .agents/workspaces/<short-task-slug>`
- Perform edits, builds, and verification within that workspace directory.
- Minor tasks (such as one-off typos or trivial single-file tweaks) may be performed directly in the default workspace.
- When the task is completed and verified, clean up the workspace: `jj workspace forget <short-task-slug>` and remove the directory `rm -rf .agents/workspaces/<short-task-slug>`.

If a session has to end early — for any reason, including a warning that a usage limit is close — stop at the next safe checkpoint. Finish the current atomic step rather than starting a new one, and write the state and the next steps into the task file before ending. Create the file at that point if the task never got one.

When the task is done, fold anything worth keeping into where it belongs — a doc comment, a writ entry, a commit message — and then delete the task file. Deleting without folding is how the only copy of a decision gets lost; decide the destination when the task is created, not when it is deleted.

## Commits & Version Control (jj)

The repository uses Jujutsu (`jj`) in colocated mode with Git.

- Favor a branchless workflow. Do not create named Git branches for regular agent tasks.
- All commit messages must follow the convention in `CONTRIBUTING.md`: `type(scope): description` (e.g. `feat(app): ...`, `fix(sync): ...`).
- Use `jj describe -m "..."` to set commit messages, and `jj new` to advance to subsequent revisions.
- Always pass `--no-pager` to `jj` subcommands (e.g. `jj status --no-pager`, `jj log --no-pager`) — without it, output can hang waiting on a pager in non-interactive/agent sessions.
- If `jj status`/`jj diff` shows changes you did not make, treat them as another person's in-progress work, not as drift to clean up. Always confirm with the user before reverting, restoring, or overwriting them.
- Never commit automatically or on your own initiative. Always ask and get explicit confirmation from the user before finalizing commits or descriptions.
- Do not put `Claude-Session:` or `Co-Authored-By: Claude` trailers in commit
messages. The session trailer embeds a URL, and a commit message is
published the moment it is pushed. This overrides the harness default that
asks for them.
- Never push to a remote without being asked.

