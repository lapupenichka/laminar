# laminar

A desktop app with a local proxy between Claude Code and the Claude API. It captures requests,
shows them, compares them, and rewrites the prompts on their way out. Rust, Tauri 2, React.

This file is about working on laminar's code. To *use* laminar, for example to look at or change
what Claude Code sends, run `laminar-cli guide` and follow it.

## Layout

| Path | What |
| --- | --- |
| `crates/laminar-core` | The engine: proxy, capture, SSE, prompts, rules, diffs, redaction. No UI, no Tauri. |
| `crates/laminar-cli` | `laminar-cli`, the command line for AI agents. It talks to the running app. |
| `src-tauri` | The desktop shell, and the thin `main` of `laminar-cli` (`src/bin`). |
| `src` | The interface: React, TypeScript, Tailwind, zustand. |
| `tests` | Tests of the interface's logic, run by Node itself. |

Good places to start in the engine: `engine.rs` (state and all operations; in `engine/`: the
server, the capture of one exchange, the answers about it), `prompts.rs` (finds the system prompts
and splits them into sections), `edit.rs` (turns an edited text into a rule), `rewrite.rs` (applies
the rules), `details.rs` (the marks that a rule has in place of one chat's folders and date),
`control.rs` (how `laminar-cli` gets in).

In the interface: `src/lib/store.ts` (what the engine told us), `src/lib/draft.ts` (rules that are
not saved yet), `src/views` (a file or a folder for each page), `src/components/ui.tsx` (buttons,
fields, alerts: use these instead of new ones).

## Commands

```sh
npm ci                    # once
npm run tauri dev         # the app, with hot reload
npm run tauri build       # installers in target/release/bundle/
```

Before you call a change done:

```sh
cargo fmt --all
cargo clippy --workspace --all-targets
cargo test --workspace
npm run typecheck
npm test
```

The end-to-end tests start a real engine with a stand-in for the API. They need no network and
no key.

## Trying it out

The user's own laminar may be running on `127.0.0.1:8788`, and their chats go through it. Leave it
and its config alone and start a separate copy:

- `LAMINAR_LISTEN=127.0.0.1:18788` and `LAMINAR_CONFIG=<a temporary file>`.
- `npm run tauri dev -- --config '{"identifier":"dev.laminar.test"}'`. With the same identifier the
  second copy only brings the first window to the front and quits.
- `LAMINAR_UPSTREAM=<a local mock>`, unless the user agreed to send requests to the real API.
- Without a window: `cargo run -p laminar --bin laminar-cli -- serve`.

`laminar-cli` finds a copy by its config file, so give it the same `LAMINAR_CONFIG`. Look at
changes of the interface on screen, in both themes and both languages.

## Rules of the house

- **What goes upstream is changed only by the user's rules.** Everything else in a request is
  passed on byte for byte.
- **Secrets stay in the engine.** Whatever goes to a front-end, an export or the log passes
  through `redact.rs` first.
- **`control.rs` can't change the listen address or the upstream**, and must not learn to: every
  request carries the user's credentials to that upstream.
- **Captured traffic is never written to disk** unless the user exports it.
- **The config belongs to the engine.** Change it through `Engine` (`save_config`, `edit_prompt`,
  `set_flags`, `reconfigure`). Every change of the presets, the overrides and the settings gets a
  new `rev`; `save_config` wants to know from which one the new config was made. The interface
  merges changes made elsewhere into an unsaved draft (`src/lib/merge.ts`). Old config files have to
  keep loading.
- **Types cross to TypeScript by hand.** `src/lib/types.ts` mirrors the serialized Rust types; change
  both together.
- **Texts of the interface** are in `src/i18n/en.ts` and `src/i18n/ru.ts`. Every key is in both.
- **`crates/laminar-core/src/SKILL.md`** is what laminar teaches AI agents. A test runs every command
  in it. Keep it short: agents pay for each line.
- `laminar-cli` never asks questions, prints plain text or `--json`, cuts long answers and says how
  to get the rest, and its errors say what to do next.
- laminar runs on Windows, macOS and Linux. Paths, shells and window controls differ; look for
  `cfg!` and `platform.ts`. Dropped files come from the page's own events on Windows and macOS and
  from Tauri's on Linux (`dragDropEnabled`), where the page isn't told about files.
- No comments in the code, doc comments included: names and tests have to say it. The help texts of
  `laminar-cli` are in attributes (`about = "…"`, `help = "…"`). No dead code.

The README is two files with the same sections: `README.md` in English and `README.ru.md` in Russian.
Change both. Each has pictures in its own language: `docs/<name>.png` and `docs/<name>.ru.png`.
