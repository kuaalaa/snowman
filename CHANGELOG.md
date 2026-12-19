# Changelog

## 0.1.0 — Development

- Added the native workspace source, monochrome identity, local persistence, and OpenCode Console streaming.
- Added project browsing and search, diff review, approved tasks, Markdown editing, prompts and skills.
- Added appearance controls, snowfall, account management, dictation options and manifest-based composer extensions.
- Added native build definitions for Arch Linux and Windows.
- Removed the eight-round and sixteen-call agent tool caps; tool calls in a round now run concurrently, shell commands allow 900 seconds (configurable), direct tool files up to 16 MiB, and long streams keep a 1 MiB output tail. Extended provider run timeouts to one hour and Anthropic output tokens to 32,000. Added a `snowman-list` file listing tool for project and computer access.
- Added `/resume` to load a saved chat inside the Dynamic Island; `/resume` in the main window opens conversation search.
- Added image attachments (PNG, JPEG, GIF, WebP up to 5 MiB each) from paste, drag-and-drop and the file picker in the main chat and Dynamic Island, sent to Anthropic, OpenCode Console, the OpenCode CLI and the Codex CLI instead of being decoded as UTF-8 text.
