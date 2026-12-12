# Testing

## Goals

Default tests should be reproducible without live credentials, remote services or privileged commands. Prefer mock providers, temporary workspaces and harmless local fixtures. A test of a security boundary should assert that the prohibited side effect did not occur, not just that an error was returned.

## Commands

Run from the workspace root:

```sh
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --all-features --locked -- -D warnings
cargo test --workspace --locked
cargo test --workspace --all-features --locked
cargo doc --workspace --no-deps --locked
```

For a focused run, use `cargo test -p ohmyhack-policy --locked`. Run both workspace test configurations when modifying shared records or session storage; the default build does not include SQLite.

## Test layers and security regressions

| Layer | What to verify |
| --- | --- |
| Policy | Stable allow, deny and approval decisions; denial precedence; workspace boundaries |
| Executor | Environment filtering; timeout and output limits; reliable error reporting |
| Tools | Invalid input and out-of-workspace access fail; outputs are bounded |
| Agent | Valid transitions, iteration and call limits, denied calls never dispatch, and cancellation is visible |
| Provider | Request/response mapping, malformed input, error classification and credential redaction |
| Session | Ordering, status updates and audit records; SQLite behavior with the feature enabled |
| CLI | Exit codes, JSON shape, diagnostic redaction and interactive request confirmation |

## Fixtures and debugging

Place unit tests next to the modules they cover. Use temporary directories for files and synthetic values for credentials. Use deterministic scripted responses from `MockProvider` for agent tests. When debugging, narrow the test filter, then add `-- --nocapture` if needed. Never log real prompts, workspace contents or credentials from a private environment.

## CI

The [CI workflow](../.github/workflows/ci.yml) runs formatting, Clippy, rustdoc, default and all-feature tests on Linux and macOS for the test matrix, and Linux CLI smoke checks. The smoke job verifies interactive confirmation using [`tests/confirm_pty.py`](../tests/confirm_pty.py) and checks that the default unsupported run exits with status `5`. See the [test directory](../tests/README.md) for repository-level test notes.
