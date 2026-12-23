# laminar

**English** · [Русский](README.ru.md)

**See exactly what Claude Code sends to the Anthropic API, and change it if you want to.**

laminar is a desktop app with a local proxy inside. Point Claude Code at it and every
request shows up live: the whole conversation, tokens, prompt-cache hits, timings and rate
limits. Compare any two requests to see why the cache broke, and edit the system prompts
Claude Code sends.

```
Claude Code ──▶ laminar (127.0.0.1:8788) ──▶ api.anthropic.com
                      │
                      └─ capture · inspect · compare · rewrite
```

Runs on **macOS** 13.3 or later (one universal build for Apple Silicon and Intel), **Windows**
and **Linux**. The interface is in English and Russian.

![Traffic view](docs/traffic.png)

---

## Quick start

1. **Install.** Download the build for your system from
   [Releases](../../releases), or [build it yourself](#building-from-source).
   - **macOS:** the app is not notarized by Apple, so the first launch is blocked. Open
     **System Settings → Privacy & Security** and click **Open Anyway** next to laminar. Or
     run `xattr -dr com.apple.quarantine /Applications/laminar.app` once.
   - **Windows:** if SmartScreen warns about an unknown publisher, click
     **More info → Run anyway**.
2. **Start laminar.** It listens on `127.0.0.1:8788` and forwards to
   `https://api.anthropic.com`.
3. **Start Claude Code through it.** In a new terminal:

   ```sh
   # macOS / Linux
   export ANTHROPIC_BASE_URL=http://127.0.0.1:8788
   claude
   ```
   ```powershell
   # Windows PowerShell
   $env:ANTHROPIC_BASE_URL = "http://127.0.0.1:8788"
   claude
   ```
   ```bat
   :: Windows cmd
   set ANTHROPIC_BASE_URL=http://127.0.0.1:8788
   claude
   ```

   Only Claude Code started from that terminal goes through laminar. To send every session
   through it, add `"env": { "ANTHROPIC_BASE_URL": "http://127.0.0.1:8788" }` to
   `~/.claude/settings.json`. Claude Code will then fail to connect whenever laminar isn't
   running.

The app shows the same commands, with your actual address, on its first screen and in
**Settings**.

---

## What you get

**Traffic.** Every request as it happens, grouped by session. Each turn of a chat shows the
model, messages, tokens, cache hit rate, duration and status. Claude Code also sends requests of
its own: a quota check on Haiku when it starts, chat titles, input suggestions. Those are labelled
and take one quiet line, so their model isn't mistaken for the model of your chat. Search with
<kbd>Ctrl/⌘</kbd>+<kbd>K</kbd>, filter to the chat, errors or modified requests, and move
through the list with <kbd>↑</kbd>/<kbd>↓</kbd>.

**Request details:**

- **Overview:** where the time went (waiting, first token, generating), a token breakdown
  (cache read, cache write, uncached input, output), rate-limit headers, request ID.
- **System prompts:** a request carries several of them: the blocks of the `system` field, the
  messages Claude Code adds between the turns, and `<system-reminder>` blocks. Each has a name, is
  split into its sections, and can be searched and [edited](#editing-system-prompts) in place.
- **Conversation:** the system prompt, tools, every turn with tool calls and results, and
  thinking. `<system-reminder>` blocks are collapsed so they don't get in the way.
- **Request / Response:** the JSON as Claude Code sent it, and as it went upstream after your
  rules. The response is assembled from the stream, or you can see the raw SSE events.
- **Headers** and **Changes**: a diff of exactly what your rules changed.
- **Export** any part to a file. Secrets are removed.

### Editing system prompts

![System prompts](docs/prompts.png)

Open a request, go to **System prompts** and click the pencil next to a prompt or one of its
sections. Change the text and save it. From the next request on, laminar makes the same change to
what Claude Code sends, as long as **Rewrite** is on.

- The rule remembers only what you changed, so it keeps working when Claude Code updates the rest
  of the text. Choose **Whole text** to send the text exactly as you wrote it.
- A rule fits every project. Where the text names this chat's working directory, memory folder,
  scratchpad or date, the rule has a mark such as `{{laminar.cwd}}`, and laminar puts in what is
  right for each chat. You can use these marks in rules of your own.
- The bin leaves a prompt or a section out of requests. The arrow brings the original back.
- Edits are ordinary rules in the preset that applies to the request. You can review them, or turn
  them off one by one, in **Rules**.

A change in the middle of a chat makes the API build the prompt cache again, once.

### Let your AI do it

![The AI page](docs/ai.png)

You don't have to edit anything by hand. Open **AI** in the side bar, click **Connect** next to
your agent, and ask in plain words:

> Use laminar to show me what Claude Code's system prompt is made of, and suggest what could go.

The agent works through `laminar-cli`, a small program that comes with the app. **Connect** installs
a [skill](https://agentskills.io) that explains it:

| Agent | Where the skill goes |
| --- | --- |
| Claude Code | `~/.claude/skills/laminar/` |
| Codex, Gemini CLI, Cursor and others | `~/.agents/skills/laminar/` |
| Any other with a terminal | Copy the hint into the chat, or into your project's `AGENTS.md`. |

What the agent changes shows up in the window at once, as ordinary rules that you can undo. It sees
the captured requests, as you do, with the keys masked. It cannot change where requests are sent.

You can use `laminar-cli` yourself, too. The **AI** page shows where it is.

```sh
laminar-cli prompts                                   # the system prompts of the last request
laminar-cli remove Memory                             # leave a section out
laminar-cli edit Harness --append "- Keep it short."  # add to one
laminar-cli restore --all                             # put everything back
laminar-cli compare 12                                # why did the cache break?
laminar-cli serve                                     # laminar without a window, for servers
```

`laminar-cli help` lists the rest. Every command can answer in JSON (`--json`).

### Compare, rules and the rest

**Compare.** Pick any two requests, or click **Compare with previous**. laminar tells you where
the prompt cache breaks (model, tools, system prompt or messages) and shows a line diff. Long
strings like tool output are expanded line by line.

![Compare view](docs/compare.png)

**Rules.** Presets of rules that change requests on their way out. A rule can find and replace
text, plain or regex, in the system prompt, the messages, both, or the raw JSON body. It can also
edit, replace or leave out one system prompt or one section of it. One preset is the default;
overrides pick a different one for a session or for requests containing some text. Any captured
request can show you what a preset would do to it, and regex errors show up right under the field.

**Ultracode.** One switch adds Claude Code's own *"ultracode is on"* reminder to every request, in
the same place Claude Code puts it. It works independently of the rules and stays on between
launches.

**Log, Settings.** The log shows one line per request, plus warnings and errors. In Settings you
can change the language, theme, listen address and upstream (the proxy restarts in place), and
capture limits, and open the config file.

### Privacy

- Requests go only to the upstream you set. laminar has no telemetry and never phones home.
- Captured traffic stays in memory, compressed, and the oldest requests are dropped first.
  Nothing from it reaches the disk unless you or your agent export it. On disk laminar keeps only
  its config (and a `.bak` copy of it), the window position and, if you connect an agent, the
  skill.
- `laminar-cli` reaches the app through a port of its own, which is open to this computer only. It
  also needs a key: while laminar runs, that lies in a file next to the config, and only you can
  read it.
- API keys, `Authorization` and cookie headers, bearer tokens, emails and account IDs are hidden
  before they reach the window, and in exports. What goes upstream is not touched, except by
  your rules and Ultracode when they are on.
- By default the proxy listens on `127.0.0.1` only, so nothing else on the network can reach
  it. If you change that, laminar warns you.

---

## Configuration

Everything can be set in the app. Environment variables override the config file for one
launch, and the app tells you when one is active.

| Variable | Default | Purpose |
| --- | --- | --- |
| `LAMINAR_LISTEN` | `127.0.0.1:8788` | Address the proxy listens on. |
| `LAMINAR_UPSTREAM` | `https://api.anthropic.com` | Where requests are forwarded. |
| `LAMINAR_START_PAUSED` | off | Start with capture off. |
| `LAMINAR_REWRITE` | from config | Start with rules on (`1`) or off (`0`). |
| `LAMINAR_ULTRACODE` | from config | Start with Ultracode on (`1`) or off (`0`). |
| `LAMINAR_MAX_LOG` | from config | How many requests to keep in memory. |
| `LAMINAR_CONFIG` | see below | Path of the config file. |

Flags count as on for any value except empty, `0`, `false`, `no` and `off`.

**Config file** (`laminar_config.json`):

| OS | Location |
| --- | --- |
| macOS | `~/Library/Application Support/laminar/` |
| Windows | `%APPDATA%\laminar\` |
| Linux | `$XDG_CONFIG_HOME/laminar/`, or `~/.config/laminar/` |

---

## Building from source

You need [Rust](https://rustup.rs) 1.94 or newer, [Node.js](https://nodejs.org) 22.18 or newer,
and the [Tauri prerequisites](https://tauri.app/start/prerequisites/) for your OS: Xcode Command
Line Tools on macOS, WebView2 on Windows (already part of Windows 10 and 11), and WebKitGTK 4.1 on
Linux.

```sh
npm ci
npm run tauri dev        # run with hot reload
npm run tauri build      # installers in target/release/bundle/
```

A universal macOS build:

```sh
rustup target add aarch64-apple-darwin x86_64-apple-darwin
npm run tauri build -- --target universal-apple-darwin
```

Tests, including end-to-end runs against a mock API:

```sh
cargo test --workspace
npm test
```

If an AI agent works on the code: [AGENTS.md](AGENTS.md) tells it what it needs to know.

GitHub Actions builds and tests every push to `main` and every pull request on macOS, Windows
and Linux. A `v*` tag creates a draft release with all the installers.

### Layout

| Path | What |
| --- | --- |
| `crates/laminar-core` | The engine: proxy, capture, SSE assembly, prompts, rules, diff, redaction. No UI code. |
| `crates/laminar-cli` | `laminar-cli`: the way in for AI agents and scripts. |
| `src-tauri` | The desktop shell: window, commands and events between the engine and the UI. |
| `src` | The interface: React, TypeScript, Tailwind CSS. |
