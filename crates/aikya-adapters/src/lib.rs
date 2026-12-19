//! Synchronous process runner, capability detector, project, toolchain, Git, Tmux, Neovim, doctor, and picker adapters.

pub mod capability;
pub mod doctor;
pub mod error;
pub mod git;
pub mod nvim;
pub mod picker;
pub mod process;
pub mod project;
pub mod tmux;
pub mod toolchains;

pub use nvim as neovim;
pub use toolchains as toolchain;

pub use capability::{find_in_path, CapabilityDetector, ProbeSpec, ToolCapability};
pub use error::{AdapterError, AdapterResult};
pub use git::{
    parse_status_porcelain_z, parse_worktree_porcelain_z, CliGitAdapter, GitAdapter,
    GitStatusEntry, GitWorktreeEntry, WorktreeInfo,
};
pub use nvim::{
    CliNeovimAdapter, EditorOpenRequest, EditorRouteResult, ManagedEditorMeta, NeovimAdapter,
    RuntimeRoot, MAX_SUN_PATH_BYTES, MAX_XDG_RUNTIME_BYTES,
};
pub use picker::{AutoPickerAdapter, PickerAdapter};
pub use process::{MockProcessRunner, ProcessOutput, ProcessRunner, ProcessSpec, StdProcessRunner};
pub use tmux::{
    runway_session_name, session_name_for, CliTmuxAdapter, TmuxAdapter, TmuxServerIdentity,
    TmuxSession,
};
pub use toolchains::{
    adapter_for, all_toolchain_adapters, detect_toolchains, discover_all_tasks, CppAdapter,
    GoAdapter, PythonAdapter, RustAdapter, ToolchainAction, ToolchainAdapter, ToolchainTask,
    ZigAdapter,
};
