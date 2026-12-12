# ADR 0004 — In-memory store by default, SQLite behind a feature

**Status:** Accepted

## Context

Ephemeral runs do not need a database; users who need history across launches need durable storage.

## Decision

Use `SessionStore` as the storage interface. `InMemoryStore` is available by default. `SqliteSessionStore` is gated by the `ohmyhack-session` crate's `sqlite` feature, exposed by the CLI's `sqlite` feature. In-memory records are lost when the process exits. SQLite schema changes use migrations.

## Consequences

Default builds avoid the optional SQLite dependency, but both stores must obey shared contracts. CI exercises both default and all-feature builds. See the [data model](../data-model.md) and [testing guide](../testing.md).

## Alternatives

Always requiring SQLite would add a dependency for ephemeral runs. Supporting only memory would rule out durable session history.
