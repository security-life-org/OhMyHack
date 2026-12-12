# Tool examples

[`read_file.toml`](read_file.toml) illustrates a tool definition and its input schema. It is a reference example, not a plugin loaded by the CLI. The implementation lives in `crates/ohmyhack-tools/src/builtins/`.

Run `ohmyhack tools list` for the current catalog and `ohmyhack tools info read_file` for the runtime definition. The catalog has 14 implemented built-ins and no stubs.

## Implementing a tool

1. Read the [tool development guide](../../docs/tool-development.md).
2. Implement the `Tool` trait and add the tool to the registry.
3. Define the input schema, permission, timeout, and output limit. Reject unknown fields with `additionalProperties: false` where appropriate.
4. Test successful calls, invalid inputs, and relevant policy and containment failures.
