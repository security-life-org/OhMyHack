# ADR 0005 — Configuration references secrets by environment variable

**Status:** Accepted

## Context

API key values in configuration files can leak through backups, diagnostics and commits. Platform-specific credential stores add integration work.

## Decision

Configure the environment-variable name in `api_key_env`, not the API key value. Resolve the value at runtime. Diagnostics may show whether the key is present, but must not display it. Child process environments must remain restricted rather than inheriting credentials implicitly.

## Consequences

Users must provision the environment separately. This keeps key values out of the configuration contract, but does not make all configuration, logs or process environments safe to share. See [Configuration](../configuration.md).

## Alternatives

Inline values are convenient but expose secrets in files. A platform credential store could be considered later without making plaintext values part of the configuration contract.
