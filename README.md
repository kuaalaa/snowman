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
sudo pacman -S --needed base-devel nodejs pnpm rust webkit2gtk-4.1   libappindicator-gtk3 librsvg openssl dbus xdg-utils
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

- **OpenCode** offers only DeepSeek V4.1 Flash (`deepseek-v4.1-flash`), the default. Connect a Console key with model access.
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
- `/new`, `/search text`, `/rename title`, `/pin`, `/archive`, `/copy`, `/attach`, `/detach`, `/model` and `/stop` control chats.
- `/projects`, `/open`, `/docs`, `/prompts`, `/instructions`, `/skills`, `/extensions`, `/accounts`, `/settings`, `/shortcuts` and `/palette` open workspace tools.
- `/context`, `/sidebar`, `/theme dark`, `/theme light`, `/theme system` and `/snow` change the workspace appearance.
