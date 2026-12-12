# CLI integration tests

The active Rust integration tests are in `crates/ohmyhack-cli/tests/`. Run them with `cargo test -p ohmyhack-cli --tests` from the workspace root. Use temporary workspaces and fixture providers so the tests do not depend on live services or credentials.
