# Contributing to Loom Shell

Thank you for your interest in contributing to Loom Shell.

## Development Workflow

1. Fork the repository and create a feature branch from `main`.
2. Ensure you have Rust `1.82+` with `rustfmt` and `clippy` installed (`rust-toolchain.toml` configures this automatically via `rustup`).
3. Keep changes focused and well-tested.

## Quality Checks

Run the full check suite before opening a pull request:

```bash
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

## Engineering Standards

- **Zero-Leak Discipline**: Any code managing Wayland surfaces, GPU textures, caches, or plugin runtimes must define explicit cleanup lifetimes (`Drop`) and bounded memory budgets.
- **No Unjustified `unsafe`**: `unsafe_code = "deny"` is enforced across the workspace.
- **Calm UX**: UI changes should respect the design tokens documented in [`docs/DESIGN_SYSTEM.md`](docs/DESIGN_SYSTEM.md) and avoid unnecessary frame wakeups when idle.

## Commit Style

Prefer concise, imperative commit subjects (for example, `feat(loom-qs): add fractional scale support` or `fix(loom-accel): reconnect on niri socket reset`).

## Pull Requests

- Reference any related issue in the pull request description.
- Include screenshots or short recordings for visual or animation changes.
- Verify CI passes before requesting review.
