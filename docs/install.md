# Installation

Install Git, a C linker, and current stable Rust. The first build needs access to Cargo dependencies, but does not need a model provider or API key.

```bash
git clone https://github.com/security-life-org/OhMyHack
cd OhMyHack
cargo install --locked --path crates/ohmyhack-cli
ohmyhack --version
```

Add `--features sqlite` to persist agent sessions between processes. Without it, agent sessions use an in-memory store. Text history is a separate opt-in feature.

If the command is not found, make sure Cargo's binary directory (usually `~/.cargo/bin`) is on `PATH`. To try the CLI without installing it, run `cargo run --locked -p ohmyhack-cli -- doctor` from the checkout.

To update, check out the desired revision and repeat the installation with the same feature flags. To remove the binary, run `cargo uninstall ohmyhack-cli`. This leaves configuration, sessions, and workspace files untouched.

Next: [Using OhMyHack](usage.md).
