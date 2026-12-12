//! Controlled execution layer.
//!
//! This crate is the only place allowed to touch the operating system on behalf
//! of a tool. It provides:
//!
//! - canonical, symlink-aware workspace containment ([`boundary`]),
//! - bounded reads, atomic writes, and directory listing ([`filesystem`]),
//! - explicit-executable process execution with timeouts, output caps,
//!   environment allowlisting, and cancellation ([`process`]),
//! - honest sandbox capability reporting ([`sandbox`]).
//!
//! "Restricted execution" is not the same as "isolated execution". Phase 0
//! provides approval boundaries, workspace containment, timeouts, and resource
//! caps. Landlock/seccomp/container isolation is Phase 3.

pub mod boundary;
pub mod environment;
pub mod error;
pub mod filesystem;
pub mod output;
pub mod process;
pub mod sandbox;
pub mod timeout;

pub use boundary::WorkspaceBoundary;
pub use environment::EnvPolicy;
pub use error::{FileError, PathError, ProcessError};
pub use filesystem::{DeleteResult, DirEntryInfo, EntryKind, FileSystem, ReadResult, WriteResult};
pub use process::{ProcessExecutor, ProcessOutput, ProcessSpec};
pub use sandbox::{IsolationLevel, SandboxCapabilities, SandboxStatus, detect_sandbox};
