# ADR 0006 — Heuristic token estimates with bounded budget accounting

**Status:** Accepted

## Context

Models tokenize text differently. The harness needs to limit prompt growth without requiring an exact tokenizer for each provider.

## Decision

Estimate text cost at roughly one token per four UTF-8 bytes. Account for per-message overhead where applicable, reserve space for a response, and track allocations against the available budget. Truncate only at valid UTF-8 boundaries. Keep provider-reported usage separate from local estimates.

## Consequences

Budget arithmetic is deterministic, but the estimate can over- or under-count actual tokens. A provider can still reject a request as too large. See [`budget.rs`](../../crates/ohmyhack-context/src/budget.rs).

## Alternatives

Model-specific tokenizers improve precision but add dependencies and maintenance. No budget leaves prompt growth uncontrolled.
