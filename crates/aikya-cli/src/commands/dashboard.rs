use std::path::Path;

use aikya_adapters::{CliTmuxAdapter, StdProcessRunner, TmuxAdapter};
use clap::Args;
use serde::Serialize;

use crate::commands::{emit, open_project_store, resolve_project_root};
use crate::error::CliError;
use crate::output::OutputMode;

#[derive(Debug, Default, Args)]
pub struct DashboardArgs {}

pub fn handle(
    _args: DashboardArgs,
    project_opt: Option<&Path>,
    mode: OutputMode,
) -> Result<(), CliError> {
    let root = resolve_project_root(project_opt)?;
    let runner = StdProcessRunner;
    let tmux = CliTmuxAdapter::new(&runner);
    let sessions = tmux.list_sessions().unwrap_or_default();

    #[derive(Serialize)]
    struct DashboardSummary {
        root: String,
        project_name: Option<String>,
        current_phase: Option<String>,
        work_items: usize,
        milestones: usize,
        active_sessions: usize,
    }

    let summary = match open_project_store(Some(&root)) {
        Ok((_, store)) => {
            let state = store.project_state()?;
            let items = store.list_work_items(None, None)?;
            let milestones = store.list_milestones()?;
            DashboardSummary {
                root: root.to_string_lossy().into_owned(),
                project_name: Some(state.name),
                current_phase: Some(state.current_phase),
                work_items: items.len(),
                milestones: milestones.len(),
                active_sessions: sessions.len(),
            }
        }
        Err(_) => DashboardSummary {
            root: root.to_string_lossy().into_owned(),
            project_name: None,
            current_phase: None,
            work_items: 0,
            milestones: 0,
            active_sessions: sessions.len(),
        },
    };

    emit(&summary, mode, |s| {
        println!(
            "AIKYA Dashboard | root={} | project={} | phase={} | items={} | milestones={} | sessions={}",
            s.root,
            s.project_name.as_deref().unwrap_or("uninitialized"),
            s.current_phase.as_deref().unwrap_or("-"),
            s.work_items,
            s.milestones,
            s.active_sessions
        );
    })
}
