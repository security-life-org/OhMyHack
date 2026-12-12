# Configuration

## Provider requests

Model requests are disabled by default, including requests to local providers. Set `allow_provider_requests = true` under `[security]` only for a trusted provider. This is separate from `allow_network`, which controls tool policy. Review the destination and content with `run --live --preview` before sending workspace data.

## Migration from ohmycode

The new binary is `ohmyhack`. Rename `OHMYCODE_CONFIG`, `OHMYCODE_DATA_DIR`, and `OHMYCODE_REDUCED_MOTION` to their `OHMYHACK_` equivalents. Provider credential variables are unchanged.

Existing files are not migrated automatically. Use `--config /path/to/old-config.toml` or move the configuration to the new standard location. To keep existing sessions, point `[storage].path` at the old database before using a build with SQLite support. Shut down writers before moving the database; use a SQLite backup rather than copying a live database file.

## File resolution

1. `--config <PATH>`
2. `OHMYHACK_CONFIG`
3. `$XDG_CONFIG_HOME/ohmyhack/config.toml`
4. `~/.config/ohmyhack/config.toml` (or `.ohmyhack/config.toml` if no home directory is available)

A missing explicit file is an error; a missing default file uses built-in defaults. `ohmyhack config path` reports the resolved path and whether it exists.

| Environment variable | Purpose |
| --- | --- |
| `OHMYHACK_CONFIG` | Configuration file path |
| `OHMYHACK_DATA_DIR` | Directory for the default database |
| `XDG_CONFIG_HOME` | Base directory for default configuration |
| `XDG_DATA_HOME` | Base directory for default data |
| `ANTHROPIC_API_KEY`, `OPENAI_API_KEY`, `GEMINI_API_KEY` | Default cloud provider credentials |
| `RUST_LOG` | Tracing filter, such as `ohmyhack=debug` |

## Schema and defaults

Unknown fields are rejected. Omitted fields use defaults unless otherwise noted.

### `[general]`

| Field | Default | Meaning |
| --- | --- | --- |
| `default_provider` | `"anthropic"` | Provider entry name |
| `default_model` | `"claude-sonnet"` | General model default |
| `interface` | `"tui"` | Preferred interface (`cli` or `tui`) |
| `max_iterations` | `30` | Agent iteration limit |

### `[agent]`

| Field | Default | Meaning |
| --- | --- | --- |
| `max_tool_calls` | `100` | Maximum tool calls |
| `max_execution_seconds` | `1800` | Run time limit in seconds |
| `context_budget` | `64000` | Context budget in tokens (minimum 1024) |

### `[security]`

| Field | Default | Meaning |
| --- | --- | --- |
| `default_policy` | `"interactive"` | `read_only`, `interactive`, or `auto_approve` |
| `workspace_only` | `true` | Restrict filesystem access to the workspace |
| `allow_network` | `false` | Permit network access under tool policy; not an OS network sandbox |
| `allow_provider_requests` | `false` | Permit requests to configured model providers |
| `allow_external_filesystem` | `false` | Permit policy to consider external paths |
| `require_approval_for_writes` | `true` | Require approval for writes |
| `require_approval_for_shell` | `true` | Require approval for shell commands |
| `require_approval_for_tests` | `true` | Require approval for test execution |

External paths require both `workspace_only = false` and `allow_external_filesystem = true`; policy still requires approval, and executor restrictions still apply.

### `[execution]`

| Field | Default | Meaning |
| --- | --- | --- |
| `default_timeout` | `120` | Process timeout in seconds |
| `max_output_bytes` | `1048576` | Capture limit per output stream (minimum 1024) |
| `max_concurrent_processes` | `4` | Concurrent process limit |

### `[providers.<name>]`

`<name>` identifies the provider in `general.default_provider` and `--provider`.

| Field | Meaning |
| --- | --- |
| `kind` | Required: `anthropic`, `openai`, `google`, `ollama`, `openai_compatible`, or `vllm` |
| `enabled` | Defaults to `true`; disabled providers cannot be used |
| `base_url` | Optional endpoint; a nonempty value must start with `http://` or `https://` |
| `api_key_env` | Optional environment variable name; falls back to the provider kind's default, if any |
| `default_model` | Optional provider-specific model ID |

Local and compatible providers have no default credential variable. Store credentials in the environment, never in the TOML file or URL. `doctor` reports credential presence without printing values.

### `[storage]`

The schema accepts `backend = "sqlite"` (default) or `"memory"`. The CLI currently selects its store at build time: SQLite with the `sqlite` feature, in-memory otherwise. `path` is the database path, with a leading `~` expanded. The default database location is `ohmyhack.db` under `OHMYHACK_DATA_DIR`, otherwise `$XDG_DATA_HOME/ohmyhack/`, otherwise `~/.local/share/ohmyhack/` (or `.ohmyhack/` without a home directory).

## Examples

See [provider examples](../examples/providers/README.md) for local and cloud endpoints, and [policy examples](../examples/policies/README.md) for read-only auditing and execution limits.

## Create, validate, and edit

- `ohmyhack init` writes a commented template without secrets; `init --dry-run` shows the path and template without writing. `config template` prints the template alone.
- `ohmyhack config validate` reports errors and warnings. Errors include an empty or disabled default provider, no enabled providers, zero limits, budgets below the minima above, malformed provider URL schemes, blank credential variable names, and an empty database path. Warnings include missing provider entries, unusually high limits, relaxed security settings, incomplete provider settings, and relative storage paths. Validation failures exit with code `1`.
- `ohmyhack config set-policy read-only` and `ohmyhack model set qwen3-coder` update the TOML and discard comments. Edit manually and validate afterward if you want to keep comments.
- The configuration writer applies `0600` on Unix. Before sharing a configuration, remove private endpoints and paths.
