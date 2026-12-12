# Workspace test assets

Rust unit tests live alongside the code; CLI integration tests live in `crates/ohmyhack-cli/tests/`. For interactive confirmation checks on Linux, build the CLI and run `python3 tests/confirm_pty.py target/debug/ohmyhack`.

Keep fixtures small and self-contained. Use temporary directories and mock or loopback providers rather than real credentials or home-directory state. See [Testing](../docs/testing.md).
