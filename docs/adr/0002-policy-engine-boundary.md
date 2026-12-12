# ADR 0002 — Policy is a separate deterministic engine

**Status:** Accepted

## Context

Model output is untrusted. A proposed action cannot authorize itself, and enforcement should not depend on which provider produced it.

## Decision

Evaluate typed `PolicyAction` values against security configuration in `ohmyhack-policy`. Include the relevant workspace and path information in evaluation. The engine makes a decision; the runtime handles any approval requirement and prevents denied calls from reaching execution. The tool registry validates and dispatches calls but does not confer permission.

## Consequences

Policy tests do not need a model. The runtime must accurately map tool behavior to actions; adding a tool requires reviewing that mapping. See [Design](../design.md) and [Security](../security.md).

## Alternatives

Per-tool policy would duplicate rules, while model-based authorization would make enforcement depend on untrusted output.
