# Policy examples

These files illustrate `[security]` and `[execution]` settings. Sensitive-path protections and executor restrictions still apply.

| File | Mode | Purpose |
| --- | --- | --- |
| `read-only.toml` | `read_only` | Audit or review without workspace changes |
| `interactive.toml` | `interactive` | Require approval for writes, shell commands, and tests |
| `auto-approve.toml` | `auto_approve` | Illustrate reduced prompting; prefer `interactive` for routine use |
| `external-read.toml` | `interactive` | Illustrate the two policy flags needed to consider external paths; approval and executor checks still apply |

```bash
ohmyhack --config examples/policies/read-only.toml security audit
```
