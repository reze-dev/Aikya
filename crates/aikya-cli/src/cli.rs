use std::path::PathBuf;

use clap::{Args, Parser, Subcommand, ValueEnum};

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
    Dashboard,

    #[command(about = "Export project database records to JSONL or Markdown.")]
    Export(ExportArgs),

    #[command(about = "Import project records from a JSONL export file.")]
    Import(ImportArgs),

    #[command(about = "Create and verify project database backups.")]
    Backup(BackupArgs),

    #[command(about = "Render generated project documentation files.")]
    Doc(DocArgs),

    #[command(about = "Check host binaries, capabilities, and store integrity.")]
    Doctor,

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
pub struct InitArgs {
    #[arg(value_name = "PATH", help = "Target directory for project initialization.")]
    pub path: Option<PathBuf>,

    #[arg(long, help = "Assign project display name.")]
    pub name: Option<String>,

    #[arg(long, help = "Assign project slug identifier.")]
    pub slug: Option<String>,

    #[arg(long, default_value = "software-v1", help = "Select lifecycle template identifier.")]
    pub template: String,

    #[arg(long, help = "Set primary language toolchain identifier.")]
    pub toolchain: Option<String>,
}

#[derive(Debug, Args)]
pub struct ProjectArgs {
    #[command(subcommand)]
    pub command: ProjectCommand,
}

#[derive(Debug, Subcommand)]
pub enum ProjectCommand {
    #[command(about = "Resolve project root and Git worktree identity.")]
    Resolve {
        #[arg(value_name = "PATH", help = "Directory path to resolve.")]
        path: Option<PathBuf>,
    },
    #[command(about = "List registered projects in the cross-project index.")]
    List,
    #[command(about = "Show current project state and manifest metadata.")]
    Info,
    #[command(about = "Register the current project in the cross-project index.")]
    Register,
    #[command(about = "Remove a project from the cross-project index.")]
    Remove {
        #[arg(help = "Project identifier or slug to remove.")]
        id_or_slug: String,
    },
}

#[derive(Debug, Args)]
pub struct LifecycleArgs {
    #[command(subcommand)]
    pub command: LifecycleCommand,
}

#[derive(Debug, Subcommand)]
pub enum LifecycleCommand {
    #[command(about = "Show current phase and available transitions.")]
    Status,
    #[command(about = "List phases defined by the active template.")]
    Phases,
    #[command(about = "Check gate readiness for a lifecycle transition.")]
    Check {
        #[arg(help = "Transition identifier to evaluate.")]
        transition_id: String,
    },
    #[command(about = "Execute a lifecycle transition after gate checks pass.")]
    Advance {
        #[arg(help = "Transition identifier to apply.")]
        transition_id: String,
        #[arg(long, default_value = "cli", help = "Actor recorded on the audit event.")]
        actor: String,
        #[arg(long, default_value = "Lifecycle transition", help = "Reason recorded on the transition.")]
        rationale: String,
    },
    #[command(about = "Show recorded lifecycle transition history.")]
    History,
}

#[derive(Debug, Args)]
pub struct TemplateArgs {
    #[command(subcommand)]
    pub command: TemplateCommand,
}

#[derive(Debug, Subcommand)]
pub enum TemplateCommand {
    #[command(about = "List built-in lifecycle templates.")]
    List,
    #[command(about = "Show phases and transitions for a template.")]
    Show {
        #[arg(help = "Template identifier to display.")]
        id: String,
    },
    #[command(about = "Validate a lifecycle template TOML file.")]
    Validate {
        #[arg(help = "Path to the template TOML file.")]
        path: PathBuf,
    },
}

#[derive(Debug, Args)]
pub struct WorkItemSubArgs {
    #[command(subcommand)]
    pub command: SimpleWorkItemCommand,
}

#[derive(Debug, Subcommand)]
pub enum SimpleWorkItemCommand {
    #[command(about = "Create a work item in the project database.")]
    Create {
        #[arg(long, help = "Unique short key for the item.")]
        key: String,
        #[arg(long, help = "Short descriptive title for the item.")]
        title: String,
        #[arg(long, default_value = "", help = "Detailed item description.")]
        description: String,
        #[arg(long, default_value = "p2", help = "Priority value from p0 to p3.")]
        priority: String,
        #[arg(long, help = "Associated lifecycle phase identifier.")]
        phase: Option<String>,
        #[arg(long, help = "Associated milestone identifier or key.")]
        milestone: Option<String>,
    },
    #[command(about = "List work items of this category.")]
    List {
        #[arg(long, help = "Filter items by status.")]
        status: Option<String>,
    },
    #[command(about = "Show details for one work item.")]
    Show {
        #[arg(help = "Work item identifier or key.")]
        id_or_key: String,
    },
    #[command(about = "Update work item status.")]
    Status {
        #[arg(help = "Work item identifier or key.")]
        id_or_key: String,
        #[arg(help = "Target status value.")]
        status: String,
    },
}

#[derive(Debug, Args)]
pub struct IssueArgs {
    #[command(subcommand)]
    pub command: IssueCommand,
}

#[derive(Debug, Subcommand)]
pub enum IssueCommand {
    #[command(about = "Create an issue or defect in the project database.")]
    Create {
        #[arg(long, help = "Unique short key for the issue.")]
        key: String,
        #[arg(long, help = "Short descriptive title for the issue.")]
        title: String,
        #[arg(long, default_value = "issue", help = "Work item kind such as issue or defect.")]
        kind: String,
        #[arg(long, default_value = "", help = "Detailed issue description.")]
        description: String,
        #[arg(long, default_value = "p2", help = "Priority value from p0 to p3.")]
        priority: String,
        #[arg(long, help = "Associated lifecycle phase identifier.")]
        phase: Option<String>,
        #[arg(long, help = "Associated milestone identifier.")]
        milestone: Option<String>,
    },
    #[command(about = "List issues in the project database.")]
    List {
        #[arg(long, help = "Filter issues by status.")]
        status: Option<String>,
    },
    #[command(about = "Show details for one issue.")]
    Show {
        #[arg(help = "Issue identifier or key.")]
        id_or_key: String,
    },
    #[command(about = "Update issue status.")]
    Status {
        #[arg(help = "Issue identifier or key.")]
        id_or_key: String,
        #[arg(help = "Target status value.")]
        status: String,
    },
    #[command(about = "Search work items using SQLite FTS5.")]
    Search {
        #[arg(help = "Full-text search query.")]
        query: String,
    },
    #[command(about = "Add a blocking edge in the dependency graph.")]
    Depend {
        #[arg(help = "Blocker work item identifier or key.")]
        blocker: String,
        #[arg(help = "Blocked work item identifier or key.")]
        blocked: String,
    },
}

#[derive(Debug, Args)]
pub struct TaskArgs {
    #[command(subcommand)]
    pub command: TaskCommand,
}

#[derive(Debug, Subcommand)]
pub enum TaskCommand {
    #[command(about = "Create a task in the project database.")]
    Create {
        #[arg(long, help = "Unique short key for the task.")]
        key: String,
        #[arg(long, help = "Short descriptive title for the task.")]
        title: String,
        #[arg(long, default_value = "", help = "Detailed task description.")]
        description: String,
        #[arg(long, default_value = "p2", help = "Priority value from p0 to p3.")]
        priority: String,
        #[arg(long, help = "Associated lifecycle phase identifier.")]
        phase: Option<String>,
        #[arg(long, help = "Associated milestone identifier.")]
        milestone: Option<String>,
    },
    #[command(about = "List tasks stored in the project database.")]
    List {
        #[arg(long, help = "Filter tasks by status.")]
        status: Option<String>,
    },
    #[command(about = "Detect passive toolchain tasks without running project scripts.")]
    Detect {
        #[arg(value_name = "PATH", help = "Directory to inspect for toolchain markers.")]
        path: Option<PathBuf>,
    },
    #[command(about = "Update task status.")]
    Status {
        #[arg(help = "Task identifier or key.")]
        id_or_key: String,
        #[arg(help = "Target status value.")]
        status: String,
    },
}

#[derive(Debug, Args)]
pub struct MilestoneArgs {
    #[command(subcommand)]
    pub command: MilestoneCommand,
}

#[derive(Debug, Subcommand)]
pub enum MilestoneCommand {
    #[command(about = "Create a milestone in the project database.")]
    Create {
        #[arg(long, help = "Unique short key for the milestone.")]
        key: String,
        #[arg(long, help = "Milestone display title.")]
        title: String,
        #[arg(long, default_value = "", help = "Milestone description.")]
        description: String,
        #[arg(long, help = "Associated lifecycle phase identifier.")]
        phase: Option<String>,
    },
    #[command(about = "List milestones in the project database.")]
    List,
    #[command(about = "Compute milestone completion from linked items and deliverables.")]
    Progress {
        #[arg(help = "Milestone identifier or key.")]
        id_or_key: String,
    },
}

#[derive(Debug, Args)]
pub struct DeliverableArgs {
    #[command(subcommand)]
    pub command: DeliverableCommand,
}

#[derive(Debug, Subcommand)]
pub enum DeliverableCommand {
    #[command(about = "Create a deliverable tracked against a lifecycle phase.")]
    Create {
        #[arg(long, help = "Unique key matching template requirements.")]
        key: String,
        #[arg(long, help = "Deliverable display title.")]
        title: String,
        #[arg(long, help = "Target lifecycle phase identifier.")]
        phase: String,
        #[arg(long, default_value = "", help = "Deliverable description.")]
        description: String,
        #[arg(long, help = "Optional milestone identifier.")]
        milestone: Option<String>,
    },
    #[command(about = "List deliverables in the project database.")]
    List {
        #[arg(long, help = "Filter deliverables by phase identifier.")]
        phase: Option<String>,
    },
    #[command(about = "Submit deliverable evidence for review.")]
    Submit {
        #[arg(help = "Deliverable identifier or key.")]
        id_or_key: String,
        #[arg(long, help = "Evidence path or URI.")]
        evidence: Option<String>,
    },
    #[command(about = "Accept a submitted deliverable.")]
    Accept {
        #[arg(help = "Deliverable identifier or key.")]
        id_or_key: String,
        #[arg(long, help = "Evidence path or URI.")]
        evidence: Option<String>,
    },
    #[command(about = "Reject a deliverable with a rationale.")]
    Reject {
        #[arg(help = "Deliverable identifier or key.")]
        id_or_key: String,
        #[arg(long, default_value = "Rejected during review", help = "Rejection rationale.")]
        rationale: String,
    },
}

#[derive(Debug, Args)]
pub struct ApprovalArgs {
    #[command(subcommand)]
    pub command: ApprovalCommand,
}

#[derive(Debug, Subcommand)]
pub enum ApprovalCommand {
    #[command(about = "Record an explicit approval decision in the project database.")]
    Record {
        #[arg(long, default_value = "lifecycle_transition", help = "Approval target category.")]
        target_type: String,
        #[arg(long, help = "Target transition or entity identifier.")]
        target_id: String,
        #[arg(long, default_value = "approved", help = "Decision value.")]
        decision: String,
        #[arg(long, default_value = "cli", help = "Approver identity.")]
        actor: String,
        #[arg(long, default_value = "Explicit CLI approval", help = "Approval rationale.")]
        rationale: String,
    },
    #[command(about = "List approval records.")]
    List,
    #[command(about = "List append-only audit events.")]
    Audit {
        #[arg(long, default_value_t = 50, help = "Maximum audit events to display.")]
        limit: usize,
    },
}

#[derive(Debug, Args)]
pub struct WorkArgs {
    #[command(subcommand)]
    pub command: WorkCommand,
}

#[derive(Debug, Subcommand)]
pub enum WorkCommand {
    #[command(about = "List unblocked work items in dependency order.")]
    Queue,
    #[command(about = "Mark a work item as in progress.")]
    Start {
        #[arg(help = "Work item identifier or key.")]
        id_or_key: String,
    },
    #[command(about = "Mark a work item as done.")]
    Done {
        #[arg(help = "Work item identifier or key.")]
        id_or_key: String,
    },
}

#[derive(Debug, Args)]
pub struct RunArgs {
    #[command(subcommand)]
    pub command: RunCommand,
}

#[derive(Debug, Subcommand)]
pub enum RunCommand {
    #[command(about = "Run a toolchain action via the safe Process Runner.")]
    Exec {
        #[arg(help = "Toolchain action such as check, build, test, lint, or format.")]
        action: String,
        #[arg(long, help = "Override detected language toolchain.")]
        toolchain: Option<String>,
        #[arg(long, help = "Specific package or target name.")]
        target: Option<String>,
        #[arg(long, help = "Dry-run command without executing a subprocess.")]
        dry_run: bool,
        #[arg(last = true, help = "Extra arguments passed after double hyphen.")]
        extra_args: Vec<String>,
    },
    #[command(about = "List recorded workflow executions.")]
    History,
}

#[derive(Debug, Args)]
pub struct WorkspaceArgs {
    #[command(subcommand)]
    pub command: WorkspaceCommand,
}

#[derive(Debug, Subcommand)]
pub enum WorkspaceCommand {
    #[command(about = "Resolve a root and ensure one Tmux workspace session.")]
    Open {
        #[arg(value_name = "PATH", help = "Target workspace directory.")]
        path: Option<PathBuf>,
        #[arg(long, help = "Dry-run target resolution without creating a session.")]
        dry_run: bool,
    },
    #[command(about = "List active Tmux sessions.")]
    List,
    #[command(about = "Detect workspace layout from project markers.")]
    Detect {
        #[arg(value_name = "PATH", help = "Directory to inspect.")]
        path: Option<PathBuf>,
    },
    #[command(about = "Close an existing managed Tmux session.")]
    Close {
        #[arg(help = "Tmux session name to close.")]
        session: String,
    },
}

#[derive(Debug, Args)]
pub struct EditorArgs {
    #[command(subcommand)]
    pub command: EditorCommand,
}

#[derive(Debug, Subcommand)]
pub enum EditorCommand {
    #[command(about = "Route files to a verified Managed Editor or local Neovim.")]
    Open {
        #[arg(long, help = "Explicit Origin Pane identifier.")]
        pane: Option<String>,
        #[arg(long, help = "Target line number for a single file.")]
        line: Option<u32>,
        #[arg(long, help = "Target column number for a single file.")]
        column: Option<u32>,
        #[arg(long, help = "Permit creating a Managed Editor window when missing.")]
        create: bool,
        #[arg(long, help = "Print route plan without spawning Neovim.")]
        dry_run: bool,
        #[arg(required = true, help = "Files to open.")]
        files: Vec<PathBuf>,
    },
    #[command(about = "Inspect Runtime Root and socket path constraints.")]
    Status,
}

#[derive(Debug, Clone, Copy, ValueEnum)]
pub enum ExportFormatArg {
    Jsonl,
    Markdown,
}

#[derive(Debug, Args)]
pub struct ExportArgs {
    #[arg(long, value_enum, default_value_t = ExportFormatArg::Jsonl, help = "Select export artifact format.")]
    pub format: ExportFormatArg,

    #[arg(long, value_name = "PATH", help = "Write export output to a file path.")]
    pub output: Option<PathBuf>,
}

#[derive(Debug, Args)]
pub struct ImportArgs {
    #[arg(long, value_name = "PATH", help = "Path to a JSONL export file.")]
    pub input: PathBuf,
}

#[derive(Debug, Args)]
pub struct BackupArgs {
    #[command(subcommand)]
    pub command: BackupCommand,
}

#[derive(Debug, Subcommand)]
pub enum BackupCommand {
    #[command(about = "Create and verify an online SQLite database backup.")]
    Create {
        #[arg(long, value_name = "PATH", help = "Destination path for the backup file.")]
        output: PathBuf,
    },
    #[command(about = "Verify SQLite integrity and foreign keys on the project database.")]
    Verify,
}

#[derive(Debug, Args)]
pub struct DocArgs {
    #[command(subcommand)]
    pub command: DocCommand,
}

#[derive(Debug, Subcommand)]
pub enum DocCommand {
    #[command(about = "Render Markdown summary artifacts into the configured directory.")]
    Render {
        #[arg(long, value_name = "PATH", help = "Override output directory path.")]
        output_dir: Option<PathBuf>,
    },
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

#[derive(Debug, Clone, Copy, ValueEnum)]
pub enum CompletionShell {
    Fish,
    Bash,
}

#[derive(Debug, Args)]
pub struct CompletionArgs {
    #[arg(value_enum, help = "Target shell for completion generation.")]
    pub shell: CompletionShell,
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
