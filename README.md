# snowman

snowman is a desktop workspace for coding with AI. It combines OpenCode Console chat, project files, Markdown editing and reusable agent instructions in a Tauri window.

## What is implemented

- Local conversations with search, project association, archive, pinning and edit/retry branches.
- OpenCode Console model configuration, streamed responses and cancellation.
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

Open **Settings → Accounts** and connect an OpenCode Console API key with **Models only** permissions. The default ID is `deepseek-v4.1-flash` (DeepSeek V4.1 Flash 1214). Enable model access in the Console workspace. Click the model name in the composer, Context, or **Settings → AI and models**. Search by name or ID, then click a choice or use the arrow keys and Enter. The picker reads the public OpenCode catalog and remembers recent choices locally. Access and billing depend on your Console workspace. The selected model applies to the next request. The picker supports Chat Completions, Responses, Messages and Gemini Generate Content. Manually typed IDs use Chat Completions. A failed request surfaces an error, and the selected ID stays in place.

An Anthropic developer key can be connected and verified independently. Codex connection delegates browser sign-in, status and sign-out to the official Codex CLI on PATH with its keyring setting. A separate OpenAI API key enables recorded transcription. These account actions leave the selected OpenCode model intact.

Provider references: [OpenCode Console API](https://opencode.ai/docs/console/api/), [OpenCode model IDs](https://opencode.ai/docs/console/models/), [Anthropic API keys](https://platform.claude.com/docs/en/manage-claude/api-keys), [Codex configuration](https://developers.openai.com/codex/config-reference), [OpenAI file transcription](https://developers.openai.com/api/docs/guides/speech-to-text).

## Working in a project

Import a folder from **Projects** and open a chat in that project. Use **Context → Browse and attach** or project code search to share individual files with the model. Attached text and the enabled instruction layers are sent to OpenCode with a submitted message. Review any proposed edit using **Review diff**, then approve **Apply change**. Project task execution is off by default and can be enabled under **Settings → Agent**.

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
