use std::path::PathBuf;

use clap::{Args, Parser, Subcommand};

use crate::commands::completion::CompletionArgs;
use crate::commands::dashboard::DashboardArgs;
use crate::commands::doctor::DoctorArgs;
use crate::commands::editor::EditorArgs;
use crate::commands::export::{BackupArgs, DocArgs, ExportArgs, ImportArgs};
use crate::commands::init::InitArgs;
use crate::commands::lifecycle::LifecycleArgs;
use crate::commands::pm::{
    ApprovalArgs, DeliverableArgs, IssueArgs, MilestoneArgs, TaskArgs, WorkItemSubArgs,
};
use crate::commands::project::ProjectArgs;
use crate::commands::run::RunArgs;
use crate::commands::template::TemplateArgs;
use crate::commands::work::WorkArgs;
use crate::commands::workspace::WorkspaceArgs;

/// Root AIKYA command-line interface.
#[derive(Debug, Parser)]
#[command(
    name = "aikya",
    version,
    about = "Manage project lifecycles, work items, workspaces, and toolchains.",
    disable_help_subcommand = false
)]
pub struct Cli {
    #[arg(long, global = true, help = "Emit one JSON envelope on stdout.")]
    pub json: bool,

    #[arg(long, global = true, help = "Emit tab-separated fields on stdout.")]
    pub tsv: bool,

    #[arg(short, long, global = true, help = "Suppress non-essential output.")]
    pub quiet: bool,

    #[arg(long, global = true, value_name = "PATH", help = "Override configuration file path.")]
    pub config: Option<PathBuf>,

    #[arg(long, global = true, value_name = "PATH", help = "Select project root directory.")]
    pub project: Option<PathBuf>,

    #[arg(long, global = true, help = "Disable interactive pickers and prompts.")]
    pub no_interactive: bool,

    #[arg(short, long, global = true, help = "Confirm destructive actions automatically.")]
    pub yes: bool,

    #[command(subcommand)]
    pub command: Commands,
}

#[derive(Debug, Subcommand)]
pub enum Commands {
    #[command(about = "Initialize a project manifest and project database.")]
    Init(InitArgs),

    #[command(about = "Manage project identity and cross-project registry entries.")]
    Project(ProjectArgs),

    #[command(about = "Inspect and advance lifecycle phases and gates.")]
    Lifecycle(LifecycleArgs),

    #[command(about = "List, show, and validate lifecycle templates.")]
    Template(TemplateArgs),

    #[command(about = "Create and track project requirements.")]
    Requirement(WorkItemSubArgs),

    #[command(about = "Create, search, and link project issues.")]
    Issue(IssueArgs),

    #[command(about = "Manage project tasks and toolchain task detection.")]
    Task(TaskArgs),

    #[command(about = "Track milestones and compute completion progress.")]
    Milestone(MilestoneArgs),

    #[command(about = "Manage deliverables and acceptance evidence.")]
    Deliverable(DeliverableArgs),

    #[command(about = "Record gate approvals and inspect the audit log.")]
    Approval(ApprovalArgs),

    #[command(about = "Select and update active work items.")]
    Work(WorkArgs),

    #[command(about = "Execute toolchain workflows and inspect execution history.")]
    Run(RunArgs),

    #[command(about = "Manage Tmux workspace sessions and layout detection.")]
    Workspace(WorkspaceArgs),

    #[command(about = "Route files to the Managed Editor or local Neovim.")]
    Editor(EditorArgs),

    #[command(about = "Display a summary of project lifecycle and workspaces.")]
    Dashboard(DashboardArgs),

    #[command(about = "Export project database records to JSONL or Markdown.")]
    Export(ExportArgs),

    #[command(about = "Import project records from a JSONL export file.")]
    Import(ImportArgs),

    #[command(about = "Create and verify project database backups.")]
    Backup(BackupArgs),

    #[command(about = "Render generated project documentation files.")]
    Doc(DocArgs),

    #[command(about = "Check host binaries, capabilities, and store integrity.")]
    Doctor(DoctorArgs),

    #[command(about = "Validate and display the project manifest.")]
    Config(ConfigArgs),

    #[command(about = "Get or set the active runtime theme variant.")]
    Theme(ThemeArgs),

    #[command(about = "Inspect keybinding registry declarations.")]
    Keybindings(KeybindingsArgs),

    #[command(about = "Generate shell completion scripts.")]
    Completion(CompletionArgs),

    #[command(about = "Print build, schema, and template versions.")]
    Version,
}

#[derive(Debug, Args)]
pub struct ConfigArgs {
    #[command(subcommand)]
    pub command: ConfigCommand,
}

#[derive(Debug, Subcommand)]
pub enum ConfigCommand {
    #[command(about = "Validate the project manifest schema.")]
    Validate,
    #[command(about = "Print the resolved project manifest.")]
    Show,
    #[command(about = "Print the resolved project manifest file path.")]
    Path,
}

#[derive(Debug, Args)]
pub struct ThemeArgs {
    #[command(subcommand)]
    pub command: ThemeCommand,
}

#[derive(Debug, Subcommand)]
pub enum ThemeCommand {
    #[command(about = "Read the active runtime theme variant.")]
    Get,
    #[command(about = "Set the runtime theme variant.")]
    Set {
        #[arg(help = "Theme variant name such as dark or light.")]
        variant: String,
    },
}

#[derive(Debug, Args)]
pub struct KeybindingsArgs {
    #[command(subcommand)]
    pub command: KeybindingsCommand,
}

#[derive(Debug, Subcommand)]
pub enum KeybindingsCommand {
    #[command(about = "Show the keybinding registry path and summary.")]
    Show,
    #[command(about = "List declared keybinding layers.")]
    List,
    #[command(about = "Report keybinding registry validation status.")]
    Check,
}

#[cfg(test)]
mod tests {
    use super::Cli;
    use clap::CommandFactory;

    fn check_ste_text(label: &str, text: &str) {
        assert!(!text.contains(';'), "{label} contains semicolon: {text}");
        let lower = text.to_ascii_lowercase();
        for contraction in [
            "don't", "can't", "won't", "isn't", "aren't", "doesn't", "didn't", "it's", "that's",
        ] {
            assert!(
                !lower.contains(contraction),
                "{label} contains contraction `{contraction}`: {text}"
            );
        }
        let words = text.split_whitespace().count();
        assert!(words <= 20, "{label} exceeds 20 words ({words}): {text}");
    }

    fn walk_command(cmd: &clap::Command) {
        if let Some(about) = cmd.get_about() {
            check_ste_text(cmd.get_name(), &about.to_string());
        }
        for arg in cmd.get_arguments() {
            if let Some(help) = arg.get_help() {
                check_ste_text(arg.get_id().as_str(), &help.to_string());
            }
        }
        for sub in cmd.get_subcommands() {
            walk_command(sub);
        }
    }

    #[test]
    fn cli_graph_is_valid_and_ste_compliant() {
        let cmd = Cli::command();
        cmd.clone().debug_assert();
        walk_command(&cmd);

        let expected = [
            "init",
            "project",
            "lifecycle",
            "template",
            "requirement",
            "issue",
            "task",
            "milestone",
            "deliverable",
            "approval",
            "work",
            "run",
            "workspace",
            "editor",
            "dashboard",
            "export",
            "import",
            "backup",
            "doc",
            "doctor",
            "config",
            "theme",
            "keybindings",
            "completion",
            "version",
        ];
        for name in expected {
            assert!(
                cmd.find_subcommand(name).is_some(),
                "missing subcommand `{name}`"
            );
        }
    }
}
