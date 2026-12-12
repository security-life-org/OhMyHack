# MCP integration

MCP servers are external processes and a separate trust boundary. The stdio client supports initialization, discovery, and tool calls over newline-delimited JSON-RPC. The manager namespaces advertised tools and rejects calls to tools that are not advertised. The CLI does not automatically attach a router merely because `mcp_call` appears in the tool catalog.

Only configure servers whose binaries, arguments, and environment you trust. The transport requires an absolute executable path and starts with a cleared environment before adding configured variables. This is not a sandbox: a server process runs with your OS permissions. Keep credentials out of project files, and treat tool descriptions and results as untrusted data.

See [the architecture](architecture.md) and [security notes](security.md) for the host and policy boundaries.
