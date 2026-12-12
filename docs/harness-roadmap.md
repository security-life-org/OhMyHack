# Unified harness roadmap

These tools are design references, not bundled integrations.

| Reference | Design idea | ohmyhack status |
| --- | --- | --- |
| AMP / Pi | Extensible command and tool interfaces | Planned |
| Codex | Review changes and approve actions before execution | Approval prompts available; richer diff review planned |
| [OpenCode](https://opencode.ai/docs/cli) | Local provider selection and terminal workflows | Local providers and `run --live` available |
| Claude Code | Project context and session navigation | Live chat available; navigation can improve |
| Aider | Repository maps and readable diffs | Local path search, heuristic symbol lookup, and a Git diff tool available; parser-backed maps planned |

## Priorities

1. **Preview and approval.** Show the destination and the exact content selected for transmission. Confirmation sends the captured snapshot; a denial sends nothing.
2. **Defensive findings.** Support evidence references such as `file:line` and operator review before export. Local findings review and export are available; they do not independently verify evidence.
3. **Session and navigation.** Improve local history and navigation without automatically sending history to a different provider.
4. **Extensions.** Start with reviewed tool definitions and configuration templates. Keep permissions explicit.
