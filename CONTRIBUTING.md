# Contributing to OhMyHack

Read the [architecture](docs/architecture.md), [security model](docs/security.md), and [Code of Conduct](CODE_OF_CONDUCT.md). Discuss major changes in an issue before implementing them. Report vulnerabilities privately as described in [SECURITY.md](SECURITY.md).

## Verify changes locally

```bash
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --all-features -- -D warnings
cargo test --workspace --all-features
```

Use temporary fixtures and mock or loopback providers; do not require live credentials. Add tests for rejected input and denied actions when changing policy, tools, or the executor. See [Testing](docs/testing.md) for further checks.

Keep dependencies acyclic and explain new dependencies in your pull request. Do not use `unsafe` in the workspace or commit secrets. Write documentation in English and distinguish implemented behavior from planned work. Contributions are licensed under [Apache-2.0](LICENSE).
