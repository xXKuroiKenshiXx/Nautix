# Contributing

Thanks for helping improve Nautix.

## Setup

1. Install Rust (stable) from <https://rustup.rs>.
2. Linux only: `sudo apt install libxkbcommon-dev libwayland-dev libxcb-render0-dev libxcb-shape0-dev libxcb-xfixes0-dev`
3. `cargo run --release`

## Before opening a pull request

```
cargo fmt
cargo clippy --release -- -D warnings
cargo build --release
```

CI runs the same three commands on Windows and Linux.

## Guidelines

- `core/` holds logic and never draws. `ui/` draws and never touches the disk directly:
  it emits an `Action`, and `core::browser::Browser::apply` performs it.
- Keep RAM and startup time low: no new dependency without a clear reason.
- New UI text goes through `tr("English text")` with a Spanish entry in `core/i18n.rs`.
- Commit messages follow [Conventional Commits](https://www.conventionalcommits.org) (`feat:`, `fix:`, `docs:`…).
- By contributing you agree that your work is licensed under GPL-3.0-or-later.
