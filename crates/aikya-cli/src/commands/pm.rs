use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use aikya_adapters::discover_all_tasks;
use aikya_domain::{
    builtin_template, Approval, ApprovalDecision, ApprovalTargetType, Deliverable,
    DeliverableStatus, DependencyKind, Milestone, MilestoneStatus, Priority, WorkItem,
    WorkItemDependency, WorkItemKind, WorkItemStatus,
};
use aikya_store::{format_rfc3339_utc, unix_now, ProjectStore};
use clap::{Args, Subcommand};
use serde::Serialize;

use crate::commands::{open_project_store, resolve_project_root};
use crate::error::CliError;
use crate::output::{print_json, OutputMode};

static UNIQUE_SEQ: AtomicU64 = AtomicU64::new(0);

#[derive(Debug, Args)]
pub struct WorkItemSubArgs {
    #[command(subcommand)]
    pub command: SimpleWorkItemCommand,
}

#[derive(Debug, Subcommand)]
pub enum SimpleWorkItemCommand {
    #[command(visible_alias = "add", about = "Create a work item in the project database.")]
    Create {
        #[arg(long, help = "Specify a unique short key for the work item.")]
        key: String,
        #[arg(long, help = "Specify a short title for the work item.")]
        title: String,
        #[arg(long, default_value = "", help = "Provide a detailed description for the work item.")]
        description: String,
        #[arg(long, default_value = "p2", help = "Specify priority from p0 to p3.")]
        priority: String,
        #[arg(long, help = "Associate a lifecycle phase identifier.")]
        phase: Option<String>,
        #[arg(long, help = "Associate a milestone identifier or key.")]
        milestone: Option<String>,
        #[arg(long, help = "Associate a parent work item identifier or key.")]
        parent: Option<String>,
        #[arg(long, help = "Assign an owner for the work item.")]
        assignee: Option<String>,
        #[arg(long = "label", help = "Attach a label tag to the work item.")]
        labels: Vec<String>,
    },
    #[command(about = "List work items in this category.")]
    List {
        #[arg(long, help = "Filter work items by status.")]
        status: Option<String>,
        #[arg(long, help = "Filter work items by lifecycle phase.")]
        phase: Option<String>,
        #[arg(long, help = "Filter work items by milestone identifier or key.")]
        milestone: Option<String>,
    },
    #[command(about = "Show details for one work item.")]
    Show {
        #[arg(help = "Specify the work item identifier or key.")]
        id_or_key: String,
    },
    #[command(about = "Update mutable fields on a work item.")]
    Update {
        #[arg(help = "Specify the work item identifier or key.")]
        id_or_key: String,
        #[arg(long, help = "Update the work item title.")]
        title: Option<String>,
        #[arg(long, help = "Update the work item description.")]
        description: Option<String>,
        #[arg(long, help = "Update the work item priority.")]
        priority: Option<String>,
        #[arg(long, help = "Update the associated lifecycle phase.")]
        phase: Option<String>,
        #[arg(long, help = "Update the associated milestone identifier or key.")]
        milestone: Option<String>,
        #[arg(long, help = "Update the parent work item identifier or key.")]
        parent: Option<String>,
        #[arg(long, help = "Update the assignee field.")]
        assignee: Option<String>,
        #[arg(long = "label", help = "Replace labels on the work item.")]
        labels: Option<Vec<String>>,
    },
    #[command(visible_alias = "transition", about = "Transition work item status.")]
    Status {
        #[arg(help = "Specify the work item identifier or key.")]
        id_or_key: String,
        #[arg(help = "Specify the target status value.")]
        status: String,
        #[arg(long, help = "Provide a rationale when reopening a closed work item.")]
        rationale: Option<String>,
        #[arg(long, default_value = "cli", help = "Specify the actor for the audit record.")]
        actor: String,
    },
}

#[derive(Debug, Args)]
pub struct IssueArgs {
    #[command(subcommand)]
    pub command: IssueCommand,
}

#[derive(Debug, Subcommand)]
pub enum IssueCommand {
    #[command(visible_alias = "add", about = "Create an issue, epic, or defect.")]
    Create {
        #[arg(long, help = "Specify a unique short key for the issue.")]
        key: String,
        #[arg(long, help = "Specify a short title for the issue.")]
        title: String,
        #[arg(long, default_value = "issue", help = "Specify kind such as issue, epic, or defect.")]
        kind: String,
        #[arg(long, default_value = "", help = "Provide a detailed description for the issue.")]
        description: String,
        #[arg(long, default_value = "p2", help = "Specify priority from p0 to p3.")]
        priority: String,
        #[arg(long, help = "Associate a lifecycle phase identifier.")]
        phase: Option<String>,
        #[arg(long, help = "Associate a milestone identifier or key.")]
        milestone: Option<String>,
        #[arg(long, help = "Associate a parent work item identifier or key.")]
        parent: Option<String>,
        #[arg(long, help = "Assign an owner for the issue.")]
        assignee: Option<String>,
        #[arg(long = "label", help = "Attach a label tag to the issue.")]
        labels: Vec<String>,
    },
    #[command(about = "List issues and work items in the project database.")]
    List {
        #[arg(long, help = "Filter work items by kind.")]
        kind: Option<String>,
        #[arg(long, help = "Filter work items by status.")]
        status: Option<String>,
        #[arg(long, help = "Filter work items by lifecycle phase.")]
        phase: Option<String>,
        #[arg(long, help = "Filter work items by milestone identifier or key.")]
        milestone: Option<String>,
    },
    #[command(about = "Show details for one issue.")]
    Show {
        #[arg(help = "Specify the issue identifier or key.")]
        id_or_key: String,
    },
    #[command(about = "Update mutable fields on an issue.")]
    Update {
        #[arg(help = "Specify the issue identifier or key.")]
        id_or_key: String,
        #[arg(long, help = "Update the issue title.")]
        title: Option<String>,
        #[arg(long, help = "Update the issue description.")]
        description: Option<String>,
        #[arg(long, help = "Update the issue priority.")]
        priority: Option<String>,
        #[arg(long, help = "Update the associated lifecycle phase.")]
        phase: Option<String>,
        #[arg(long, help = "Update the associated milestone identifier or key.")]
        milestone: Option<String>,
        #[arg(long, help = "Update the parent work item identifier or key.")]
        parent: Option<String>,
        #[arg(long, help = "Update the assignee field.")]
        assignee: Option<String>,
        #[arg(long = "label", help = "Replace labels on the issue.")]
        labels: Option<Vec<String>>,
    },
    #[command(visible_alias = "transition", about = "Transition issue status.")]
    Status {
        #[arg(help = "Specify the issue identifier or key.")]
        id_or_key: String,
        #[arg(help = "Specify the target status value.")]
        status: String,
        #[arg(long, help = "Provide a rationale when reopening a closed issue.")]
        rationale: Option<String>,
        #[arg(long, default_value = "cli", help = "Specify the actor for the audit record.")]
        actor: String,
    },
    #[command(about = "Search work items using SQLite full-text search.")]
    Search {
        #[arg(help = "Specify the search query string.")]
        query: String,
    },
    #[command(visible_alias = "link", about = "Add an edge in the work-item dependency graph.")]
    Depend {
        #[arg(help = "Specify the blocker work item identifier or key.")]
        blocker: String,
        #[arg(help = "Specify the blocked work item identifier or key.")]
        blocked: String,
        #[arg(long, default_value = "blocks", help = "Specify dependency kind such as blocks or relates.")]
        kind: String,
    },
    #[command(about = "Remove an edge from the work-item dependency graph.")]
    Unlink {
        #[arg(help = "Specify the blocker work item identifier or key.")]
        blocker: String,
        #[arg(help = "Specify the blocked work item identifier or key.")]
        blocked: String,
        #[arg(long, default_value = "blocks", help = "Specify dependency kind such as blocks or relates.")]
        kind: String,
    },
}

#[derive(Debug, Args)]
pub struct TaskArgs {
    #[command(subcommand)]
    pub command: TaskCommand,
}

#[derive(Debug, Subcommand)]
pub enum TaskCommand {
    #[command(visible_alias = "add", about = "Create a task in the project database.")]
    Create {
        #[arg(long, help = "Specify a unique short key for the task.")]
        key: String,
        #[arg(long, help = "Specify a short title for the task.")]
        title: String,
        #[arg(long, default_value = "", help = "Provide a detailed description for the task.")]
        description: String,
        #[arg(long, default_value = "p2", help = "Specify priority from p0 to p3.")]
        priority: String,
        #[arg(long, help = "Associate a lifecycle phase identifier.")]
        phase: Option<String>,
        #[arg(long, help = "Associate a milestone identifier or key.")]
        milestone: Option<String>,
        #[arg(long, help = "Associate a parent work item identifier or key.")]
        parent: Option<String>,
        #[arg(long, help = "Assign an owner for the task.")]
        assignee: Option<String>,
        #[arg(long = "label", help = "Attach a label tag to the task.")]
        labels: Vec<String>,
    },
    #[command(about = "List tasks stored in the project database.")]
    List {
        #[arg(long, help = "Filter tasks by status.")]
        status: Option<String>,
        #[arg(long, help = "Filter tasks by lifecycle phase.")]
        phase: Option<String>,
        #[arg(long, help = "Filter tasks by milestone identifier or key.")]
        milestone: Option<String>,
    },
    #[command(about = "Show details for one task.")]
    Show {
        #[arg(help = "Specify the task identifier or key.")]
        id_or_key: String,
    },
    #[command(about = "Update mutable fields on a task.")]
    Update {
        #[arg(help = "Specify the task identifier or key.")]
        id_or_key: String,
        #[arg(long, help = "Update the task title.")]
        title: Option<String>,
        #[arg(long, help = "Update the task description.")]
        description: Option<String>,
        #[arg(long, help = "Update the task priority.")]
        priority: Option<String>,
        #[arg(long, help = "Update the associated lifecycle phase.")]
        phase: Option<String>,
        #[arg(long, help = "Update the associated milestone identifier or key.")]
        milestone: Option<String>,
        #[arg(long, help = "Update the parent work item identifier or key.")]
        parent: Option<String>,
        #[arg(long, help = "Update the assignee field.")]
        assignee: Option<String>,
        #[arg(long = "label", help = "Replace labels on the task.")]
        labels: Option<Vec<String>>,
    },
    #[command(visible_alias = "discover", about = "Discover passive toolchain tasks without executing scripts.")]
    Detect {
        #[arg(value_name = "PATH", help = "Specify the directory to inspect for toolchain markers.")]
        path: Option<PathBuf>,
    },
    #[command(visible_alias = "transition", about = "Transition task status.")]
    Status {
        #[arg(help = "Specify the task identifier or key.")]
        id_or_key: String,
        #[arg(help = "Specify the target status value.")]
        status: String,
        #[arg(long, help = "Provide a rationale when reopening a closed task.")]
        rationale: Option<String>,
        #[arg(long, default_value = "cli", help = "Specify the actor for the audit record.")]
        actor: String,
    },
}

#[derive(Debug, Args)]
pub struct MilestoneArgs {
    #[command(subcommand)]
    pub command: MilestoneCommand,
}

#[derive(Debug, Subcommand)]
pub enum MilestoneCommand {
    #[command(visible_alias = "add", about = "Create a milestone in the project database.")]
    Create {
        #[arg(long, help = "Specify a unique short key for the milestone.")]
        key: String,
        #[arg(long, help = "Specify a display title for the milestone.")]
        title: String,
        #[arg(long, default_value = "", help = "Provide a milestone description.")]
        description: String,
        #[arg(long, help = "Associate a lifecycle phase identifier.")]
        phase: Option<String>,
    },
    #[command(about = "List milestones in the project database.")]
    List {
        #[arg(long, help = "Filter milestones by status.")]
        status: Option<String>,
    },
    #[command(about = "Show milestone details and computed progress.")]
    Show {
        #[arg(help = "Specify the milestone identifier or key.")]
        id_or_key: String,
    },
    #[command(visible_alias = "status", about = "Compute milestone completion from linked items and deliverables.")]
    Progress {
        #[arg(help = "Specify the milestone identifier or key.")]
        id_or_key: String,
    },
    #[command(about = "Transition milestone status with completion verification.")]
    Transition {
        #[arg(help = "Specify the milestone identifier or key.")]
        id_or_key: String,
        #[arg(help = "Specify the target milestone status.")]
        status: String,
        #[arg(long, help = "Provide a rationale for the transition.")]
        rationale: Option<String>,
        #[arg(long, default_value = "cli", help = "Specify the actor for the audit record.")]
        actor: String,
    },
}

#[derive(Debug, Args)]
pub struct DeliverableArgs {
    #[command(subcommand)]
    pub command: DeliverableCommand,
}

#[derive(Debug, Subcommand)]
pub enum DeliverableCommand {
    #[command(visible_alias = "add", about = "Create a deliverable tracked against a lifecycle phase.")]
    Create {
        #[arg(long, help = "Specify a unique key matching template requirements.")]
        key: String,
        #[arg(long, help = "Specify a display title for the deliverable.")]
        title: String,
        #[arg(long, help = "Specify the target lifecycle phase identifier.")]
        phase: String,
        #[arg(long, default_value = "", help = "Provide a deliverable description.")]
        description: String,
        #[arg(long, help = "Associate a milestone identifier or key.")]
        milestone: Option<String>,
    },
    #[command(about = "List deliverables in the project database.")]
    List {
        #[arg(long, help = "Filter deliverables by lifecycle phase identifier.")]
        phase: Option<String>,
        #[arg(long, help = "Filter deliverables by milestone identifier or key.")]
        milestone: Option<String>,
        #[arg(long, help = "Filter deliverables by status.")]
        status: Option<String>,
    },
    #[command(about = "Show details for one deliverable.")]
    Show {
        #[arg(help = "Specify the deliverable identifier or key.")]
        id_or_key: String,
    },
    #[command(about = "Submit deliverable evidence for review.")]
    Submit {
        #[arg(help = "Specify the deliverable identifier or key.")]
        id_or_key: String,
        #[arg(long, help = "Provide an evidence path or URI.")]
        evidence: Option<String>,
        #[arg(long, help = "Provide a SHA-256 hex digest for the evidence.")]
        sha256: Option<String>,
        #[arg(long, default_value = "cli", help = "Specify the actor for the audit record.")]
        actor: String,
    },
    #[command(about = "Accept a submitted deliverable.")]
    Accept {
        #[arg(help = "Specify the deliverable identifier or key.")]
        id_or_key: String,
        #[arg(long, help = "Provide an evidence path or URI.")]
        evidence: Option<String>,
        #[arg(long, help = "Provide a SHA-256 hex digest for the evidence.")]
        sha256: Option<String>,
        #[arg(long, default_value = "cli", help = "Specify the actor for the audit record.")]
        actor: String,
    },
    #[command(about = "Reject a deliverable with a rationale.")]
    Reject {
        #[arg(help = "Specify the deliverable identifier or key.")]
        id_or_key: String,
        #[arg(long, default_value = "", help = "Provide a required rejection rationale.")]
        rationale: String,
        #[arg(long, default_value = "cli", help = "Specify the actor for the audit record.")]
        actor: String,
    },
}

#[derive(Debug, Args)]
pub struct ApprovalArgs {
    #[command(subcommand)]
    pub command: ApprovalCommand,
}

#[derive(Debug, Subcommand)]
pub enum ApprovalCommand {
    #[command(about = "Create a pending approval request for a gate.")]
    Request {
        #[arg(long, default_value = "lifecycle_transition", help = "Specify the approval target category.")]
        target_type: String,
        #[arg(long, help = "Specify the target transition or entity identifier.")]
        target_id: String,
        #[arg(long, default_value = "cli", help = "Specify the requester identity.")]
        actor: String,
        #[arg(long, default_value = "Requested gate review", help = "Provide context for the approval request.")]
        rationale: String,
    },
    #[command(about = "Record an explicit approval decision in the project database.")]
    Record {
        #[arg(long, default_value = "lifecycle_transition", help = "Specify the approval target category.")]
        target_type: String,
        #[arg(long, help = "Specify the target transition or entity identifier.")]
        target_id: String,
        #[arg(long, default_value = "approved", help = "Specify decision such as approved or rejected.")]
        decision: String,
        #[arg(long, default_value = "cli", help = "Specify the approver identity.")]
        actor: String,
        #[arg(long, default_value = "Explicit CLI approval", help = "Provide a rationale for the decision.")]
        rationale: String,
    },
    #[command(about = "Approve a pending approval request.")]
    Approve {
        #[arg(help = "Specify the approval identifier.")]
        id: String,
        #[arg(long, default_value = "cli", help = "Specify the approver identity.")]
        actor: String,
        #[arg(long, default_value = "Approved gate", help = "Provide an approval rationale.")]
        rationale: String,
    },
    #[command(about = "Reject a pending approval request.")]
    Reject {
        #[arg(help = "Specify the approval identifier.")]
        id: String,
        #[arg(long, default_value = "cli", help = "Specify the reviewer identity.")]
        actor: String,
        #[arg(long, default_value = "", help = "Provide a required rejection rationale.")]
        rationale: String,
    },
    #[command(about = "Revoke an existing approved gate decision.")]
    Revoke {
        #[arg(help = "Specify the approval identifier.")]
        id: String,
        #[arg(long, default_value = "cli", help = "Specify the actor revoking the approval.")]
        actor: String,
        #[arg(long, default_value = "", help = "Provide a required revocation rationale.")]
        rationale: String,
    },
    #[command(about = "List approval records in the project database.")]
    List {
        #[arg(long, help = "Filter approvals by target category.")]
        target_type: Option<String>,
        #[arg(long, help = "Filter approvals by decision value.")]
        decision: Option<String>,
    },
    #[command(about = "List append-only audit log records.")]
    Audit {
        #[arg(long, default_value_t = 50, help = "Specify maximum audit events to display.")]
        limit: usize,
    },
}

pub fn handle_simple_work_item(
    args: WorkItemSubArgs,
    kind: WorkItemKind,
    project_opt: Option<&Path>,
    mode: OutputMode,
) -> Result<(), CliError> {
    let (_, mut store) = open_project_store(project_opt)?;
    match args.command {
        SimpleWorkItemCommand::Create {
            key,
            title,
            description,
            priority,
            phase,
            milestone,
            parent,
            assignee,
            labels,
        } => create_and_emit_work_item(
            &mut store,
            kind,
            key,
            title,
            description,
            priority,
            phase,
            milestone,
            parent,
            assignee,
            labels,
            mode,
        ),
        SimpleWorkItemCommand::List {
            status,
            phase,
            milestone,
        } => list_and_emit_work_items(
            &store,
            Some(kind),
            status.as_deref(),
            phase.as_deref(),
            milestone.as_deref(),
            mode,
        ),
        SimpleWorkItemCommand::Show { id_or_key } => {
            let item = store.get_work_item(&id_or_key)?;
            emit_work_item(&item, mode)
        }
        SimpleWorkItemCommand::Update {
            id_or_key,
            title,
            description,
            priority,
            phase,
            milestone,
            parent,
            assignee,
            labels,
        } => update_and_emit_work_item(
            &mut store,
            &id_or_key,
            title,
            description,
            priority,
            phase,
            milestone,
            parent,
            assignee,
            labels,
            mode,
        ),
        SimpleWorkItemCommand::Status {
            id_or_key,
            status,
            rationale,
            actor,
        } => {
            let next = WorkItemStatus::parse(&status)?;
            let updated = store.update_work_item_status(
                &id_or_key,
                next,
                &actor,
                rationale.as_deref(),
                unix_now(),
            )?;
            emit_mode(
                &updated,
                mode,
                |i| println!("Updated {} -> {}", i.key, i.status),
                print_work_item_tsv,
            )
        }
    }
}

pub fn handle_issue(
    args: IssueArgs,
    project_opt: Option<&Path>,
    mode: OutputMode,
) -> Result<(), CliError> {
    let (_, mut store) = open_project_store(project_opt)?;
    match args.command {
        IssueCommand::Create {
            key,
            title,
            kind,
            description,
            priority,
            phase,
            milestone,
            parent,
            assignee,
            labels,
        } => create_and_emit_work_item(
            &mut store,
            WorkItemKind::parse(&kind)?,
            key,
            title,
            description,
            priority,
            phase,
            milestone,
            parent,
            assignee,
            labels,
            mode,
        ),
        IssueCommand::List {
            kind,
            status,
            phase,
            milestone,
        } => {
            let kind_filter = kind.as_deref().map(WorkItemKind::parse).transpose()?;
            list_and_emit_work_items(
                &store,
                kind_filter,
                status.as_deref(),
                phase.as_deref(),
                milestone.as_deref(),
                mode,
            )
        }
        IssueCommand::Show { id_or_key } => {
            let item = store.get_work_item(&id_or_key)?;
            emit_work_item(&item, mode)
        }
        IssueCommand::Update {
            id_or_key,
            title,
            description,
            priority,
            phase,
            milestone,
            parent,
            assignee,
            labels,
        } => update_and_emit_work_item(
            &mut store,
            &id_or_key,
            title,
            description,
            priority,
            phase,
            milestone,
            parent,
            assignee,
            labels,
            mode,
        ),
        IssueCommand::Status {
            id_or_key,
            status,
            rationale,
            actor,
        } => {
            let next = WorkItemStatus::parse(&status)?;
            let updated = store.update_work_item_status(
                &id_or_key,
                next,
                &actor,
                rationale.as_deref(),
                unix_now(),
            )?;
            emit_mode(
                &updated,
                mode,
                |i| println!("Updated {} -> {}", i.key, i.status),
                print_work_item_tsv,
            )
        }
        IssueCommand::Search { query } => {
            let hits = store.search_work_items(&query)?;
            emit_mode(
                &hits,
                mode,
                |list| {
                    for i in list {
                        println!("{}\t{}\t{}\t{}", i.key, i.kind, i.status, i.title);
                    }
                },
                |list| {
                    for i in list {
                        print_work_item_tsv(i);
                    }
                },
            )
        }
        IssueCommand::Depend {
            blocker,
            blocked,
            kind,
        } => {
            let b1 = store.get_work_item(&blocker)?;
            let b2 = store.get_work_item(&blocked)?;
            let dep_kind = DependencyKind::parse(&kind)?;
            let dep = WorkItemDependency {
                blocker_id: b1.id,
                blocked_id: b2.id,
                kind: dep_kind,
                created_at: unix_now(),
            };
            store.add_dependency(&dep, "cli")?;
            emit_mode(
                &dep,
                mode,
                |_| println!("Added dependency {blocker} -> {blocked} ({dep_kind})"),
                |d| println!("{}\t{}\t{}", d.blocker_id, d.blocked_id, d.kind),
            )
        }
        IssueCommand::Unlink {
            blocker,
            blocked,
            kind,
        } => {
            let b1 = store.get_work_item(&blocker)?;
            let b2 = store.get_work_item(&blocked)?;
            let dep_kind = DependencyKind::parse(&kind)?;
            store.remove_dependency(&b1.id, &b2.id, dep_kind, "cli", unix_now())?;
            #[derive(Serialize)]
            struct UnlinkOut {
                blocker_id: String,
                blocked_id: String,
                kind: DependencyKind,
                removed: bool,
            }
            let out = UnlinkOut {
                blocker_id: b1.id,
                blocked_id: b2.id,
                kind: dep_kind,
                removed: true,
            };
            emit_mode(
                &out,
                mode,
                |_| println!("Removed dependency {blocker} -> {blocked} ({dep_kind})"),
                |o| println!("{}\t{}\t{}\t{}", o.blocker_id, o.blocked_id, o.kind, o.removed),
            )
        }
    }
}

pub fn handle_task(
    args: TaskArgs,
    project_opt: Option<&Path>,
    mode: OutputMode,
) -> Result<(), CliError> {
    match args.command {
        TaskCommand::Detect { path } => {
            let root = resolve_project_root(path.as_deref().or(project_opt))?;
            let tasks = discover_all_tasks(&root)?;
            emit_mode(
                &tasks,
                mode,
                |list| {
                    for t in list {
                        println!("{}\t{}\t{}", t.id, t.toolchain, t.argv.join(" "));
                    }
                },
                |list| {
                    for t in list {
                        println!(
                            "{}\t{}\t{}\t{}",
                            t.id,
                            t.toolchain,
                            t.workflow_kind,
                            sanitize_tsv(&t.argv.join(" "))
                        );
                    }
                },
            )
        }
        TaskCommand::Create {
            key,
            title,
            description,
            priority,
            phase,
            milestone,
            parent,
            assignee,
            labels,
        } => {
            let (_, mut store) = open_project_store(project_opt)?;
            create_and_emit_work_item(
                &mut store,
                WorkItemKind::Task,
                key,
                title,
                description,
                priority,
                phase,
                milestone,
                parent,
                assignee,
                labels,
                mode,
            )
        }
        TaskCommand::List {
            status,
            phase,
            milestone,
        } => {
            let (_, store) = open_project_store(project_opt)?;
            list_and_emit_work_items(
                &store,
                Some(WorkItemKind::Task),
                status.as_deref(),
                phase.as_deref(),
                milestone.as_deref(),
                mode,
            )
        }
        TaskCommand::Show { id_or_key } => {
            let (_, store) = open_project_store(project_opt)?;
            let item = store.get_work_item(&id_or_key)?;
            emit_work_item(&item, mode)
        }
        TaskCommand::Update {
            id_or_key,
            title,
            description,
            priority,
            phase,
            milestone,
            parent,
            assignee,
            labels,
        } => {
            let (_, mut store) = open_project_store(project_opt)?;
            update_and_emit_work_item(
                &mut store,
                &id_or_key,
                title,
                description,
                priority,
                phase,
                milestone,
                parent,
                assignee,
                labels,
                mode,
            )
        }
        TaskCommand::Status {
            id_or_key,
            status,
            rationale,
            actor,
        } => {
            let (_, mut store) = open_project_store(project_opt)?;
            let next = WorkItemStatus::parse(&status)?;
            let updated = store.update_work_item_status(
                &id_or_key,
                next,
                &actor,
                rationale.as_deref(),
                unix_now(),
            )?;
            emit_mode(
                &updated,
                mode,
                |i| println!("Updated {} -> {}", i.key, i.status),
                print_work_item_tsv,
            )
        }
    }
}

pub fn handle_milestone(
    args: MilestoneArgs,
    project_opt: Option<&Path>,
    mode: OutputMode,
) -> Result<(), CliError> {
    let (_, mut store) = open_project_store(project_opt)?;
    match args.command {
        MilestoneCommand::Create {
            key,
            title,
            description,
            phase,
        } => {
            let now = unix_now();
            let ms = Milestone {
                id: next_unique_id("ms"),
                key,
                title,
                description,
                phase_id: phase,
                status: MilestoneStatus::Active,
                due_at: None,
                created_at: now,
                updated_at: now,
            };
            store.create_milestone(&ms, "cli")?;
            emit_mode(
                &ms,
                mode,
                |m| println!("Created milestone {}", m.key),
                |m| {
                    println!(
                        "{}\t{}\t{}\t{}",
                        m.id,
                        m.key,
                        m.status,
                        sanitize_tsv(&m.title)
                    )
                },
            )
        }
        MilestoneCommand::List { status } => {
            let status_filter = status.as_deref().map(MilestoneStatus::parse).transpose()?;
            let list: Vec<Milestone> = store
                .list_milestones()?
                .into_iter()
                .filter(|m| status_filter.is_none_or(|s| m.status == s))
                .collect();
            emit_mode(
                &list,
                mode,
                |rows| {
                    for m in rows {
                        println!("{}\t{}\t{}", m.key, m.status, m.title);
                    }
                },
                |rows| {
                    for m in rows {
                        println!(
                            "{}\t{}\t{}\t{}",
                            m.id,
                            m.key,
                            m.status,
                            sanitize_tsv(&m.title)
                        );
                    }
                },
            )
        }
        MilestoneCommand::Show { id_or_key } => {
            let ms = store.get_milestone(&id_or_key)?;
            let progress = store.milestone_progress(&ms.id)?;
            #[derive(Serialize)]
            struct MilestoneShow {
                milestone: Milestone,
                progress: aikya_domain::MilestoneProgress,
            }
            let out = MilestoneShow {
                milestone: ms,
                progress,
            };
            emit_mode(
                &out,
                mode,
                |o| {
                    println!(
                        "{} ({}) status={} phase={} progress={}%",
                        o.milestone.key,
                        o.milestone.title,
                        o.milestone.status,
                        o.milestone.phase_id.as_deref().unwrap_or("-"),
                        o.progress.percent_complete
                    );
                },
                |o| {
                    println!(
                        "{}\t{}\t{}\t{}\t{}",
                        o.milestone.id,
                        o.milestone.key,
                        o.milestone.status,
                        o.progress.percent_complete,
                        o.progress.ready_to_complete
                    );
                },
            )
        }
        MilestoneCommand::Progress { id_or_key } => {
            let prog = store.milestone_progress(&id_or_key)?;
            emit_mode(
                &prog,
                mode,
                |p| {
                    println!(
                        "milestone={} {}% ({}/{} items, {}/{} deliverables, ready={})",
                        p.milestone_id,
                        p.percent_complete,
                        p.closed_items,
                        p.total_items,
                        p.accepted_deliverables,
                        p.total_deliverables,
                        p.ready_to_complete
                    );
                },
                |p| {
                    println!(
                        "{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}",
                        p.milestone_id,
                        p.percent_complete,
                        p.closed_items,
                        p.total_items,
                        p.accepted_deliverables,
                        p.total_deliverables,
                        p.open_defects,
                        p.ready_to_complete
                    );
                },
            )
        }
        MilestoneCommand::Transition {
            id_or_key,
            status,
            rationale,
            actor,
        } => {
            let next = MilestoneStatus::parse(&status)?;
            let updated = store.update_milestone_status(
                &id_or_key,
                next,
                &actor,
                rationale.as_deref(),
                unix_now(),
            )?;
            emit_mode(
                &updated,
                mode,
                |m| println!("Updated milestone {} -> {}", m.key, m.status),
                |m| {
                    println!(
                        "{}\t{}\t{}\t{}",
                        m.id,
                        m.key,
                        m.status,
                        sanitize_tsv(&m.title)
                    )
                },
            )
        }
    }
}

pub fn handle_deliverable(
    args: DeliverableArgs,
    project_opt: Option<&Path>,
    mode: OutputMode,
) -> Result<(), CliError> {
    let (_, mut store) = open_project_store(project_opt)?;
    match args.command {
        DeliverableCommand::Create {
            key,
            title,
            phase,
            description,
            milestone,
        } => {
            let resolved_ms = milestone
                .as_deref()
                .map(|m| store.get_milestone(m).map(|ms| ms.id))
                .transpose()?;
            let now = unix_now();
            let d = Deliverable {
                id: next_unique_id("del"),
                key,
                title,
                description,
                milestone_id: resolved_ms,
                phase_id: phase,
                status: DeliverableStatus::Pending,
                evidence_uri: None,
                evidence_sha256: None,
                created_at: now,
                updated_at: now,
            };
            store.create_deliverable(&d, "cli")?;
            emit_mode(
                &d,
                mode,
                |x| println!("Created deliverable {}", x.key),
                print_deliverable_tsv,
            )
        }
        DeliverableCommand::List {
            phase,
            milestone,
            status,
        } => {
            let status_filter = status.as_deref().map(DeliverableStatus::parse).transpose()?;
            let ms_id = milestone
                .as_deref()
                .map(|m| store.get_milestone(m).map(|ms| ms.id))
                .transpose()?;
            let rows: Vec<Deliverable> = store
                .list_deliverables(phase.as_deref())?
                .into_iter()
                .filter(|d| status_filter.is_none_or(|s| d.status == s))
                .filter(|d| ms_id.as_ref().is_none_or(|id| d.milestone_id.as_ref() == Some(id)))
                .collect();
            emit_mode(
                &rows,
                mode,
                |list| {
                    for d in list {
                        println!("{}\t{}\t{}\t{}", d.key, d.phase_id, d.status, d.title);
                    }
                },
                |list| {
                    for d in list {
                        print_deliverable_tsv(d);
                    }
                },
            )
        }
        DeliverableCommand::Show { id_or_key } => {
            let d = store.get_deliverable(&id_or_key)?;
            emit_mode(
                &d,
                mode,
                |x| {
                    println!(
                        "{} ({}) phase={} status={} evidence={}",
                        x.key,
                        x.title,
                        x.phase_id,
                        x.status,
                        x.evidence_uri.as_deref().unwrap_or("-")
                    );
                },
                print_deliverable_tsv,
            )
        }
        DeliverableCommand::Submit {
            id_or_key,
            evidence,
            sha256,
            actor,
        } => {
            let d = store.update_deliverable_status(
                &id_or_key,
                DeliverableStatus::Submitted,
                evidence,
                sha256,
                &actor,
                None,
                unix_now(),
            )?;
            emit_mode(
                &d,
                mode,
                |x| println!("Submitted {}", x.key),
                print_deliverable_tsv,
            )
        }
        DeliverableCommand::Accept {
            id_or_key,
            evidence,
            sha256,
            actor,
        } => {
            let existing = store.get_deliverable(&id_or_key)?;
            let require_evidence = is_gated_deliverable(&store, &existing.key);
            let d = store.update_deliverable_status_checked(
                &id_or_key,
                DeliverableStatus::Accepted,
                evidence,
                sha256,
                &actor,
                None,
                require_evidence,
                unix_now(),
            )?;
            emit_mode(
                &d,
                mode,
                |x| println!("Accepted {}", x.key),
                print_deliverable_tsv,
            )
        }
        DeliverableCommand::Reject {
            id_or_key,
            rationale,
            actor,
        } => {
            let d = store.update_deliverable_status_checked(
                &id_or_key,
                DeliverableStatus::Rejected,
                None,
                None,
                &actor,
                Some(&rationale),
                false,
                unix_now(),
            )?;
            emit_mode(
                &d,
                mode,
                |x| println!("Rejected {}", x.key),
                print_deliverable_tsv,
            )
        }
    }
}

pub fn handle_approval(
    args: ApprovalArgs,
    project_opt: Option<&Path>,
    mode: OutputMode,
) -> Result<(), CliError> {
    let (_, mut store) = open_project_store(project_opt)?;
    match args.command {
        ApprovalCommand::Request {
            target_type,
            target_id,
            actor,
            rationale,
        } => {
            let now = unix_now();
            let app = Approval {
                id: next_unique_id("app"),
                target_type: ApprovalTargetType::parse(&target_type)?,
                target_id,
                decision: ApprovalDecision::Pending,
                actor,
                rationale,
                created_at: now,
                decided_at: None,
            };
            store.record_approval(&app)?;
            emit_mode(
                &app,
                mode,
                |a| println!("Requested approval {} ({})", a.id, a.target_id),
                print_approval_tsv,
            )
        }
        ApprovalCommand::Record {
            target_type,
            target_id,
            decision,
            actor,
            rationale,
        } => {
            let now = unix_now();
            let parsed_decision = ApprovalDecision::parse(&decision)?;
            let app = Approval {
                id: next_unique_id("app"),
                target_type: ApprovalTargetType::parse(&target_type)?,
                target_id,
                decision: parsed_decision,
                actor,
                rationale,
                created_at: now,
                decided_at: if parsed_decision == ApprovalDecision::Pending {
                    None
                } else {
                    Some(now)
                },
            };
            store.record_approval(&app)?;
            emit_mode(
                &app,
                mode,
                |a| println!("Recorded approval {} ({})", a.id, a.decision),
                print_approval_tsv,
            )
        }
        ApprovalCommand::Approve {
            id,
            actor,
            rationale,
        } => {
            let app = store.decide_approval(
                &id,
                ApprovalDecision::Approved,
                &actor,
                &rationale,
                unix_now(),
            )?;
            emit_mode(
                &app,
                mode,
                |a| println!("Approved {}", a.id),
                print_approval_tsv,
            )
        }
        ApprovalCommand::Reject {
            id,
            actor,
            rationale,
        } => {
            let app = store.decide_approval(
                &id,
                ApprovalDecision::Rejected,
                &actor,
                &rationale,
                unix_now(),
            )?;
            emit_mode(
                &app,
                mode,
                |a| println!("Rejected {}", a.id),
                print_approval_tsv,
            )
        }
        ApprovalCommand::Revoke {
            id,
            actor,
            rationale,
        } => {
            let app = store.decide_approval(
                &id,
                ApprovalDecision::Revoked,
                &actor,
                &rationale,
                unix_now(),
            )?;
            emit_mode(
                &app,
                mode,
                |a| println!("Revoked {}", a.id),
                print_approval_tsv,
            )
        }
        ApprovalCommand::List {
            target_type,
            decision,
        } => {
            let tt_filter = target_type
                .as_deref()
                .map(ApprovalTargetType::parse)
                .transpose()?;
            let dec_filter = decision
                .as_deref()
                .map(ApprovalDecision::parse)
                .transpose()?;
            let list: Vec<Approval> = store
                .list_approvals()?
                .into_iter()
                .filter(|a| tt_filter.is_none_or(|t| a.target_type == t))
                .filter(|a| dec_filter.is_none_or(|d| a.decision == d))
                .collect();
            emit_mode(
                &list,
                mode,
                |rows| {
                    for a in rows {
                        println!("{}\t{}\t{}\t{}", a.id, a.target_id, a.decision, a.actor);
                    }
                },
                |rows| {
                    for a in rows {
                        print_approval_tsv(a);
                    }
                },
            )
        }
        ApprovalCommand::Audit { limit } => {
            let events = store.list_audit_events(Some(limit))?;
            emit_mode(
                &events,
                mode,
                |rows| {
                    for e in rows {
                        println!(
                            "{}\t{}\t{}\t{}",
                            format_rfc3339_utc(e.occurred_at),
                            e.action,
                            e.entity_type,
                            e.entity_id
                        );
                    }
                },
                |rows| {
                    for e in rows {
                        println!(
                            "{}\t{}\t{}\t{}\t{}\t{}\t{}",
                            e.seq.unwrap_or(0),
                            format_rfc3339_utc(e.occurred_at),
                            e.actor,
                            e.action,
                            e.entity_type,
                            e.entity_id,
                            sanitize_tsv(e.rationale.as_deref().unwrap_or(""))
                        );
                    }
                },
            )
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn create_and_emit_work_item(
    store: &mut ProjectStore,
    kind: WorkItemKind,
    key: String,
    title: String,
    description: String,
    priority: String,
    phase: Option<String>,
    milestone: Option<String>,
    parent: Option<String>,
    assignee: Option<String>,
    labels: Vec<String>,
    mode: OutputMode,
) -> Result<(), CliError> {
    let resolved_ms = milestone
        .as_deref()
        .map(|m| store.get_milestone(m).map(|ms| ms.id))
        .transpose()?;
    let resolved_parent = parent
        .as_deref()
        .map(|p| store.get_work_item(p).map(|w| w.id))
        .transpose()?;
    let now = unix_now();
    let item = WorkItem {
        id: next_unique_id(&format!("wi-{}", key.to_ascii_lowercase())),
        key,
        kind,
        title,
        description,
        status: WorkItemStatus::Open,
        priority: Priority::parse(&priority)?,
        parent_id: resolved_parent,
        milestone_id: resolved_ms,
        phase_id: phase,
        assignee,
        labels,
        created_at: now,
        updated_at: now,
        closed_at: None,
    };
    store.create_work_item(&item, "cli")?;
    emit_mode(
        &item,
        mode,
        |i| println!("Created {} {}", i.kind, i.key),
        print_work_item_tsv,
    )
}

#[allow(clippy::too_many_arguments)]
fn update_and_emit_work_item(
    store: &mut ProjectStore,
    id_or_key: &str,
    title: Option<String>,
    description: Option<String>,
    priority: Option<String>,
    phase: Option<String>,
    milestone: Option<String>,
    parent: Option<String>,
    assignee: Option<String>,
    labels: Option<Vec<String>>,
    mode: OutputMode,
) -> Result<(), CliError> {
    let mut item = store.get_work_item(id_or_key)?;
    if let Some(t) = title {
        item.title = t;
    }
    if let Some(d) = description {
        item.description = d;
    }
    if let Some(p) = priority {
        item.priority = Priority::parse(&p)?;
    }
    if let Some(ph) = phase {
        item.phase_id = if ph.is_empty() { None } else { Some(ph) };
    }
    if let Some(ms) = milestone {
        item.milestone_id = if ms.is_empty() {
            None
        } else {
            Some(store.get_milestone(&ms)?.id)
        };
    }
    if let Some(par) = parent {
        item.parent_id = if par.is_empty() {
            None
        } else {
            Some(store.get_work_item(&par)?.id)
        };
    }
    if let Some(a) = assignee {
        item.assignee = if a.is_empty() { None } else { Some(a) };
    }
    if let Some(l) = labels {
        item.labels = l;
    }
    item.updated_at = unix_now();
    let updated = store.update_work_item(&item, "cli")?;
    emit_mode(
        &updated,
        mode,
        |i| println!("Updated {} {}", i.kind, i.key),
        print_work_item_tsv,
    )
}

fn list_and_emit_work_items(
    store: &ProjectStore,
    kind_filter: Option<WorkItemKind>,
    status: Option<&str>,
    phase: Option<&str>,
    milestone: Option<&str>,
    mode: OutputMode,
) -> Result<(), CliError> {
    let status_filter = status.map(WorkItemStatus::parse).transpose()?;
    let ms_id = milestone
        .map(|m| store.get_milestone(m).map(|ms| ms.id))
        .transpose()?;
    let items: Vec<WorkItem> = store
        .list_work_items(kind_filter, status_filter)?
        .into_iter()
        .filter(|i| phase.is_none_or(|p| i.phase_id.as_deref() == Some(p)))
        .filter(|i| ms_id.as_ref().is_none_or(|id| i.milestone_id.as_ref() == Some(id)))
        .collect();
    emit_mode(
        &items,
        mode,
        |list| {
            for i in list {
                println!("{}\t{}\t{}\t{}", i.key, i.status, i.priority, i.title);
            }
        },
        |list| {
            for i in list {
                print_work_item_tsv(i);
            }
        },
    )
}

fn emit_work_item(item: &WorkItem, mode: OutputMode) -> Result<(), CliError> {
    emit_mode(
        item,
        mode,
        |i| println!("{}\t{}\t{}\t{}", i.key, i.kind, i.status, i.title),
        print_work_item_tsv,
    )
}

fn is_gated_deliverable(store: &ProjectStore, deliverable_key: &str) -> bool {
    let Ok(state) = store.project_state() else {
        return false;
    };
    let Ok(tpl) = builtin_template(&state.template_id) else {
        return false;
    };
    tpl.phases
        .iter()
        .any(|p| p.required_deliverables.iter().any(|d| d == deliverable_key))
        || tpl
            .transitions
            .iter()
            .any(|t| t.required_deliverables.iter().any(|d| d == deliverable_key))
}

fn print_work_item_tsv(item: &WorkItem) {
    println!(
        "{}\t{}\t{}\t{}\t{}\t{}",
        item.id,
        item.key,
        item.kind,
        item.status,
        item.priority,
        sanitize_tsv(&item.title)
    );
}

fn print_deliverable_tsv(d: &Deliverable) {
    println!(
        "{}\t{}\t{}\t{}\t{}\t{}",
        d.id,
        d.key,
        d.phase_id,
        d.status,
        sanitize_tsv(&d.title),
        sanitize_tsv(d.evidence_uri.as_deref().unwrap_or(""))
    );
}

fn print_approval_tsv(a: &Approval) {
    println!(
        "{}\t{}\t{}\t{}\t{}\t{}",
        a.id,
        a.target_type,
        a.target_id,
        a.decision,
        a.actor,
        sanitize_tsv(&a.rationale)
    );
}

fn next_unique_id(prefix: &str) -> String {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let seq = UNIQUE_SEQ.fetch_add(1, Ordering::Relaxed);
    let pid = std::process::id();
    format!("{prefix}-{nanos}-{pid}-{seq}")
}

fn sanitize_tsv(value: &str) -> String {
    value.replace(['\t', '\n', '\r'], " ")
}

fn emit_mode<T: Serialize, FH: FnOnce(&T), FT: FnOnce(&T)>(
    value: &T,
    mode: OutputMode,
    human: FH,
    tsv: FT,
) -> Result<(), CliError> {
    match mode {
        OutputMode::Json => print_json(value),
        OutputMode::Quiet => Ok(()),
        OutputMode::Tsv => {
            tsv(value);
            Ok(())
        }
        OutputMode::Human => {
            human(value);
            Ok(())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use aikya_domain::{Manifest, ToolchainKind};
    use tempfile::tempdir;

    fn setup_project() -> (tempfile::TempDir, PathBuf) {
        let dir = tempdir().unwrap();
        let root = dir.path().to_path_buf();
        let manifest = Manifest::new(
            "proj-pm-test",
            "pm-test",
            "PM Test",
            "software-v1",
            Some(ToolchainKind::Rust),
        )
        .unwrap();
        fs::write(root.join(".aikya.toml"), manifest.to_toml_string().unwrap()).unwrap();
        let mut store = ProjectStore::open(root.join(".aikya.db")).unwrap();
        store
            .init_project(&manifest, &root.to_string_lossy(), "tester", 100)
            .unwrap();
        (dir, root)
    }

    #[test]
    fn pm_handlers_support_milestone_deliverable_approval_and_issue_lifecycle() {
        let (_dir, root) = setup_project();
        handle_milestone(
            MilestoneArgs {
                command: MilestoneCommand::Create {
                    key: "M1".into(),
                    title: "Milestone One".into(),
                    description: "First".into(),
                    phase: Some("initiation".into()),
                },
            },
            Some(&root),
            OutputMode::Quiet,
        )
        .unwrap();

        handle_issue(
            IssueArgs {
                command: IssueCommand::Create {
                    key: "ISS-1".into(),
                    title: "Fix FTS5 query".into(),
                    kind: "issue".into(),
                    description: "Hyphens fail".into(),
                    priority: "p1".into(),
                    phase: Some("initiation".into()),
                    milestone: Some("M1".into()),
                    parent: None,
                    assignee: None,
                    labels: vec!["store".into()],
                },
            },
            Some(&root),
            OutputMode::Tsv,
        )
        .unwrap();

        // Rejecting deliverable without rationale must return PolicyRefusal (exit 6).
        handle_deliverable(
            DeliverableArgs {
                command: DeliverableCommand::Create {
                    key: "project-charter".into(),
                    title: "Charter".into(),
                    phase: "initiation".into(),
                    description: "Charter".into(),
                    milestone: Some("M1".into()),
                },
            },
            Some(&root),
            OutputMode::Quiet,
        )
        .unwrap();

        handle_deliverable(
            DeliverableArgs {
                command: DeliverableCommand::Submit {
                    id_or_key: "project-charter".into(),
                    evidence: None,
                    sha256: None,
                    actor: "cli".into(),
                },
            },
            Some(&root),
            OutputMode::Quiet,
        )
        .unwrap();

        let err = handle_deliverable(
            DeliverableArgs {
                command: DeliverableCommand::Accept {
                    id_or_key: "project-charter".into(),
                    evidence: None,
                    sha256: None,
                    actor: "cli".into(),
                },
            },
            Some(&root),
            OutputMode::Quiet,
        )
        .unwrap_err();
        assert_eq!(err.exit_code(), crate::error::ExitCode::PolicyRefusal);

        handle_deliverable(
            DeliverableArgs {
                command: DeliverableCommand::Accept {
                    id_or_key: "project-charter".into(),
                    evidence: Some("docs/charter.md".into()),
                    sha256: None,
                    actor: "cli".into(),
                },
            },
            Some(&root),
            OutputMode::Quiet,
        )
        .unwrap();
    }
}
