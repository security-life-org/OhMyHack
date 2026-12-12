# ADR 0007 — MCP tools are namespaced external trust boundaries

**Status:** Accepted

## Context

External MCP servers advertise tools and return data outside the harness's direct control. Bare tool names would obscure their origin and could collide with local names.

## Decision

Use provider-visible names of the form `mcp__<server>__<tool>`, with sanitized components. The manager works with explicitly registered clients and rejects unknown servers or tools that are not advertised. Discovery fails explicitly if a registered server fails. An advertised tool is not automatically authorized: definitions carry `PermissionKind::Mcp`, and external output remains untrusted. The manager does not launch server processes.

## Consequences

Names identify the source more clearly but are longer. A failing server can block aggregate discovery rather than silently producing a partial catalog. Sanitization is not itself a uniqueness guarantee. See [MCP integration](../mcp-integration.md) for implementation status.

## Alternatives

Bare names make provenance ambiguous. Silent partial discovery would conceal broken integrations.
