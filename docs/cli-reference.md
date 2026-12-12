# CLI reference

The main binary is `ohmyhack` (`ohmyhack-cli`). The standalone `ohmyhack-tui` binary is also available. Use `ohmyhack <command> --help` for the full argument list.

## Global options

| Option | Purpose |
| --- | --- |
| `--config <PATH>` | Select the configuration file |
| `--workspace <PATH>` | Select the workspace; defaults to the current directory |
| `--json` | Emit machine-readable output where supported |
| `--quiet` | Suppress human-readable output; incompatible with `--json` |
| `--verbose` | Enable extra diagnostics on stderr |
| `-h`, `--help` | Show help |
| `-V`, `--version` | Show version |

## Exit codes

| Code | Meaning |
| --- | --- |
| `0` | Success |
| `1` | General failure, including configuration loading or validation errors |
| `2` | Usage error |
| `3` | Reserved configuration error code |
| `4` | Policy denial, including disabled provider requests |
| `5` | Not implemented |

## Setup and inspection

| Command | Behavior |
| --- | --- |
| `init [--force] [--dry-run]` | Write a default configuration. `--force` replaces an existing file; `--dry-run` prints the path and template without writing. |
| `doctor` | Report environment, configuration, provider readiness, and workspace information without printing credential values. |
| `config path` | Report the resolved configuration path, whether it exists, and whether it was explicit. |
| `config show` | Show effective settings and their source as TOML or JSON. |
| `config validate` | Report errors and warnings; errors return code `1`. JSON includes `valid`, `errors`, `warnings`, `path`, and `issues`. |
| `config set-policy <MODE>` | Update `security.default_policy`. Use `read-only`, `interactive`, or `auto-approve`. |
| `config template` | Print the default template without writing a file. |
| `provider list` / `provider show <NAME>` | Inspect configured providers without revealing credential values. An unknown name returns code `2`. |
| `provider test <NAME>` | Send the fixed prompt `Reply with OK.` to test connectivity. Requires provider requests to be enabled; sends no workspace files. |
| `model list` / `model set <MODEL>` | List configured model defaults (`*` marks the selected provider) or update `general.default_model`. A provider-specific model may take precedence. |
| `session list [--limit N]` / `session show <ID>` | List sessions (default limit 20) or show their messages. In-memory sessions do not persist across invocations. |
| `tools list` / `tools info <NAME>` | List built-ins or show one definition, including permissions, limits, and input schema. |
| `search <KEYWORD>` | Find matching workspace paths locally; JSON includes `paths` and `truncated`. |
| `security audit` | Inspect sensitive paths and configuration flags and evaluate policy probes without executing them. |

## `chat` and `run`

`chat` requires an interactive terminal. Use `/help` for local commands. Agent turns use the configured provider and a tool approval modal.

`run <PROMPT>...` starts the full agent loop, subject to tool policy and approval. Use `--session <ID>` to resume an existing session, or `--show-context` to display the prepared context without sending a model request. The current implementation still requires provider requests to be enabled and a usable provider for `--show-context`.

`run --live` sends a text request without an agent tool loop. It cannot be combined with `--session` or `--show-context`.

| Live option | Behavior |
| --- | --- |
| `--provider <NAME>` | Override `general.default_provider` for this request. |
| `--file <PATH>` | Attach an explicitly selected workspace-relative text file. Repeat for up to eight files, each at most 8 KiB; attachments require confirmation by default. |
| `--preview` | Show the provider, model, prompt, and selected file contents locally without sending. Supports JSON and does not require an API key. |
| `--confirm` | Show the endpoint and captured payload in the terminal. Only `yes` sends that snapshot. |
| `--approve-files` | Explicitly opt in to sending selected files from a script without interactive confirmation. |
| `--history <PATH>` | Save and replay text-only history in a private local file. Incompatible with `--file` and `--preview`; use `--confirm` to review history before resending it. |

An offline preview is a separate invocation: files may change before a later send. Treat previews as sensitive because they display file contents.

```bash
ohmyhack init --dry-run
ohmyhack tools list
ohmyhack security audit
ohmyhack --json tools list | jq '.implemented'
ohmyhack --config examples/providers/ollama.toml run --live --preview "Explain Rust ownership"
```

## Planning, findings, and engagement records

- `plan <PROFILE>` renders an offline plan. `--objective` and `--scope` add context. `workflow list` shows the catalog; workflow previews do not execute stages or contact targets.
- `findings review <PATH>` reads a local defensive findings report. `findings export <PATH>` renders Markdown or JSON (`--format`). Neither command verifies the evidence or contacts a provider. Review the report for sensitive content before sharing it.
- `engagement` manages local authorization statements, acceptance, approvals, and an audit ledger under `.ohmyhack/`. `list` and `show` inspect statements; `log --verify` checks the ledger's hash chain. Policy checks record decisions but do not execute actions or contact targets. Exclusions take precedence over scope entries, and domain matching is exact.
