use std::path::Path;

use aikya_domain::{topological_order, WorkItem, WorkItemStatus};
use aikya_store::unix_now;
use clap::{Args, Subcommand};

use crate::commands::{emit, open_project_store};
use crate::error::CliError;
use crate::output::OutputMode;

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

pub fn handle(
    args: WorkArgs,
    project_opt: Option<&Path>,
    mode: OutputMode,
) -> Result<(), CliError> {
    let (_, mut store) = open_project_store(project_opt)?;
    match args.command {
        WorkCommand::Queue => {
            let items = store.list_work_items(None, None)?;
            let deps = store.list_dependencies()?;
            let ids: Vec<String> = items.iter().map(|i| i.id.clone()).collect();
            let order = topological_order(&ids, &deps)?;
            let ordered: Vec<WorkItem> = order
                .into_iter()
                .filter_map(|id| {
                    items
                        .iter()
                        .find(|i| i.id == id && !i.status.is_closed())
                        .cloned()
                })
                .collect();
            emit(&ordered, mode, |rows| {
                for i in rows {
                    println!("{}\t{}\t{}\t{}", i.key, i.kind, i.status, i.title);
                }
            })
        }
        WorkCommand::Start { id_or_key } => {
            let item = store.update_work_item_status(
                &id_or_key,
                WorkItemStatus::InProgress,
                "cli",
                None,
                unix_now(),
            )?;
            emit(&item, mode, |i| println!("Started {}", i.key))
        }
        WorkCommand::Done { id_or_key } => {
            let item = store.update_work_item_status(
                &id_or_key,
                WorkItemStatus::Done,
                "cli",
                None,
                unix_now(),
            )?;
            emit(&item, mode, |i| println!("Completed {}", i.key))
        }
    }
}
