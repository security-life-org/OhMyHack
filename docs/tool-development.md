# Tool development

## Contract

Implement the [`Tool` trait](../crates/ohmyhack-tools/src/traits.rs). `definition()` returns a `ToolDefinition`; async `execute(input, context)` receives a JSON value and `ToolContext` and returns `Result<ToolOutput, ToolError>`. Prefer a narrowly scoped, read-only capability when it is sufficient, such as inspecting metadata for a file inside the workspace.

## Definition and validation

- Choose a stable, unique name and describe the effect accurately.
- Declare the smallest usable JSON schema, including required fields and expected types. Match category and permission metadata to the actual behavior.
- The [registry](../crates/ohmyhack-tools/src/registry.rs) validates supported schema constraints before dispatch. Enforce semantic constraints in the implementation; schema validation is not authorization.

## Execution and registration

Use the supplied workspace and executor boundaries for file or process operations. Treat inputs as untrusted. Avoid shell interpretation, implicit external access and inherited secrets. Bound input, execution time and output; return a typed error rather than pretending an incomplete operation succeeded.

`ToolRegistry::register` takes a working implementation. `register_stub` records a definition without an implementation; it must not execute or return successful placeholder data. Registry dispatch is not a substitute for runtime policy and approval. Review how a capability is mapped to a policy action before exposing it to a model. See [Architecture](architecture.md) and [Security](security.md).

## Testing and review

Use temporary workspaces and harmless fixtures. Cover normal results, malformed arguments, out-of-workspace paths, typed failures and output bounds. At the runtime boundary, verify that denied requests never invoke the tool. Run `cargo test -p ohmyhack-tools --locked`; see [Testing](testing.md) for the full checks.
