# ADR 0001 — Single Rust workspace with a strict dependency direction

**Status:** Accepted

## Context

The project needs independently testable components without the release overhead of several repositories. Security boundaries should be visible in crate manifests.

## Decision

Use one Cargo workspace with edition 2024 and resolver 3. Keep shared types in `ohmyhack-core`, which does not depend on sibling crates. Domain crates must not depend on their consumers. Tools use lower-level workspace and executor services; the agent composes domain services; the CLI assembles the application. The workspace forbids unsafe Rust in crates that inherit its lint settings.

## Consequences

Crate boundaries make dependencies easier to review. Changes to shared contracts may require coordinated updates, and types should move into `core` only when genuinely shared. See [Structure](../structure.md) for the current workspace layout.

## Alternatives

A single crate would leave dependency direction largely to convention. Separate repositories would add versioning and CI overhead.
