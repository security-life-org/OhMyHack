# OhMyHack

[Bahasa Indonesia](README.md) · English

![OhMyHack, a Rust terminal application for code review](img/banner.png)

OhMyHack helps you review source code from the terminal. You can search for files locally, inspect a prompt before sending it to a model, or run an agent that can request tools. **To review a single file, start with a preview.** It needs no API key and makes no provider request.

## Install from source

You need Git, stable Rust, and a C linker. Linux is the primary platform.

```bash
git clone https://github.com/security-life-org/OhMyHack
cd OhMyHack
cargo install --locked --path crates/ohmyhack-cli
ohmyhack --version
```

Add `--features sqlite` to the install command to keep agent sessions between runs. The default build keeps sessions in memory.

## Preview your first review

From the repository root:

```bash
ohmyhack init
ohmyhack doctor
ohmyhack search README
ohmyhack run --live --preview --file README.md "Summarize the installation steps and list their prerequisites."
```

The last command prints the provider, model, and prompt, including the selected file. **Nothing is sent.** To review and send the same snapshot, configure a trusted provider, enable `security.allow_provider_requests`, and replace `--preview` with `--confirm`. Only typing `yes` in the terminal sends it.

`run` without `--live` starts the agent loop. The model can receive workspace context and request tools. Use a trusted workspace: child processes run with your OS permissions, and tool approval does not provide a kernel sandbox.

## Documentation

Most linked guides are in Indonesian.

| Topic | Where to look |
| --- | --- |
| Install, update, or uninstall | [Installation](docs/install.md) |
| Choose a mode or configure a provider | [Usage](docs/usage.md) · [Configuration](docs/configuration.md) · [Provider examples](examples/providers/README.md) |
| Look up a command | [CLI reference](docs/cli-reference.md) · `ohmyhack --help` |
| Check alpha features and limitations | [Status](docs/status.md) · [Roadmap](docs/plan.md) · [Changelog](CHANGELOG.md) |
| Understand risks or report a vulnerability privately | [Threat model](docs/security.md) · [Security policy](SECURITY.md) |
| Contribute | [Contributing](CONTRIBUTING.md) · [Code of Conduct](CODE_OF_CONDUCT.md) · [Testing](docs/testing.md) |
| Explore the implementation | [Documentation and architecture decisions](docs/README.md) |

[Official repository](https://github.com/security-life-org/OhMyHack) · [Apache-2.0 license](LICENSE) · [Attribution](NOTICE)
