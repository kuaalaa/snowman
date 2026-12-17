# Contributing to snowman

Keep desktop workflows accessible by keyboard and preserve the dark and light design tokens. Use Rust for privileged operations. Keep provider credentials in the operating system credential store.

Run `pnpm build`, `cargo fmt --manifest-path core/Cargo.toml --check`, `cargo fmt --manifest-path src-tauri/Cargo.toml --check`, and `cargo test --locked --manifest-path core/Cargo.toml`. Exercise the native feature on the platforms it touches before reporting it as verified.

Use focused commits. Review `git status` and the staged diff before committing and keep user databases, credentials, and signing keys out of the repository.
