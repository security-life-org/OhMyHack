# ADR 0003 — Unimplemented features fail closed with explicit errors

**Status:** Accepted

## Context

An interface may be available before its implementation. Placeholder success can lead users and scripts to act on results that were never produced.

## Decision

Return an explicit typed error for unsupported operations. Use the component's `NotImplemented` error where defined; the CLI reserves exit status `5` for not-implemented failures. Do not silently substitute mock data, a no-op, or a backend with broader permissions.

## Consequences

Tests can distinguish an unavailable operation from a successful one. A catalog entry may describe an unavailable capability, so documentation and diagnostics must make availability clear. See [current status](../status.md).

## Alternatives

Returning placeholder success misrepresents state. Hiding all incomplete features leaves users with no indication that a recognizable capability is planned or unavailable.
