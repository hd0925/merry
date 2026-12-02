//! Reusable interactive terminal UI library and virtual terminal driver for Merry.
//!
//! This crate owns Merry's `ratatui`-based interactive TUI, its transport-agnostic
//! [`TerminalSession`] (real TTY stdio or virtual VT/ANSI byte stream), explicit
//! [`TuiConfig`] / [`TuiProviderConfig`] / [`TuiProcessConfig`] configuration,
//! and the [`TuiSession`] virtual-terminal runner handle.
//!
//! It consumes lower Merry runtime, provider, MCP, and process capabilities
//! through [`merry`] and shared application configuration through [`merry_app`]
//! (plus optional `merry-web`), staying free of CLI argument parsing (`clap`),
//! process-global logging initialization, and platform ACL FFI.

/// Crate version shown by the startup banner.
pub const RELEASE_VERSION: &str = env!("CARGO_PKG_VERSION");

/// Commit the binary was built from, shown next to the version.
///
/// `build.rs` resolves it from git and appends `-dirty` when the working tree
/// had uncommitted changes; builds outside a git checkout read `unknown`.
pub const BUILD_COMMIT: &str = env!("MERRY_BUILD_COMMIT");

/// Wall-clock build time, as `YYYY-MM-DD HH:MM:SS UTC`.
///
/// Stamped by `build.rs` so the startup banner distinguishes binaries built
/// from the same commit, and so a stale binary is visible at a glance.
pub const BUILD_TIME: &str = env!("MERRY_BUILD_TIME");

mod session;
mod tui;
#[cfg(feature = "web")]
mod web;

#[cfg(test)]
pub(crate) use merry_app::testing;
pub(crate) use merry_app::{
    apply_patch_argument, cli_error, coding, config, herdr, mcp_tools, permission_prompt,
    program_status, provider_config, provider_management, runtime_config, runtime_selection,
    session_id, text, tool_display, workspace_permissions, workspace_trust,
};

pub use merry_app::cli_error::CliError as TuiError;
pub use merry_app::coding::{
    AutoFallback, PermissionMode, RuntimeRoleProviderConfig, SandboxMode, TuiFlagOverrides,
};
pub use merry_app::config::{
    BrandMarkMode, ConfiguredProviderKind, CopyButtonPosition, HeaderItemKind, ProviderAlias,
    TextSizingMode, ThemePreset, TuiKeymapToml, TuiThemeToml, TuiUiConfig, validate_tui_config,
};
pub use merry_app::program_status::{ProgramStatusKind, ProgramStatusReport, ProgramStatusTracker};
pub use session::TuiSession;
pub use tui::{
    LaunchMode,
    config::{RunnerProcessBackend, TuiConfig, TuiProcessConfig, TuiProviderConfig},
    run as run_desktop, run_with_config as run,
    terminal::{ColorSupport, TerminalSession},
    theme::TuiTheme,
    trust_dialog::prompt_owned as prompt_workspace_trust,
    virtual_terminal::{
        VirtualInputError, VirtualOutputSink, VirtualSize, VirtualTerminalConfig,
        VirtualTerminalHandle,
    },
};
