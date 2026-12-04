<!-- Generated from tmtroot/readme.tmt. Edit that, then `tomet-convert .`. -->

# Immermemo

A local-first mobile note application for writing [Tomet](https://github.com/tomet-lang/tomet) (`.tmt`) notes, synced over git without git ever touching the folder the user sees.

## Why this exists

Git sync on mobile runs into two problems: cloud file providers (iCloud Drive, Google Drive) don't get along with `.git`'s pile of small files, and a raw text merge on conflict forces the user into a resolution UI no phone screen has room for.

Immermemo's answer to both: the git repository lives in the app's private storage, entirely separate from the folder the user's notes are visible in (`crates/sync`); and conflicts are resolved at the AST level, not the text level, so most concurrent edits never conflict at all -- the ones that do get written back into the note itself as a `@mobile.conflict` element instead of a duplicated file or a merge-marker mess (`crates/merge`, `vocab/mobile.vocabulary.tmt`).

## Key Features

- **Local-first & User-owned**: Notes are plain `.tmt` files. No vendor lock-in, fully editable with any standard text editor or Tomet tool.
- **AST-Level 3-Way Merge**: Conflict resolution is deferred into `@mobile.conflict` syntax blocks inside the note, preserving the user's flow without blocking writes.
- **Silent Git Sync**: Background git repository in private storage keeps sync reliable with cloud sync providers.
- **Fast Search & Indexing**: SQLite-backed metadata and content index for instant retrieval.
- **Rich Text Editing**: Distraction-free editing experience while preserving strongly-typed markup semantics.

## Repository Layout

```
immermemo/
├── crates/
│   ├── sync/    # git2-backed vault sync
│   ├── merge/   # AST-level three-way merge
│   ├── index/   # SQLite-backed note index for listing and search
│   └── vault/   # vault/note/credential domain logic, UI-agnostic
├── vocab/
│   └── mobile.vocabulary.tmt   # @mobile.conflict vocabulary
└── app/         # The app: desktop + Android, Slint UI
```

## Development

```sh
nix develop         # enters the dev shell (or use direnv)
just avd-create     # First time only: create AVD (Pixel 6, API34, x86_64)
just emulator       # Launch emulator
just run            # Build -> install -> launch on device
```

### Useful Recipes

- **\`just logs**: Tail logcat output from running app
- **\`just screenshot \[path\]**: Capture device screen
- **\`just stop**: Force-stop the app
- **\`just emulator-stop**: Terminate emulator

