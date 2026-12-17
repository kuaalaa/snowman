# Architecture

The React frontend calls a typed Tauri IPC adapter. Rust owns file I/O, SQLite, credential access, provider requests and local project tasks. `core/` holds platform-independent application logic. `src-tauri/` registers native dialogs and adapts desktop commands.

## Persistence and credentials

The local application-data directory contains a SQLite database with embedded schema migrations. The application writes versioned workspace snapshots and detects stale writers. Snapshots include chats, attachments, settings, project metadata, prompts, skills and extension manifests. Credentials are stored in Windows Credential Manager or Linux Secret Service. Provider errors shown in the UI omit response bodies and API keys.

## File and task permissions

Project roots are selected in a native dialog and registered in SQLite. The file bridge resolves project-relative paths, checks project containment, rejects symlinks and blocks common sensitive paths. The model receives file contents selected by the user plus any explicitly enabled repository instructions. The model can propose replacements, and file writes require review and native approval. The proposal path and content are processed as data. Existing files carry a content version and new files use no-clobber creation.

Treat local build and test commands as executable project code when approving them. The task runner invokes a small fixed command list in the selected folder. Cancel stops the immediate subprocess. Build tools may launch descendants that continue after cancellation.

The extension format accepts declarative composer actions. Extensions receive permission to fill drafts only after explicit approval. The application can optionally use Web Speech where supported, or send the recorded clip to the OpenAI transcription service after recording stops.

## Current boundaries

The app routes DeepSeek to OpenCode Console, Claude to Anthropic Messages and Codex to the official CLI. Chat history is local. Agent work uses user-selected context and explicit edit review. The project has no MCP execution runtime or autonomous tool loop. The default DeepSeek route supports text attachments. Configurable shortcut bindings, image input and application reset or migration UI are pending.
