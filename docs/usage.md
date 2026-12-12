# Using OhMyHack

## Choose a mode

| Task | Command | What happens |
| --- | --- | --- |
| Find files by name | `ohmyhack search auth` | Searches local paths, not file contents. |
| Preview a review | `ohmyhack run --live --preview --file README.md "Summarize this document"` | Prints the prompt and attachment locally without contacting a provider. |
| Send a reviewed prompt | `ohmyhack run --live --confirm --file README.md "Summarize this document"` | Sends the exact preview only after you type `yes`. No tools run. |
| Inspect local records | `ohmyhack tools list` or `ohmyhack engagement list` | Lists tools or scope records. Neither command contacts targets. |

The current directory is the workspace unless you pass `--workspace /path/to/project`. Attachment paths are relative to that workspace.

## Configure a provider

1. Run `ohmyhack init` once. If a configuration already exists, locate it with `ohmyhack config path` and edit it rather than overwriting it.
2. Choose a trusted endpoint and a model it serves. See [provider examples](../examples/providers/README.md). The config stores the **name** of the API-key environment variable, not its value.
3. Set `allow_provider_requests = true` in the existing `[security]` section to permit requests, including requests to local providers. This setting is separate from the tool policy `allow_network`.
4. Run `ohmyhack config validate`. Preview the prompt, then replace `--preview` with `--confirm` when you are ready to review and send a snapshot in one process.

You can attach up to eight files of up to 8 KiB each. Review the preview before sending: path checks do not scan file contents for secrets.

## Data retention

Agent sessions may retain prompts, responses, tool arguments, and results. The separate `run --live --history PATH` option stores text conversations locally. Treat both as sensitive. See [feature status](status.md) for current integration limits and the [CLI reference](cli-reference.md) for flags.
