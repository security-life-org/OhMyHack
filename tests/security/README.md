# Security regression fixtures

Keep regression tests beside the policy, executor, or CLI code they exercise. Cover rejected paths, symlink handling, sensitive-path denials, and approval failures with synthetic data. Create temporary files and symlinks at test time rather than committing them. See the [security model](../../docs/security.md) for the guarantees and limitations under test.
