# snowman

snowman is a desktop workspace for coding with AI. It combines multi-provider chat, project files, Markdown editing and reusable agent instructions in a Tauri window.

## What is implemented

- Local conversations with search, project association, archive, pinning and edit/retry branches.
- Offline model browsing, independent provider accounts and response cancellation.
- Native folder and file pickers, project search, text attachments, editable Markdown tabs and split preview.
- Reviewable file replacement proposals with unified diffs, native confirmation and save conflict checks.
- User-started Git and Rust tasks with native confirmation and bounded output.
- Editable prompt profiles, project overrides, instruction inspection, and global or project-scoped skills.
- Independent OpenCode, Anthropic, OpenAI API and Codex account controls.
- Declarative composer extensions, a keyboard command palette, live clock, light and dark themes, and optional snowfall.
- Optional Web Speech dictation where the WebView exposes it, or OpenAI transcription after recording.

## Development

Use Node.js 22.12 or newer, pnpm, and stable Rust. Install the Tauri 2 CLI and frontend dependencies:

```sh
cargo install tauri-cli --version "^2" --locked
pnpm install
cargo tauri dev
```

`pnpm build` builds the frontend and runs the TypeScript checker. `cargo test --locked --manifest-path core/Cargo.toml` runs the platform-independent core tests. The Vite browser preview supports UI work. File operations, persistent storage, accounts and model requests require the Tauri runtime.

### Arch Linux

```sh
sudo pacman -S --needed base-devel nodejs pnpm rust webkit2gtk-4.1 gtk-layer-shell libappindicator-gtk3 librsvg openssl dbus xdg-utils
cargo tauri build --bundles appimage
```

A running Secret Service implementation such as GNOME Keyring or KWallet with Secret Service enabled is required to store API keys. For Wayland dialogs, install a desktop portal appropriate to your session. For recorded dictation, the WebView also needs the system multimedia capture plugins and an available audio source.

From the repository root, run `makepkg -p packaging/arch/PKGBUILD` for an Arch package. See [packaging](docs/packaging.md) for release archive and CI details.

### Windows 10 and 11

Install the MSVC Rust toolchain, Microsoft C++ Build Tools with Desktop development with C++, Node.js, pnpm and the WebView2 runtime. Build in a Windows shell:

```powershell
pnpm install
cargo tauri build --bundles msi,nsis
```

For MSI creation, enable the Windows VBSCRIPT optional component if WiX requests it. Release users need the WebView2 runtime. The NSIS and MSI installers use Tauri's default WebView2 bootstrapping behavior.

## Accounts and model setup

Click the model name in the composer, Context or **Settings → AI and models**. Browse the bundled list without signing in, or filter by provider and search by name or ID. Use **Manage accounts** to connect each service separately. Availability and billing depend on your account. Switching providers sends the existing conversation, selected attachments and active instructions to the new provider on your next request. Start a new chat to keep histories separate.

- **OpenCode** defaults to DeepSeek V4.1 Flash Free (`deepseek-v4.1-flash-free`), which needs no OpenCode account or API key. Install the official OpenCode CLI on PATH; Snowman runs it accountlessly for each request in an isolated temporary workspace. The paid DeepSeek V4.1 Flash (`deepseek-v4.1-flash`) still connects with a Console API key that has model access.
- **Anthropic** uses your Anthropic developer key for Claude through the Messages API.
- **Codex** requires a recent official Codex CLI on PATH with OS keyring support. Sign in through Settings. Chat uses ephemeral read-only CLI sessions in an empty temporary directory and delivers completed assistant messages. It does not stream individual tokens. Sign-out affects the CLI account.
- **OpenAI API** is an independent key for recorded dictation.

The selected provider is saved locally. Older OpenCode selections other than DeepSeek require a new explicit choice. The catalog is bundled, so entries can differ from your account's available models.

Provider references: [OpenCode Console API](https://opencode.ai/docs/console/api/), [OpenCode model IDs](https://opencode.ai/docs/console/models/), [Anthropic API keys](https://platform.claude.com/docs/en/manage-claude/api-keys), [Codex configuration](https://developers.openai.com/codex/config-reference), [OpenAI file transcription](https://developers.openai.com/api/docs/guides/speech-to-text).

## Working in a project

Import a folder from **Projects** and open a chat in that project. Use **Context → Browse and attach** or project code search to share individual files with the model. Attached text and the enabled instruction layers are sent to the selected provider with a submitted message. Review any proposed edit using **Review diff**, then approve **Apply change**. Project task execution is off by default and can be enabled under **Settings → Agent**.

## Troubleshooting

| Symptom | Check |
| --- | --- |
| OpenCode rejects access | Check the Console key, workspace permissions, regional model access and model ID. |
| Credential store is unavailable on Linux | Confirm that a Secret Service provider is running and its collection is unlocked. |
| Codex connection fails | Confirm that the official `codex` executable is on the desktop application's PATH. |
| A Markdown save reports a conflict | Reopen the disk version and reconcile your draft before saving. |
| Web Speech is unavailable | Choose OpenAI recorded transcription and allow microphone access in the OS. |
| Native build is missing WebKitGTK or WebView2 | Install the prerequisites for your platform above. |

## Project files

- [Architecture and permissions](docs/architecture.md)
- [Packaging and release checks](docs/packaging.md)
- [Extension manifests](docs/extensions.md)
- [Contribution workflow](CONTRIBUTING.md)
- [Changelog](CHANGELOG.md)

## Verification status

The frontend production bundle, Rust core tests, and native release build were exercised on an Arch-family development machine. The installed app opened from a desktop launcher in Hyprland. Windows installers, live provider requests and microphone capture still require verification on the target platforms. The build workflow defines native jobs for Arch Linux and Windows.

## Slash commands

Type `/` in the composer, use the arrow keys and Enter to run a command, or press Tab to complete its name. Use `/help` for the full list and `//` to send a literal leading slash. Commands run locally without generating a reply.

- `/usage` shows saved chat activity and token counts where reported. Counts start with this version. Shared messages are counted once across saved chats. These totals do not represent the provider bill.
- `/limits` requests Codex account usage windows and reset times from the signed-in Codex CLI. This also appears in `/usage` when using Codex.
- `/export` or `/export Project notes` opens a Markdown save dialog. The export includes saved message text, excluding raw attachments and instruction layers.
- `/new`, `/search text`, `/rename title`, `/pin`, `/archive`, `/copy`, `/attach`, `/detach`, `/model` and `/stop` control chats. `/resume` opens conversation search in the main window; in the Dynamic Island it opens a saved-chat picker and loads the chosen chat into the island.
- `/projects`, `/open`, `/docs`, `/prompts`, `/instructions`, `/skills`, `/extensions`, `/accounts`, `/settings`, `/shortcuts` and `/palette` open workspace tools.
- `/context`, `/sidebar`, `/theme dark`, `/theme light`, `/theme system` and `/snow` change the workspace appearance.

### Dynamic Island

On Hyprland, enable **Settings → General → Dynamic Island** while Snowman is running. Click the snowman to open chat. The waveform starts and stops dictation without expanding the pill. Click the snowman to review the draft. The island follows the light, dark or system theme. Enter sends, Shift+Enter inserts a line break, Esc collapses, and + clears the conversation. The island uses the selected model and global settings without attaching project files. Its conversation stays in memory until you clear it, disable the island, or quit Snowman. Pinning or archiving saves a snapshot to Snowman. Type `/resume` or `/resume text` in the island to search saved chats and load one into the island, where you can continue it directly. The Wayland top layer sits above regular windows and yields to fullscreen apps.

### Local live dictation

On Linux, click the waveform in chat or on the island, or press **Ctrl+Shift+M** in either chat. Speak in phrases. The system microphone streams to a local Goose worker through **parec** (libpulse on Arch). Pause, then say **submit** on its own to stop and send the draft, even with the island collapsed. Press the waveform again instead to review the draft before sending. The optional recorded transcription mode recognizes the command after recording ends. Cancel drops pending audio. Snowman stops recording after three minutes. Collapsing the island stops its microphone and keeps the draft.

This uses Goose’s downloaded Whisper Medium GGUF and tokenizer from its Flatpak or standard Linux data folder. It does not download weights or fall back to cloud transcription. Processing can take several seconds per phrase. Review the text before sending it to the selected chat model. The separate microphone icon in the main composer still uses the provider selected under **Settings → Voice**.


### Island commands and Codex history

Type `/` in either composer to browse the same commands. Chat actions like `/new`, `/copy`, `/attach` and `/export` apply to the island when run there. Workspace commands like `/settings` open the main window. Use `//` for a literal slash.

Click **Codex** in the sidebar or type `/codex` with an optional title search. Choose a local chat to preview user messages and final replies. **Continue a copy** opens a separate conversation in the current window. This leaves the original Codex session unchanged. Sending a follow-up sends the copied conversation to the selected provider. History reads the local Codex session index and session files, excluding tools and intermediate activity.

### Background mode

Turn on **Settings → General → Keep running on close** to hide the main window when you close it. **Dynamic Island** has its own switch. If enabled, it remains available while the main window is hidden or minimized and still yields to fullscreen apps on Hyprland. Closing the main window stops its microphone while leaving island dictation independent.

On Linux, launch Snowman again, select **Show Snowman** in the system tray, or click the diagonal arrow in the expanded island to restore your window. To exit completely, choose **Quit Snowman** in the tray or press **Ctrl+Q** in the main window. Background mode is off by default.

### File permissions

Type `/permissions` in the main chat or Dynamic Island. Both share one preference. **Manual attachments** leaves named paths as text. **Ask first** prompts before reading and sharing named files. **Full read access** automatically shares text files and folder listings explicitly requested in your message, using your normal OS account. Some sensitive paths, multiline requests and ambiguous mentions still prompt. Normal project write and task approvals are unchanged.

For example, send `Read ~/Downloads/logs.txt` or `Check "/home/me/My Logs/latest.log"`. Use `@` before a path to mark it explicitly. Folder listings include up to 500 names. Files above 512 KiB include the beginning and end with a marker for the omitted middle. Named attachments are limited to eight and 1 MiB total per message. File contents are sent to the selected provider and remain part of that chat. Start a new conversation to avoid resending earlier attachments.

### Full file access

Use **/permissions → Full file access** in either composer to enable local changes under your desktop account. The older Full read access setting stays read-only. Ask for a change using an absolute path or `~/`, or open **/files** for a local form that works without a provider. **/files ~/Documents/notes.txt** opens the editor at a path. Select **Load file**, edit the text, and review the diff before applying.

Snowman can create and edit UTF-8 files up to 512 KiB, create folders, move or rename files and folders, and move them to the desktop Trash. The parent folder must exist. Create missing parents first. Trash failures leave the original in place. Existing destinations, symbolic link targets and Snowman's own live data directory are protected. The app checks the active permission and the reviewed target again before applying. Model responses display proposed changes and never run them automatically. Shell commands and elevated privileges are outside this permission.

Direct agent tools (Full computer access) have no fixed round or batch cap. Snowman keeps applying tool blocks until the model finishes, you press Stop, or the request context guard (32 MiB) trips. Independent calls in one round run concurrently, up to eight at a time. Shell commands run for up to 900 seconds by default; set `SNOWMAN_SHELL_TIMEOUT_SECS` to change the timeout. Stdout and stderr are kept up to 1 MiB each, and direct tool reads and writes handle UTF-8 files up to 16 MiB.

### Chat attachments

Drop files into either chat, paste copied files or screenshots, or use the paperclip or `/attach`. Dropping onto the collapsed island opens its composer. Markdown, plain text, logs, source files and other UTF-8 text files appear as cards separate from the draft; PNG, JPEG, GIF and WebP images up to 5 MiB each appear as thumbnails and are sent as image content to the selected provider (or passed as image files to the Codex and OpenCode CLIs). Click a card to preview it, or use × to remove it before sending. You can send attachments alone. Up to eight files of 512 KiB of text each are supported, subject to the overall chat context limit. Sent attachment cards remain available in that conversation.
