use std::collections::{BTreeMap, HashSet};
use std::io::{self, Write};
use std::path::Path;

use aikya_adapters::{
    detect_toolchains, CliGitAdapter, CliTmuxAdapter, GitAdapter, GitWorktreeEntry,
    StdProcessRunner, TmuxAdapter, TmuxSession, WorktreeInfo,
};
use aikya_domain::{
    builtin_template, compute_milestone_progress, DependencyKind, LifecycleEngine,
    MilestoneStatus, ToolchainKind, WorkItem, WorkItemDependency, WorkItemKind, WorkItemStatus,
    WorkflowExecution,
};
use aikya_store::{GlobalRegistry, ProjectStore};
use clap::Args;
use serde::Serialize;

use crate::commands::{open_project_store, resolve_project_root};
use crate::error::CliError;
use crate::output::{print_json, OutputMode};

#[derive(Debug, Default, Args)]
pub struct DashboardArgs {
    #[arg(long, help = "Render a compact project summary.")]
    pub compact: bool,
    #[arg(long, help = "Disable ANSI color escape sequences.")]
    pub no_color: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct DashboardMilestoneRow {
    pub key: String,
    pub title: String,
    pub status: MilestoneStatus,
    pub phase_id: Option<String>,
    pub percent_complete: u8,
    pub closed_items: usize,
    pub total_items: usize,
    pub accepted_deliverables: usize,
    pub total_deliverables: usize,
    pub open_defects: usize,
    pub ready_to_complete: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct DashboardWorkItemRow {
    pub key: String,
    pub kind: WorkItemKind,
    pub status: WorkItemStatus,
    pub priority: String,
    pub title: String,
    pub ready: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct DashboardWorkflowRow {
    pub id: String,
    pub kind: String,
    pub toolchain: String,
    pub status: String,
    pub exit_code: Option<i32>,
    pub duration_ms: Option<u64>,
}

#[derive(Debug, Clone, Serialize)]
pub struct DashboardCounts {
    pub total: usize,
    pub open: usize,
    pub in_progress: usize,
    pub blocked: usize,
    pub in_review: usize,
    pub done: usize,
    pub cancelled: usize,
    pub ready: usize,
}

#[derive(Debug, Clone, Serialize)]
pub struct DashboardSummary {
    pub initialized: bool,
    pub root: String,
    pub project_name: Option<String>,
    pub project_slug: Option<String>,
    pub template_id: Option<String>,
    pub template_version: Option<u32>,
    pub current_phase: Option<String>,
    pub available_transitions: Vec<String>,
    pub git_branch: Option<String>,
    pub is_linked_worktree: bool,
    pub toolchains: Vec<ToolchainKind>,
    pub registered_projects: usize,
    pub work_item_counts: DashboardCounts,
    pub work_items: usize,
    pub ready_items: Vec<DashboardWorkItemRow>,
    pub milestones: usize,
    pub milestone_rows: Vec<DashboardMilestoneRow>,
    pub worktrees: Vec<GitWorktreeEntry>,
    pub active_sessions: usize,
    pub sessions: Vec<TmuxSession>,
    pub recent_workflows: Vec<DashboardWorkflowRow>,
}

pub fn handle(
    args: DashboardArgs,
    project_opt: Option<&Path>,
    mode: OutputMode,
) -> Result<(), CliError> {
    let root = resolve_project_root(project_opt)?;
    let runner = StdProcessRunner;
    let tmux = CliTmuxAdapter::new(&runner);
    let git = CliGitAdapter::new(&runner);

    let sessions = tmux.list_sessions().unwrap_or_default();
    let wt_info = git.resolve_worktree(&root).ok();
    let wt_root = wt_info
        .as_ref()
        .map(|w| w.top_level.as_path())
        .unwrap_or(root.as_path());
    let worktrees = git.list_worktrees(wt_root).unwrap_or_default();
    let toolchains = detect_toolchains(&root);
    let registered_projects = GlobalRegistry::open_default()
        .and_then(|reg| reg.list())
        .map(|list| list.len())
        .unwrap_or(0);

    let store_opt = open_project_store(Some(&root)).ok().map(|(_, s)| s);
    let summary = build_summary(
        &root,
        store_opt.as_ref(),
        wt_info.as_ref(),
        worktrees,
        toolchains,
        sessions,
        registered_projects,
    )?;

    match mode {
        OutputMode::Json => print_json(&summary),
        OutputMode::Quiet => Ok(()),
        OutputMode::Tsv => {
            let mut stdout = io::stdout().lock();
            render_tsv(&summary, &mut stdout)?;
            Ok(())
        }
        OutputMode::Human => {
            let use_color = !args.no_color
                && std::env::var_os("NO_COLOR")
                    .map(|v| v.is_empty())
                    .unwrap_or(true);
            let mut stdout = io::stdout().lock();
            render_ansi(&summary, args.compact, use_color, &mut stdout)?;
            Ok(())
        }
    }
}

pub(crate) fn build_summary(
    root: &Path,
    store_opt: Option<&ProjectStore>,
    wt_info: Option<&WorktreeInfo>,
    worktrees: Vec<GitWorktreeEntry>,
    toolchains: Vec<ToolchainKind>,
    sessions: Vec<TmuxSession>,
    registered_projects: usize,
) -> Result<DashboardSummary, CliError> {
    let root_str = root.to_string_lossy().into_owned();
    let git_branch = wt_info.and_then(|w| w.branch.clone());
    let is_linked_worktree = wt_info.is_some_and(|w| w.is_linked_worktree);

    let Some(store) = store_opt else {
        return Ok(DashboardSummary {
            initialized: false,
            root: root_str,
            project_name: None,
            project_slug: None,
            template_id: None,
            template_version: None,
            current_phase: None,
            available_transitions: Vec::new(),
            git_branch,
            is_linked_worktree,
            toolchains,
            registered_projects,
            work_item_counts: DashboardCounts {
                total: 0,
                open: 0,
                in_progress: 0,
                blocked: 0,
                in_review: 0,
                done: 0,
                cancelled: 0,
                ready: 0,
            },
            work_items: 0,
            ready_items: Vec::new(),
            milestones: 0,
            milestone_rows: Vec::new(),
            worktrees,
            active_sessions: sessions.len(),
            sessions,
            recent_workflows: Vec::new(),
        });
    };

    let state = store.project_state()?;
    let available_transitions = builtin_template(&state.template_id)
        .ok()
        .and_then(|tpl| {
            LifecycleEngine::available_transitions(&tpl, &state.current_phase)
                .ok()
                .map(|list| list.into_iter().map(|t| t.id.clone()).collect())
        })
        .unwrap_or_default();

    let items = store.list_work_items(None, None)?;
    let deps = store.list_dependencies()?;
    let milestones = store.list_milestones()?;
    let deliverables = store.list_deliverables(None)?;
    let workflows = store.list_workflow_executions()?;

    let (work_item_counts, ready_items) = summarize_work_items(&items, &deps);

    let milestone_rows: Vec<DashboardMilestoneRow> = milestones
        .iter()
        .map(|m| {
            let prog = compute_milestone_progress(&m.id, &items, &deliverables);
            DashboardMilestoneRow {
                key: m.key.clone(),
                title: m.title.clone(),
                status: m.status,
                phase_id: m.phase_id.clone(),
                percent_complete: prog.percent_complete,
                closed_items: prog.closed_items,
                total_items: prog.total_items,
                accepted_deliverables: prog.accepted_deliverables,
                total_deliverables: prog.total_deliverables,
                open_defects: prog.open_defects,
                ready_to_complete: prog.ready_to_complete,
            }
        })
        .collect();

    let recent_workflows = summarize_recent_workflows(&workflows, 5);

    Ok(DashboardSummary {
        initialized: true,
        root: root_str,
        project_name: Some(state.name),
        project_slug: Some(state.slug),
        template_id: Some(state.template_id),
        template_version: Some(state.template_version),
        current_phase: Some(state.current_phase),
        available_transitions,
        git_branch,
        is_linked_worktree,
        toolchains,
        registered_projects,
        work_item_counts,
        work_items: items.len(),
        ready_items,
        milestones: milestone_rows.len(),
        milestone_rows,
        worktrees,
        active_sessions: sessions.len(),
        sessions,
        recent_workflows,
    })
}

fn summarize_work_items(
    items: &[WorkItem],
    deps: &[WorkItemDependency],
) -> (DashboardCounts, Vec<DashboardWorkItemRow>) {
    let status_by_id: BTreeMap<&str, WorkItemStatus> =
        items.iter().map(|i| (i.id.as_str(), i.status)).collect();

    let mut blocked_ids: HashSet<&str> = HashSet::new();
    for edge in deps {
        if edge.kind != DependencyKind::Blocks {
            continue;
        }
        let blocker_open = status_by_id
            .get(edge.blocker_id.as_str())
            .is_some_and(|st| !st.is_closed());
        if blocker_open {
            blocked_ids.insert(edge.blocked_id.as_str());
        }
    }

    let mut counts = DashboardCounts {
        total: items.len(),
        open: 0,
        in_progress: 0,
        blocked: 0,
        in_review: 0,
        done: 0,
        cancelled: 0,
        ready: 0,
    };

    let mut ready_candidates: Vec<(&WorkItem, bool)> = Vec::new();
    for item in items {
        match item.status {
            WorkItemStatus::Open => counts.open += 1,
            WorkItemStatus::InProgress => counts.in_progress += 1,
            WorkItemStatus::Blocked => counts.blocked += 1,
            WorkItemStatus::InReview => counts.in_review += 1,
            WorkItemStatus::Done => counts.done += 1,
            WorkItemStatus::Cancelled => counts.cancelled += 1,
        }
        if !item.status.is_closed() {
            let is_ready =
                item.status != WorkItemStatus::Blocked && !blocked_ids.contains(item.id.as_str());
            if is_ready {
                counts.ready += 1;
                ready_candidates.push((item, true));
            }
        }
    }

    ready_candidates.sort_by(|(a, _), (b, _)| {
        a.priority
            .cmp(&b.priority)
            .then_with(|| a.created_at.cmp(&b.created_at))
            .then_with(|| a.key.cmp(&b.key))
    });

    let ready_rows = ready_candidates
        .into_iter()
        .take(6)
        .map(|(item, ready)| DashboardWorkItemRow {
            key: item.key.clone(),
            kind: item.kind,
            status: item.status,
            priority: item.priority.as_str().to_string(),
            title: item.title.clone(),
            ready,
        })
        .collect();

    (counts, ready_rows)
}

fn summarize_recent_workflows(
    workflows: &[WorkflowExecution],
    limit: usize,
) -> Vec<DashboardWorkflowRow> {
    workflows
        .iter()
        .rev()
        .take(limit)
        .map(|wf| DashboardWorkflowRow {
            id: wf.id.clone(),
            kind: wf.workflow_kind.as_str().to_string(),
            toolchain: wf.toolchain.as_str().to_string(),
            status: wf.status.as_str().to_string(),
            exit_code: wf.exit_code,
            duration_ms: wf.duration_ms,
        })
        .collect()
}

pub(crate) fn render_tsv(summary: &DashboardSummary, out: &mut dyn Write) -> io::Result<()> {
    writeln!(
        out,
        "project\t{}\t{}\t{}",
        sanitize_tsv(summary.project_slug.as_deref().unwrap_or("uninitialized")),
        sanitize_tsv(summary.current_phase.as_deref().unwrap_or("-")),
        sanitize_tsv(&summary.root)
    )?;
    for ms in &summary.milestone_rows {
        writeln!(
            out,
            "milestone\t{}\t{}\t{}%",
            sanitize_tsv(&ms.key),
            sanitize_tsv(ms.status.as_str()),
            ms.percent_complete
        )?;
    }
    for item in &summary.ready_items {
        writeln!(
            out,
            "ready_item\t{}\t{}\t{}",
            sanitize_tsv(&item.key),
            sanitize_tsv(item.status.as_str()),
            sanitize_tsv(&item.title)
        )?;
    }
    for wt in &summary.worktrees {
        writeln!(
            out,
            "worktree\t{}\t{}\t{}",
            sanitize_tsv(wt.branch.as_deref().unwrap_or("detached")),
            if wt.bare { "bare" } else { "active" },
            sanitize_tsv(&wt.path.to_string_lossy())
        )?;
    }
    for sess in &summary.sessions {
        writeln!(
            out,
            "session\t{}\t{}\t{}",
            sanitize_tsv(&sess.name),
            if sess.attached { "attached" } else { "detached" },
            sanitize_tsv(&sess.path.to_string_lossy())
        )?;
    }
    for wf in &summary.recent_workflows {
        writeln!(
            out,
            "workflow\t{}\t{}\t{}",
            sanitize_tsv(&wf.kind),
            sanitize_tsv(&wf.status),
            wf.exit_code
                .map(|c| c.to_string())
                .unwrap_or_else(|| "-".to_string())
        )?;
    }
    Ok(())
}

fn sanitize_tsv(raw: &str) -> String {
    raw.replace(['\t', '\n', '\r'], " ")
}

struct Palette {
    bold: &'static str,
    dim: &'static str,
    cyan: &'static str,
    mauve: &'static str,
    green: &'static str,
    yellow: &'static str,
    red: &'static str,
    reset: &'static str,
}

impl Palette {
    fn new(use_color: bool) -> Self {
        if use_color {
            Self {
                bold: "\x1b[1m",
                dim: "\x1b[2m",
                cyan: "\x1b[36m",
                mauve: "\x1b[35m",
                green: "\x1b[32m",
                yellow: "\x1b[33m",
                red: "\x1b[31m",
                reset: "\x1b[0m",
            }
        } else {
            Self {
                bold: "",
                dim: "",
                cyan: "",
                mauve: "",
                green: "",
                yellow: "",
                red: "",
                reset: "",
            }
        }
    }
}

pub(crate) fn render_ansi(
    summary: &DashboardSummary,
    compact: bool,
    use_color: bool,
    out: &mut dyn Write,
) -> io::Result<()> {
    let p = Palette::new(use_color);
    let project_label = summary
        .project_name
        .as_deref()
        .unwrap_or("uninitialized");
    let phase_label = summary.current_phase.as_deref().unwrap_or("-");
    let branch_label = summary.git_branch.as_deref().unwrap_or("-");

    if compact {
        writeln!(
            out,
            "{}{}AIKYA{}  {}  {}phase:{} {}  {}branch:{} {}  {}ready/open:{} {}/{}  {}milestones:{} {}  {}sessions:{} {}",
            p.bold,
            p.mauve,
            p.reset,
            project_label,
            p.dim,
            p.reset,
            phase_label,
            p.dim,
            p.reset,
            branch_label,
            p.dim,
            p.reset,
            summary.work_item_counts.ready,
            summary.work_item_counts.open + summary.work_item_counts.in_progress,
            p.dim,
            p.reset,
            summary.milestones,
            p.dim,
            p.reset,
            summary.active_sessions,
        )?;
        return Ok(());
    }

    writeln!(
        out,
        "{}{}AIKYA Project Dashboard{}  {}{}{}",
        p.bold, p.mauve, p.reset, p.dim, summary.root, p.reset
    )?;

    let tc_list = if summary.toolchains.is_empty() {
        "none".to_string()
    } else {
        summary
            .toolchains
            .iter()
            .map(ToString::to_string)
            .collect::<Vec<_>>()
            .join(", ")
    };

    if summary.initialized {
        let tpl = summary.template_id.as_deref().unwrap_or("-");
        let ver = summary.template_version.unwrap_or(1);
        let wt_tag = if summary.is_linked_worktree {
            "linked"
        } else {
            "main"
        };
        let next_tr = if summary.available_transitions.is_empty() {
            "none".to_string()
        } else {
            summary.available_transitions.join(", ")
        };
        writeln!(
            out,
            "  {}Project:{} {} ({})  {}Template:{} {} v{}  {}Phase:{} {}{}{}",
            p.cyan,
            p.reset,
            project_label,
            summary.project_slug.as_deref().unwrap_or("-"),
            p.cyan,
            p.reset,
            tpl,
            ver,
            p.cyan,
            p.reset,
            p.bold,
            phase_label,
            p.reset
        )?;
        writeln!(
            out,
            "  {}Git:{} {} [{}]  {}Toolchains:{} {}  {}Next:{} {}",
            p.cyan, p.reset, branch_label, wt_tag, p.cyan, p.reset, tc_list, p.cyan, p.reset, next_tr
        )?;
    } else {
        writeln!(
            out,
            "  {}State:{} {}uninitialized{} (run `aikya init`)  {}Git:{} {}  {}Toolchains:{} {}  {}Registered:{} {}",
            p.cyan,
            p.reset,
            p.yellow,
            p.reset,
            p.cyan,
            p.reset,
            branch_label,
            p.cyan,
            p.reset,
            tc_list,
            p.cyan,
            p.reset,
            summary.registered_projects
        )?;
    }

    writeln!(out)?;
    writeln!(
        out,
        "{}{}Milestones{} ({})",
        p.bold, p.cyan, p.reset, summary.milestones
    )?;
    if summary.milestone_rows.is_empty() {
        writeln!(out, "  {}(none){}", p.dim, p.reset)?;
    } else {
        for ms in &summary.milestone_rows {
            let bar = progress_bar(ms.percent_complete, 12);
            let tone = if ms.ready_to_complete || ms.status == MilestoneStatus::Completed {
                p.green
            } else if ms.open_defects > 0 {
                p.yellow
            } else {
                p.cyan
            };
            writeln!(
                out,
                "  {:<10} {}[{bar}]{} {:>3}%  {}  ({}/{} items, {}/{} deliv, {} defects)",
                ms.key,
                tone,
                p.reset,
                ms.percent_complete,
                ms.title,
                ms.closed_items,
                ms.total_items,
                ms.accepted_deliverables,
                ms.total_deliverables,
                ms.open_defects
            )?;
        }
    }

    writeln!(out)?;
    let c = &summary.work_item_counts;
    writeln!(
        out,
        "{}{}Work Items{}  ready={} open={} in_progress={} blocked={} in_review={} done={}",
        p.bold, p.cyan, p.reset, c.ready, c.open, c.in_progress, c.blocked, c.in_review, c.done
    )?;
    if summary.ready_items.is_empty() {
        writeln!(out, "  {}(no ready items){}", p.dim, p.reset)?;
    } else {
        for item in &summary.ready_items {
            let p_color = match item.priority.as_str() {
                "p0" => p.red,
                "p1" => p.yellow,
                _ => p.green,
            };
            writeln!(
                out,
                "  {:<10} {}{:<3}{} {:<11} {:<11} {}",
                item.key, p_color, item.priority, p.reset, item.kind, item.status, item.title
            )?;
        }
    }

    writeln!(out)?;
    writeln!(
        out,
        "{}{}Worktrees & Tmux Sessions{}  (worktrees={}, sessions={})",
        p.bold,
        p.cyan,
        p.reset,
        summary.worktrees.len(),
        summary.active_sessions
    )?;
    if summary.worktrees.is_empty() && summary.sessions.is_empty() {
        writeln!(out, "  {}(none){}", p.dim, p.reset)?;
    } else {
        for (idx, wt) in summary.worktrees.iter().enumerate() {
            let tag = if idx == 0 { "main" } else { "linked" };
            let br = wt.branch.as_deref().unwrap_or("detached");
            writeln!(
                out,
                "  [wt:{:<6}] {:<18} {}",
                tag,
                br,
                wt.path.display()
            )?;
        }
        for sess in &summary.sessions {
            let marker = if sess.path == Path::new(&summary.root)
                || summary.worktrees.iter().any(|w| w.path == sess.path)
            {
                "*"
            } else {
                " "
            };
            let attached = if sess.attached { "attached" } else { "detached" };
            let br = sess.git_branch.as_deref().unwrap_or("-");
            writeln!(
                out,
                "  {} [tmux]    {:<20} ({} win, {}, branch={})  {}",
                marker,
                sess.name,
                sess.windows,
                attached,
                br,
                sess.path.display()
            )?;
        }
    }

    writeln!(out)?;
    writeln!(
        out,
        "{}{}Recent Workflow Checks{} ({})",
        p.bold,
        p.cyan,
        p.reset,
        summary.recent_workflows.len()
    )?;
    if summary.recent_workflows.is_empty() {
        writeln!(out, "  {}(none){}", p.dim, p.reset)?;
    } else {
        for wf in &summary.recent_workflows {
            let st_color = match wf.status.as_str() {
                "succeeded" => p.green,
                "failed" | "timed_out" => p.red,
                _ => p.yellow,
            };
            let code = wf
                .exit_code
                .map(|v| format!("exit={v}"))
                .unwrap_or_else(|| "exit=-".to_string());
            let dur = wf
                .duration_ms
                .map(|ms| format!("{ms}ms"))
                .unwrap_or_else(|| "-".to_string());
            writeln!(
                out,
                "  {:<8} {:<8} {}{:<10}{} {:<8} {}",
                wf.kind, wf.toolchain, st_color, wf.status, p.reset, code, dur
            )?;
        }
    }

    writeln!(out)?;
    writeln!(
        out,
        "{}Actions: Prefix+A AIKYA menu · aikya work queue · aikya lifecycle status{}",
        p.dim, p.reset
    )?;
    Ok(())
}

fn progress_bar(percent: u8, width: usize) -> String {
    let filled = ((usize::from(percent) * width) + 50) / 100;
    let filled = filled.min(width);
    let empty = width.saturating_sub(filled);
    format!("{}{}", "#".repeat(filled), "-".repeat(empty))
}

#[cfg(test)]
mod tests {
    use super::*;
    use aikya_domain::{
        ExecutionStatus, Manifest, Milestone, Priority, WorkItem, WorkItemDependency,
        WorkflowExecution, WorkflowKind,
    };
    use std::path::PathBuf;

    #[test]
    fn uninitialized_dashboard_renders_clean_ansi_compact_and_tsv() {
        let root = PathBuf::from("/tmp/sample-proj");
        let summary = build_summary(
            &root,
            None,
            None,
            Vec::new(),
            vec![ToolchainKind::Rust],
            Vec::new(),
            2,
        )
        .expect("uninitialized summary should succeed");

        assert!(!summary.initialized);
        assert_eq!(summary.registered_projects, 2);

        let mut ansi_buf = Vec::new();
        render_ansi(&summary, false, true, &mut ansi_buf).unwrap();
        let ansi = String::from_utf8(ansi_buf).unwrap();
        assert!(ansi.contains("\x1b["), "ANSI mode should emit escapes");
        assert!(ansi.contains("uninitialized"));
        assert!(ansi.contains("rust"));

        let mut plain_buf = Vec::new();
        render_ansi(&summary, true, false, &mut plain_buf).unwrap();
        let compact = String::from_utf8(plain_buf).unwrap();
        assert!(!compact.contains("\x1b["), "--no-color must omit escapes");
        assert!(compact.contains("AIKYA"));
        assert!(compact.contains("uninitialized"));

        let mut tsv_buf = Vec::new();
        render_tsv(&summary, &mut tsv_buf).unwrap();
        let tsv = String::from_utf8(tsv_buf).unwrap();
        assert!(tsv.starts_with("project\tuninitialized\t-\t/tmp/sample-proj\n"));
    }

    #[test]
    fn initialized_dashboard_tracks_ready_vs_blocked_milestones_and_workflows() {
        let mut store = ProjectStore::open_in_memory().unwrap();
        let manifest = Manifest::new(
            "proj-1",
            "demo",
            "Demo Project",
            "software-v1",
            Some(ToolchainKind::Rust),
        )
        .unwrap();
        store
            .init_project(&manifest, "/tmp/demo", "tester", 100)
            .unwrap();

        let ms = Milestone {
            id: "ms-1".to_string(),
            key: "M1".to_string(),
            title: "Alpha Milestone".to_string(),
            description: String::new(),
            phase_id: Some("initiation".to_string()),
            status: MilestoneStatus::Active,
            due_at: None,
            created_at: 101,
            updated_at: 101,
        };
        store.create_milestone(&ms, "tester").unwrap();

        let blocker = WorkItem {
            id: "wi-1".to_string(),
            key: "ISS-1".to_string(),
            kind: WorkItemKind::Issue,
            title: "Foundation work".to_string(),
            description: String::new(),
            status: WorkItemStatus::Open,
            priority: Priority::P1,
            parent_id: None,
            milestone_id: Some("ms-1".to_string()),
            phase_id: None,
            assignee: None,
            labels: Vec::new(),
            created_at: 102,
            updated_at: 102,
            closed_at: None,
        };
        let blocked = WorkItem {
            id: "wi-2".to_string(),
            key: "ISS-2".to_string(),
            kind: WorkItemKind::Task,
            title: "Follow-up task".to_string(),
            description: String::new(),
            status: WorkItemStatus::Open,
            priority: Priority::P0,
            parent_id: None,
            milestone_id: Some("ms-1".to_string()),
            phase_id: None,
            assignee: None,
            labels: Vec::new(),
            created_at: 103,
            updated_at: 103,
            closed_at: None,
        };
        store.create_work_item(&blocker, "tester").unwrap();
        store.create_work_item(&blocked, "tester").unwrap();
        store
            .add_dependency(
                &WorkItemDependency {
                    blocker_id: "wi-1".to_string(),
                    blocked_id: "wi-2".to_string(),
                    kind: DependencyKind::Blocks,
                    created_at: 104,
                },
                "tester",
            )
            .unwrap();

        let wf = WorkflowExecution {
            id: "wf-1".to_string(),
            workflow_kind: WorkflowKind::Test,
            toolchain: ToolchainKind::Rust,
            command_argv: vec!["cargo".into(), "test".into()],
            cwd: "/tmp/demo".to_string(),
            status: ExecutionStatus::Succeeded,
            exit_code: Some(0),
            duration_ms: Some(42),
            phase_id: Some("initiation".to_string()),
            work_item_id: Some("wi-1".to_string()),
            output_excerpt: String::new(),
            started_at: 105,
            finished_at: Some(106),
        };
        store.record_workflow_execution(&wf, "tester").unwrap();

        let summary = build_summary(
            Path::new("/tmp/demo"),
            Some(&store),
            None,
            vec![GitWorktreeEntry {
                path: PathBuf::from("/tmp/demo"),
                head_oid: Some("abc1234".into()),
                branch: Some("main".into()),
                bare: false,
                detached: false,
            }],
            vec![ToolchainKind::Rust],
            vec![TmuxSession {
                id: "$1".into(),
                name: "demo-123456".into(),
                path: PathBuf::from("/tmp/demo"),
                windows: 2,
                attached: true,
                aikya_root: Some("/tmp/demo".into()),
                aikya_repo: Some("demo".into()),
                aikya_worktree: None,
                git_branch: Some("main".into()),
            }],
            1,
        )
        .unwrap();

        assert!(summary.initialized);
        assert_eq!(summary.current_phase.as_deref(), Some("initiation"));
        assert_eq!(summary.work_item_counts.ready, 1);
        assert_eq!(summary.ready_items.len(), 1);
        assert_eq!(summary.ready_items[0].key, "ISS-1");
        assert_eq!(summary.milestone_rows[0].key, "M1");
        assert_eq!(summary.recent_workflows.len(), 1);

        let mut buf = Vec::new();
        render_ansi(&summary, false, false, &mut buf).unwrap();
        let text = String::from_utf8(buf).unwrap();
        assert!(text.contains("Demo Project"));
        assert!(text.contains("initiation"));
        assert!(text.contains("Alpha Milestone"));
        assert!(text.contains("ISS-1"));
        assert!(text.contains("demo-123456"));
        assert!(text.contains("succeeded"));
    }
}
