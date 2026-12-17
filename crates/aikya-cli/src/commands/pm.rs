use std::path::{Path, PathBuf};

use aikya_adapters::discover_all_tasks;
use aikya_domain::{
    Approval, ApprovalDecision, ApprovalTargetType, Deliverable, DeliverableStatus,
    DependencyKind, Milestone, MilestoneStatus, Priority, WorkItem, WorkItemDependency,
    WorkItemKind, WorkItemStatus,
};
use aikya_store::unix_now;
use clap::{Args, Subcommand};

use crate::commands::{emit, open_project_store, resolve_project_root};
use crate::error::CliError;
use crate::output::OutputMode;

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
        } => {
            let now = unix_now();
            let item = WorkItem {
                id: format!("wi-{}-{now}", key.to_ascii_lowercase()),
                key,
                kind,
                title,
                description,
                status: WorkItemStatus::Open,
                priority: Priority::parse(&priority)?,
                parent_id: None,
                milestone_id: milestone,
                phase_id: phase,
                assignee: None,
                labels: Vec::new(),
                created_at: now,
                updated_at: now,
                closed_at: None,
            };
            store.create_work_item(&item, "cli")?;
            emit(&item, mode, |i| println!("Created {} {}", i.kind, i.key))
        }
        SimpleWorkItemCommand::List { status } => {
            let status_filter = status.as_deref().map(WorkItemStatus::parse).transpose()?;
            let items = store.list_work_items(Some(kind), status_filter)?;
            emit(&items, mode, |list| {
                for i in list {
                    println!("{}\t{}\t{}\t{}", i.key, i.status, i.priority, i.title);
                }
            })
        }
        SimpleWorkItemCommand::Show { id_or_key } => {
            let item = store.get_work_item(&id_or_key)?;
            emit(&item, mode, |i| {
                println!("{}\t{}\t{}\t{}", i.key, i.kind, i.status, i.title);
            })
        }
        SimpleWorkItemCommand::Status { id_or_key, status } => {
            let next = WorkItemStatus::parse(&status)?;
            let updated =
                store.update_work_item_status(&id_or_key, next, "cli", None, unix_now())?;
            emit(&updated, mode, |i| {
                println!("Updated {} -> {}", i.key, i.status)
            })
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
        } => {
            let now = unix_now();
            let item = WorkItem {
                id: format!("wi-{}-{now}", key.to_ascii_lowercase()),
                key,
                kind: WorkItemKind::parse(&kind)?,
                title,
                description,
                status: WorkItemStatus::Open,
                priority: Priority::parse(&priority)?,
                parent_id: None,
                milestone_id: milestone,
                phase_id: phase,
                assignee: None,
                labels: Vec::new(),
                created_at: now,
                updated_at: now,
                closed_at: None,
            };
            store.create_work_item(&item, "cli")?;
            emit(&item, mode, |i| println!("Created {} {}", i.kind, i.key))
        }
        IssueCommand::List { status } => {
            let status_filter = status.as_deref().map(WorkItemStatus::parse).transpose()?;
            let items = store.list_work_items(None, status_filter)?;
            emit(&items, mode, |list| {
                for i in list {
                    println!("{}\t{}\t{}\t{}", i.key, i.kind, i.status, i.title);
                }
            })
        }
        IssueCommand::Show { id_or_key } => {
            let item = store.get_work_item(&id_or_key)?;
            emit(&item, mode, |i| {
                println!("{}\t{}\t{}\t{}", i.key, i.kind, i.status, i.title)
            })
        }
        IssueCommand::Status { id_or_key, status } => {
            let next = WorkItemStatus::parse(&status)?;
            let updated =
                store.update_work_item_status(&id_or_key, next, "cli", None, unix_now())?;
            emit(&updated, mode, |i| {
                println!("Updated {} -> {}", i.key, i.status)
            })
        }
        IssueCommand::Search { query } => {
            let hits = store.search_work_items(&query)?;
            emit(&hits, mode, |list| {
                for i in list {
                    println!("{}\t{}\t{}\t{}", i.key, i.kind, i.status, i.title);
                }
            })
        }
        IssueCommand::Depend { blocker, blocked } => {
            let b1 = store.get_work_item(&blocker)?;
            let b2 = store.get_work_item(&blocked)?;
            let dep = WorkItemDependency {
                blocker_id: b1.id,
                blocked_id: b2.id,
                kind: DependencyKind::Blocks,
                created_at: unix_now(),
            };
            store.add_dependency(&dep, "cli")?;
            emit(&dep, mode, |_| {
                println!("Added dependency {blocker} -> {blocked}")
            })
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
            emit(&tasks, mode, |list| {
                for t in list {
                    println!("{}\t{}\t{}", t.id, t.toolchain, t.argv.join(" "));
                }
            })
        }
        TaskCommand::Create {
            key,
            title,
            description,
            priority,
            phase,
            milestone,
        } => {
            let (_, mut store) = open_project_store(project_opt)?;
            let now = unix_now();
            let item = WorkItem {
                id: format!("wi-{}-{now}", key.to_ascii_lowercase()),
                key,
                kind: WorkItemKind::Task,
                title,
                description,
                status: WorkItemStatus::Open,
                priority: Priority::parse(&priority)?,
                parent_id: None,
                milestone_id: milestone,
                phase_id: phase,
                assignee: None,
                labels: Vec::new(),
                created_at: now,
                updated_at: now,
                closed_at: None,
            };
            store.create_work_item(&item, "cli")?;
            emit(&item, mode, |i| println!("Created task {}", i.key))
        }
        TaskCommand::List { status } => {
            let (_, store) = open_project_store(project_opt)?;
            let status_filter = status.as_deref().map(WorkItemStatus::parse).transpose()?;
            let items = store.list_work_items(Some(WorkItemKind::Task), status_filter)?;
            emit(&items, mode, |list| {
                for i in list {
                    println!("{}\t{}\t{}\t{}", i.key, i.status, i.priority, i.title);
                }
            })
        }
        TaskCommand::Status { id_or_key, status } => {
            let (_, mut store) = open_project_store(project_opt)?;
            let next = WorkItemStatus::parse(&status)?;
            let updated =
                store.update_work_item_status(&id_or_key, next, "cli", None, unix_now())?;
            emit(&updated, mode, |i| {
                println!("Updated {} -> {}", i.key, i.status)
            })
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
                id: format!("ms-{}-{now}", key.to_ascii_lowercase()),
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
            emit(&ms, mode, |m| println!("Created milestone {}", m.key))
        }
        MilestoneCommand::List => {
            let list = store.list_milestones()?;
            emit(&list, mode, |rows| {
                for m in rows {
                    println!("{}\t{}\t{}", m.key, m.status, m.title);
                }
            })
        }
        MilestoneCommand::Progress { id_or_key } => {
            let prog = store.milestone_progress(&id_or_key)?;
            emit(&prog, mode, |p| {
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
            })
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
            let now = unix_now();
            let d = Deliverable {
                id: format!("del-{}-{now}", key.to_ascii_lowercase()),
                key,
                title,
                description,
                milestone_id: milestone,
                phase_id: phase,
                status: DeliverableStatus::Pending,
                evidence_uri: None,
                evidence_sha256: None,
                created_at: now,
                updated_at: now,
            };
            store.create_deliverable(&d, "cli")?;
            emit(&d, mode, |x| println!("Created deliverable {}", x.key))
        }
        DeliverableCommand::List { phase } => {
            let rows = store.list_deliverables(phase.as_deref())?;
            emit(&rows, mode, |list| {
                for d in list {
                    println!("{}\t{}\t{}\t{}", d.key, d.phase_id, d.status, d.title);
                }
            })
        }
        DeliverableCommand::Submit {
            id_or_key,
            evidence,
        } => {
            let d = store.update_deliverable_status(
                &id_or_key,
                DeliverableStatus::Submitted,
                evidence,
                None,
                "cli",
                None,
                unix_now(),
            )?;
            emit(&d, mode, |x| println!("Submitted {}", x.key))
        }
        DeliverableCommand::Accept {
            id_or_key,
            evidence,
        } => {
            let d = store.update_deliverable_status(
                &id_or_key,
                DeliverableStatus::Accepted,
                evidence,
                None,
                "cli",
                None,
                unix_now(),
            )?;
            emit(&d, mode, |x| println!("Accepted {}", x.key))
        }
        DeliverableCommand::Reject {
            id_or_key,
            rationale,
        } => {
            let d = store.update_deliverable_status(
                &id_or_key,
                DeliverableStatus::Rejected,
                None,
                None,
                "cli",
                Some(&rationale),
                unix_now(),
            )?;
            emit(&d, mode, |x| println!("Rejected {}", x.key))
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
        ApprovalCommand::Record {
            target_type,
            target_id,
            decision,
            actor,
            rationale,
        } => {
            let now = unix_now();
            let app = Approval {
                id: format!("app-{now}"),
                target_type: ApprovalTargetType::parse(&target_type)?,
                target_id,
                decision: ApprovalDecision::parse(&decision)?,
                actor,
                rationale,
                created_at: now,
                decided_at: Some(now),
            };
            store.record_approval(&app)?;
            emit(&app, mode, |a| {
                println!("Recorded approval {} ({})", a.id, a.decision)
            })
        }
        ApprovalCommand::List => {
            let list = store.list_approvals()?;
            emit(&list, mode, |rows| {
                for a in rows {
                    println!("{}\t{}\t{}\t{}", a.id, a.target_id, a.decision, a.actor);
                }
            })
        }
        ApprovalCommand::Audit { limit } => {
            let events = store.list_audit_events(Some(limit))?;
            emit(&events, mode, |rows| {
                for e in rows {
                    println!(
                        "{}\t{}\t{}\t{}",
                        e.occurred_at, e.action, e.entity_type, e.entity_id
                    );
                }
            })
        }
    }
}
