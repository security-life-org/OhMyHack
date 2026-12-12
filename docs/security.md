# Security model

Treat model output, repository instructions, and MCP responses as untrusted. Review the provider endpoint and payload before sharing workspace data. Use the agent only in a trusted checkout.

| Boundary | What the project does | What it does not do |
| --- | --- | --- |
| Provider requests | Requires explicit opt-in in CLI flows; text completion can preview and confirm a snapshot. | Does not redact secrets in attachments or control provider retention. |
| Filesystem | Policy evaluates individual path actions; the filesystem executor checks workspace boundaries and rejects symlinks on resolution. | Does not sandbox subprocesses or guarantee race-free path handling. Do not assume every tool uses identical path checks. |
| Process execution | The process executor uses explicit arguments, a filtered environment, and resource limits such as timeouts and output caps. | Does not restrict what approved programs can access at the OS level. Test runners execute project code. |
| MCP | Treats configured servers as external programs and their output as untrusted. | A cleared environment does not isolate a server from the filesystem or network. |
| Session and audit data | Records session and policy activity. The engagement ledger links entries by hash and can be verified locally. | Session data may contain sensitive content. An unanchored local hash chain is not proof against deliberate rewriting or truncation. |

`allow_network` is a tool policy setting, not a firewall. `allow_provider_requests` is separate. `doctor` reports sandbox capability information; it does not enable kernel isolation.

To report a security issue privately, follow [SECURITY.md](../SECURITY.md).
