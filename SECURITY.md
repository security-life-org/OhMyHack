# Security policy

## Report privately

Email `sudo3rs@security-life.org` with the subject `[OhMyHack security]`. Do not open a public issue. Include the version or commit, affected platform, relevant configuration with secrets removed, and a description of the impact. Do not include customer data or credentials. Please allow time to investigate and coordinate disclosure.

## Security boundaries

OhMyHack is alpha and is not a sandbox for untrusted workspaces. A child process has your local OS permissions; tool approval and `allow_network = false` are not OS-level containment. Agent sessions and text history may retain sensitive content. For a review that does not execute tools or send data, use [offline preview](docs/usage.md).

Reports about policy bypasses, unexpected process execution, workspace escapes, or credential disclosure are welcome. See the [threat model](docs/security.md). Support is limited to the current branch; older versions do not receive backports.
