use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use aikya_adapters::{
    adapter_for, detect_toolchains, discover_all_tasks, runway_session_name, session_name_for,
    CapabilityDetector, CliGitAdapter, CliNeovimAdapter, CliTmuxAdapter, EditorOpenRequest,
    GitAdapter, NeovimAdapter, ProcessRunner, RuntimeRoot, StdProcessRunner, TmuxAdapter,
    ToolchainAction,
};
use aikya_domain::{
    all_builtin_templates, builtin_template, topological_order, Approval, ApprovalDecision,
    ApprovalTargetType, Deliverable, DeliverableStatus, DependencyKind, GateContext,
    LifecycleEngine, LifecycleTemplate, Manifest, Milestone, MilestoneStatus, Priority,
    ToolchainKind, WorkItem, WorkItemDependency, WorkItemKind, WorkItemStatus, WorkflowExecution,
};
use aikya_store::{
    import_jsonl_into_store, unix_now, GlobalRegistry, JsonlExporter, MarkdownExporter,
    ProjectExporter, ProjectStore, RegisteredProject, SCHEMA_VERSION,
};
use clap::CommandFactory;
use clap_complete::{generate, shells};
use serde::Serialize;

use crate::cli::*;
use crate::error::CliError;
use crate::output::{print_json, OutputMode};

const MANIFEST_FILENAME: &str = ".aikya.toml";
const DB_FILENAME: &str = ".aikya.db";

pub fn dispatch(cli: Cli) -> Result<(), CliError> {
    let mode = if cli.json {
        OutputMode::Json
    } else if cli.tsv {
        OutputMode::Tsv
    } else if cli.quiet {
        OutputMode::Quiet
    } else {
        OutputMode::Human
    };

    match cli.command {
        Commands::Init(args) => handle_init(args, cli.project.as_deref(), mode),
        Commands::Project(args) => handle_project(args, cli.project.as_deref(), mode),
        Commands::Lifecycle(args) => handle_lifecycle(args, cli.project.as_deref(), mode),
        Commands::Template(args) => handle_template(args, mode),
        Commands::Requirement(args) => {
            handle_simple_work_item(args, WorkItemKind::Requirement, cli.project.as_deref(), mode)
        }
        Commands::Issue(args) => handle_issue(args, cli.project.as_deref(), mode),
        Commands::Task(args) => handle_task(args, cli.project.as_deref(), mode),
        Commands::Milestone(args) => handle_milestone(args, cli.project.as_deref(), mode),
        Commands::Deliverable(args) => handle_deliverable(args, cli.project.as_deref(), mode),
        Commands::Approval(args) => handle_approval(args, cli.project.as_deref(), mode),
        Commands::Work(args) => handle_work(args, cli.project.as_deref(), mode),
        Commands::Run(args) => handle_run(args, cli.project.as_deref(), mode),
        Commands::Workspace(args) => handle_workspace(args, cli.project.as_deref(), cli.yes, mode),
        Commands::Editor(args) => handle_editor(args, mode),
        Commands::Dashboard => handle_dashboard(cli.project.as_deref(), mode),
        Commands::Export(args) => handle_export(args, cli.project.as_deref(), mode),
        Commands::Import(args) => handle_import(args, cli.project.as_deref(), mode),
        Commands::Backup(args) => handle_backup(args, cli.project.as_deref(), mode),
        Commands::Doc(args) => handle_doc(args, cli.project.as_deref(), mode),
        Commands::Doctor => handle_doctor(cli.project.as_deref(), mode),
        Commands::Config(args) => {
            handle_config(args, cli.project.as_deref(), cli.config.as_deref(), mode)
        }
        Commands::Theme(args) => handle_theme(args, mode),
        Commands::Keybindings(args) => handle_keybindings(args, cli.project.as_deref(), mode),
        Commands::Completion(args) => {
            let mut cmd = Cli::command();
            match args.shell {
                CompletionShell::Fish => generate(shells::Fish, &mut cmd, "aikya", &mut io::stdout()),
                CompletionShell::Bash => generate(shells::Bash, &mut cmd, "aikya", &mut io::stdout()),
            }
            Ok(())
        }
        Commands::Version => handle_version(mode),
    }
}

fn resolve_project_root(explicit: Option<&Path>) -> Result<PathBuf, CliError> {
    if let Some(p) = explicit {
        return fs::canonicalize(p).map_err(Into::into);
    }
    let cwd = std::env::current_dir()?;
    let mut cur = cwd.as_path();
    loop {
        if cur.join(MANIFEST_FILENAME).is_file() || cur.join(DB_FILENAME).is_file() {
            return Ok(cur.to_path_buf());
        }
        match cur.parent() {
            Some(parent) => cur = parent,
            None => return Ok(cwd),
        }
    }
}

fn open_project_store(explicit: Option<&Path>) -> Result<(PathBuf, ProjectStore), CliError> {
    let root = resolve_project_root(explicit)?;
    let db_path = root.join(DB_FILENAME);
    if !db_path.is_file() {
        return Err(CliError::NotFound(format!(
            "project database not found at {}; run `aikya init` first",
            db_path.display()
        )));
    }
    let store = ProjectStore::open(&db_path)?;
    Ok((root, store))
}

fn load_manifest_for_root(root: &Path, config_override: Option<&Path>) -> Result<Manifest, CliError> {
    let path = config_override
        .map(Path::to_path_buf)
        .unwrap_or_else(|| root.join(MANIFEST_FILENAME));
    if !path.is_file() {
        return Err(CliError::NotFound(format!(
            "project manifest not found at {}",
            path.display()
        )));
    }
    let content = fs::read_to_string(&path)?;
    Manifest::from_toml_str(&content).map_err(Into::into)
}

fn sanitize_slug(raw: &str) -> String {
    let slug: String = raw
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c.to_ascii_lowercase()
            } else {
                '-'
            }
        })
        .collect();
    if slug.is_empty() {
        "project".to_string()
    } else {
        slug
    }
}

fn handle_init(args: InitArgs, project_opt: Option<&Path>, mode: OutputMode) -> Result<(), CliError> {
    let target = args
        .path
        .or_else(|| project_opt.map(Path::to_path_buf))
        .unwrap_or_else(|| PathBuf::from("."));
    fs::create_dir_all(&target)?;
    let root = fs::canonicalize(&target)?;

    let dir_name = root
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("project");
    let name = args.name.unwrap_or_else(|| dir_name.to_string());
    let slug = args.slug.unwrap_or_else(|| sanitize_slug(&name));
    let detected = detect_toolchains(&root);
    let primary = match args.toolchain {
        Some(tc) => Some(ToolchainKind::parse(&tc)?),
        None => detected.first().copied(),
    };

    let now = unix_now();
    let project_id = format!("proj-{slug}-{now}");
    let manifest_path = root.join(MANIFEST_FILENAME);
    let manifest = if manifest_path.is_file() {
        load_manifest_for_root(&root, None)?
    } else {
        let m = Manifest::new(project_id, &slug, &name, &args.template, primary)?;
        fs::write(&manifest_path, m.to_toml_string()?)?;
        m
    };

    let db_path = root.join(DB_FILENAME);
    let mut store = ProjectStore::open(&db_path)?;
    let state = match store.project_state() {
        Ok(existing) => existing,
        Err(_) => store.init_project(&manifest, &root.to_string_lossy(), "cli", now)?,
    };

    if let Ok(mut reg) = GlobalRegistry::open_default() {
        let _ = reg.upsert(&RegisteredProject {
            project_id: state.project_id.clone(),
            slug: state.slug.clone(),
            name: state.name.clone(),
            root_path: root.to_string_lossy().into_owned(),
            manifest_path: manifest_path.to_string_lossy().into_owned(),
            db_path: db_path.to_string_lossy().into_owned(),
            template_id: state.template_id.clone(),
            template_version: state.template_version,
            current_phase: state.current_phase.clone(),
            last_opened_at: now,
            updated_at: now,
        });
    }

    #[derive(Serialize)]
    struct InitResult {
        project_id: String,
        slug: String,
        root: String,
        template: String,
        current_phase: String,
    }
    let res = InitResult {
        project_id: state.project_id,
        slug: state.slug,
        root: root.to_string_lossy().into_owned(),
        template: state.template_id,
        current_phase: state.current_phase,
    };
    emit(&res, mode, |r| {
        println!(
            "Initialized {} ({}) at {} [template={}, phase={}]",
            r.slug, r.project_id, r.root, r.template, r.current_phase
        );
    })
}

fn handle_project(args: ProjectArgs, project_opt: Option<&Path>, mode: OutputMode) -> Result<(), CliError> {
    match args.command {
        ProjectCommand::Resolve { path } => {
            let target = path
                .or_else(|| project_opt.map(Path::to_path_buf))
                .unwrap_or_else(|| PathBuf::from("."));
            let canon = fs::canonicalize(&target).map_err(|_| {
                CliError::NotFound(format!("path does not exist: {}", target.display()))
            })?;
            let runner = StdProcessRunner;
            let git = CliGitAdapter::new(&runner);
            let wt = git.resolve_worktree(&canon).ok();
            let resolved_root = wt
                .as_ref()
                .map(|w| w.top_level.clone())
                .unwrap_or_else(|| canon.clone());
            let toolchains = detect_toolchains(&resolved_root);

            #[derive(Serialize)]
            struct ResolveResult {
                input_path: String,
                root: String,
                is_git: bool,
                is_linked_worktree: bool,
                branch: Option<String>,
                toolchains: Vec<ToolchainKind>,
                session_name: String,
            }
            let res = ResolveResult {
                input_path: canon.to_string_lossy().into_owned(),
                root: resolved_root.to_string_lossy().into_owned(),
                is_git: wt.is_some(),
                is_linked_worktree: wt.as_ref().is_some_and(|w| w.is_linked_worktree),
                branch: wt.and_then(|w| w.branch),
                toolchains,
                session_name: session_name_for(&resolved_root),
            };
            emit(&res, mode, |r| {
                println!("root={}\tsession={}\tbranch={}", r.root, r.session_name, r.branch.as_deref().unwrap_or("-"));
            })
        }
        ProjectCommand::List => {
            let reg = GlobalRegistry::open_default()?;
            let entries = reg.list()?;
            emit(&entries, mode, |list| {
                for p in list {
                    println!("{}\t{}\t{}\t{}", p.slug, p.current_phase, p.template_id, p.root_path);
                }
            })
        }
        ProjectCommand::Info => {
            let (_, store) = open_project_store(project_opt)?;
            let state = store.project_state()?;
            emit(&state, mode, |s| {
                println!("{} ({}) phase={} template={} v{}", s.name, s.slug, s.current_phase, s.template_id, s.template_version);
            })
        }
        ProjectCommand::Register => {
            let (root, store) = open_project_store(project_opt)?;
            let state = store.project_state()?;
            let now = unix_now();
            let entry = RegisteredProject {
                project_id: state.project_id,
                slug: state.slug,
                name: state.name,
                root_path: root.to_string_lossy().into_owned(),
                manifest_path: root.join(MANIFEST_FILENAME).to_string_lossy().into_owned(),
                db_path: root.join(DB_FILENAME).to_string_lossy().into_owned(),
                template_id: state.template_id,
                template_version: state.template_version,
                current_phase: state.current_phase,
                last_opened_at: now,
                updated_at: now,
            };
            let mut reg = GlobalRegistry::open_default()?;
            reg.upsert(&entry)?;
            emit(&entry, mode, |e| println!("Registered {} ({})", e.slug, e.root_path))
        }
        ProjectCommand::Remove { id_or_slug } => {
            let mut reg = GlobalRegistry::open_default()?;
            let removed = reg.remove_by_id_or_slug(&id_or_slug)?;
            emit(&removed, mode, |n| println!("Removed {n} entries"))
        }
    }
}

fn handle_lifecycle(args: LifecycleArgs, project_opt: Option<&Path>, mode: OutputMode) -> Result<(), CliError> {
    let (_, mut store) = open_project_store(project_opt)?;
    let state = store.project_state()?;
    let tpl = builtin_template(&state.template_id)?;

    match args.command {
        LifecycleCommand::Status => {
            let available: Vec<_> = LifecycleEngine::available_transitions(&tpl, &state.current_phase)?
                .into_iter()
                .map(|t| t.id.clone())
                .collect();
            #[derive(Serialize)]
            struct StatusOut {
                current_phase: String,
                template: String,
                available_transitions: Vec<String>,
            }
            let out = StatusOut {
                current_phase: state.current_phase,
                template: tpl.id,
                available_transitions: available,
            };
            emit(&out, mode, |o| {
                println!("phase={} template={} transitions={}", o.current_phase, o.template, o.available_transitions.join(","));
            })
        }
        LifecycleCommand::Phases => emit(&tpl.phases, mode, |phases| {
            for p in phases {
                println!("{}\t{}\t{}\tterminal={}", p.order, p.id, p.name, p.terminal);
            }
        }),
        LifecycleCommand::Check { transition_id } => {
            let items = store.list_work_items(None, None)?;
            let deliverables = store.list_deliverables(None)?;
            let approvals = store.list_approvals()?;
            let workflows = store.list_workflow_executions()?;
            let ctx = GateContext {
                work_items: &items,
                deliverables: &deliverables,
                approvals: &approvals,
                workflows: &workflows,
            };
            let eval = LifecycleEngine::evaluate_transition(&tpl, &state, &transition_id, &ctx)?;
            emit(&eval, mode, |e| {
                println!("transition={} allowed={} reasons={}", e.transition_id, e.allowed, e.blocking_reasons.join("; "));
            })
        }
        LifecycleCommand::Advance {
            transition_id,
            actor,
            rationale,
        } => {
            let now = unix_now();
            let entry = store.transition_lifecycle(
                &tpl,
                &transition_id,
                &format!("lh-{now}"),
                &actor,
                &rationale,
                now,
            )?;
            emit(&entry, mode, |e| {
                println!("Transitioned {} -> {} ({})", e.from_phase, e.to_phase, e.transition_id);
            })
        }
        LifecycleCommand::History => {
            let hist = store.list_lifecycle_history()?;
            emit(&hist, mode, |list| {
                for h in list {
                    println!("{}\t{}\t{} -> {}\t{}", h.created_at, h.transition_id, h.from_phase, h.to_phase, h.actor);
                }
            })
        }
    }
}

fn handle_template(args: TemplateArgs, mode: OutputMode) -> Result<(), CliError> {
    match args.command {
        TemplateCommand::List => {
            let list = all_builtin_templates()?;
            #[derive(Serialize)]
            struct TplSummary {
                id: String,
                version: u32,
                phases: usize,
                transitions: usize,
                description: String,
            }
            let summaries: Vec<TplSummary> = list
                .into_iter()
                .map(|t| TplSummary {
                    id: t.id,
                    version: t.version,
                    phases: t.phases.len(),
                    transitions: t.transitions.len(),
                    description: t.description,
                })
                .collect();
            emit(&summaries, mode, |rows| {
                for r in rows {
                    println!("{}\tv{}\t{} phases\t{}", r.id, r.version, r.phases, r.description);
                }
            })
        }
        TemplateCommand::Show { id } => {
            let tpl = builtin_template(&id)?;
            emit(&tpl, mode, |t| {
                println!("{} v{} ({} phases, initial={})", t.id, t.version, t.phases.len(), t.initial_phase);
                for p in &t.phases {
                    println!("  {}. {} ({})", p.order, p.id, p.name);
                }
            })
        }
        TemplateCommand::Validate { path } => {
            let raw = fs::read_to_string(&path)?;
            let tpl = LifecycleTemplate::from_toml_str(&raw)?;
            emit(&tpl.id, mode, |id| println!("Template `{id}` is valid."))
        }
    }
}

fn handle_simple_work_item(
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
            let updated = store.update_work_item_status(&id_or_key, next, "cli", None, unix_now())?;
            emit(&updated, mode, |i| println!("Updated {} -> {}", i.key, i.status))
        }
    }
}

fn handle_issue(args: IssueArgs, project_opt: Option<&Path>, mode: OutputMode) -> Result<(), CliError> {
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
            emit(&item, mode, |i| println!("{}\t{}\t{}\t{}", i.key, i.kind, i.status, i.title))
        }
        IssueCommand::Status { id_or_key, status } => {
            let next = WorkItemStatus::parse(&status)?;
            let updated = store.update_work_item_status(&id_or_key, next, "cli", None, unix_now())?;
            emit(&updated, mode, |i| println!("Updated {} -> {}", i.key, i.status))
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
            emit(&dep, mode, |_| println!("Added dependency {blocker} -> {blocked}"))
        }
    }
}

fn handle_task(args: TaskArgs, project_opt: Option<&Path>, mode: OutputMode) -> Result<(), CliError> {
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
            let updated = store.update_work_item_status(&id_or_key, next, "cli", None, unix_now())?;
            emit(&updated, mode, |i| println!("Updated {} -> {}", i.key, i.status))
        }
    }
}

fn handle_milestone(args: MilestoneArgs, project_opt: Option<&Path>, mode: OutputMode) -> Result<(), CliError> {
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

fn handle_deliverable(args: DeliverableArgs, project_opt: Option<&Path>, mode: OutputMode) -> Result<(), CliError> {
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
        DeliverableCommand::Submit { id_or_key, evidence } => {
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
        DeliverableCommand::Accept { id_or_key, evidence } => {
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
        DeliverableCommand::Reject { id_or_key, rationale } => {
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

fn handle_approval(args: ApprovalArgs, project_opt: Option<&Path>, mode: OutputMode) -> Result<(), CliError> {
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
            emit(&app, mode, |a| println!("Recorded approval {} ({})", a.id, a.decision))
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
                    println!("{}\t{}\t{}\t{}", e.occurred_at, e.action, e.entity_type, e.entity_id);
                }
            })
        }
    }
}

fn handle_work(args: WorkArgs, project_opt: Option<&Path>, mode: OutputMode) -> Result<(), CliError> {
    let (_, mut store) = open_project_store(project_opt)?;
    match args.command {
        WorkCommand::Queue => {
            let items = store.list_work_items(None, None)?;
            let deps = store.list_dependencies()?;
            let ids: Vec<String> = items.iter().map(|i| i.id.clone()).collect();
            let order = topological_order(&ids, &deps)?;
            let ordered: Vec<WorkItem> = order
                .into_iter()
                .filter_map(|id| items.iter().find(|i| i.id == id && !i.status.is_closed()).cloned())
                .collect();
            emit(&ordered, mode, |rows| {
                for i in rows {
                    println!("{}\t{}\t{}\t{}", i.key, i.kind, i.status, i.title);
                }
            })
        }
        WorkCommand::Start { id_or_key } => {
            let item = store.update_work_item_status(&id_or_key, WorkItemStatus::InProgress, "cli", None, unix_now())?;
            emit(&item, mode, |i| println!("Started {}", i.key))
        }
        WorkCommand::Done { id_or_key } => {
            let item = store.update_work_item_status(&id_or_key, WorkItemStatus::Done, "cli", None, unix_now())?;
            emit(&item, mode, |i| println!("Completed {}", i.key))
        }
    }
}

fn handle_run(args: RunArgs, project_opt: Option<&Path>, mode: OutputMode) -> Result<(), CliError> {
    let root = resolve_project_root(project_opt)?;
    match args.command {
        RunCommand::Exec {
            action,
            toolchain,
            target,
            dry_run,
            extra_args,
        } => {
            let tc = match toolchain {
                Some(t) => ToolchainKind::parse(&t)?,
                None => detect_toolchains(&root)
                    .into_iter()
                    .next()
                    .ok_or_else(|| CliError::NotFound("no language toolchain detected".to_string()))?,
            };
            let act = match action.trim().to_ascii_lowercase().as_str() {
                "build" => ToolchainAction::Build,
                "test" => ToolchainAction::Test,
                "check" => ToolchainAction::Check,
                "lint" => ToolchainAction::Lint,
                "format" | "fmt" => ToolchainAction::Format,
                "run" => ToolchainAction::Run,
                "doc" => ToolchainAction::Doc,
                other => return Err(CliError::InvalidArgs(format!("unknown action `{other}`"))),
            };
            let adapter = adapter_for(tc)?;
            let spec = adapter.build_command(&root, act, target.as_deref(), &extra_args)?;
            let argv = spec.argv_strings();
            if dry_run {
                return emit(&argv, mode, |a| println!("dry-run: {}", a.join(" ")));
            }

            let runner = StdProcessRunner;
            let started = unix_now();
            let out = runner.run(&spec)?;
            let finished = unix_now();
            let status = if out.success() {
                aikya_domain::ExecutionStatus::Succeeded
            } else {
                aikya_domain::ExecutionStatus::Failed
            };
            let exec = WorkflowExecution {
                id: format!("wf-{started}"),
                workflow_kind: act.as_workflow_kind(),
                toolchain: tc,
                command_argv: argv,
                cwd: root.to_string_lossy().into_owned(),
                status,
                exit_code: out.exit_code,
                duration_ms: Some(out.duration.as_millis() as u64),
                phase_id: None,
                work_item_id: None,
                output_excerpt: out.stdout_lossy().chars().take(512).collect(),
                started_at: started,
                finished_at: Some(finished),
            };
            if let Ok((_, mut store)) = open_project_store(Some(&root)) {
                let _ = store.record_workflow_execution(&exec, "cli");
            }
            emit(&exec, mode, |e| {
                println!("workflow={} status={} exit_code={:?}", e.id, e.status, e.exit_code);
            })
        }
        RunCommand::History => {
            let (_, store) = open_project_store(Some(&root))?;
            let rows = store.list_workflow_executions()?;
            emit(&rows, mode, |list| {
                for w in list {
                    println!("{}\t{}\t{}\t{:?}", w.id, w.toolchain, w.status, w.exit_code);
                }
            })
        }
    }
}

fn handle_workspace(
    args: WorkspaceArgs,
    project_opt: Option<&Path>,
    yes: bool,
    mode: OutputMode,
) -> Result<(), CliError> {
    let runner = StdProcessRunner;
    let tmux = CliTmuxAdapter::new(&runner);
    match args.command {
        WorkspaceCommand::Open { path, dry_run } => {
            let target = path
                .or_else(|| project_opt.map(Path::to_path_buf))
                .unwrap_or_else(|| PathBuf::from("."));
            let canon = fs::canonicalize(&target)?;
            let name = session_name_for(&canon);
            if !dry_run && !tmux.has_session(&name)? {
                tmux.create_session(&name, &canon)?;
            }
            #[derive(Serialize)]
            struct WsOpen {
                session_name: String,
                root: String,
                dry_run: bool,
            }
            let out = WsOpen {
                session_name: name,
                root: canon.to_string_lossy().into_owned(),
                dry_run,
            };
            emit(&out, mode, |o| println!("session={} root={}", o.session_name, o.root))
        }
        WorkspaceCommand::List => {
            let sessions = tmux.list_sessions()?;
            emit(&sessions, mode, |rows| {
                for s in rows {
                    println!("{}\t{}\t{}", s.id, s.name, s.path.display());
                }
            })
        }
        WorkspaceCommand::Detect { path } => {
            let root = resolve_project_root(path.as_deref().or(project_opt))?;
            let detected = detect_toolchains(&root);
            let layout = detected
                .first()
                .map(|t| t.as_str())
                .unwrap_or("general")
                .to_string();
            emit(&layout, mode, |l| println!("{l}"))
        }
        WorkspaceCommand::Close { session } => {
            if !yes {
                return Err(CliError::PolicyRefusal(
                    "pass --yes to confirm closing a Tmux session".to_string(),
                ));
            }
            tmux.kill_session(&session)?;
            emit(&session, mode, |s| println!("Closed session {s}"))
        }
    }
}

fn handle_editor(args: EditorArgs, mode: OutputMode) -> Result<(), CliError> {
    match args.command {
        EditorCommand::Open {
            pane,
            line,
            column,
            create,
            dry_run,
            files,
        } => {
            let req = EditorOpenRequest {
                files: files.clone(),
                line,
                column,
                create_if_missing: create,
                origin_pane: pane,
                session_name: None,
            };
            if dry_run {
                #[derive(Serialize)]
                struct Plan {
                    files: usize,
                    create: bool,
                }
                return emit(
                    &Plan {
                        files: req.files.len(),
                        create: req.create_if_missing,
                    },
                    mode,
                    |p| println!("dry-run: files={} create={}", p.files, p.create),
                );
            }
            let runner = StdProcessRunner;
            let nvim = CliNeovimAdapter::new(&runner);
            let res = nvim.open_files(None, &req)?;
            emit(&res, mode, |r| println!("mode={} files={}", r.mode, r.files_opened))
        }
        EditorCommand::Status => {
            let home = std::env::var_os("HOME").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("/tmp"));
            let xdg = std::env::var_os("XDG_RUNTIME_DIR").map(PathBuf::from);
            let uid = current_uid();
            let root = RuntimeRoot::resolve(uid, xdg.as_deref(), None);
            #[derive(Serialize)]
            struct EditorStatus {
                runtime_root: String,
                runway_session: String,
            }
            let status = EditorStatus {
                runtime_root: root.path.to_string_lossy().into_owned(),
                runway_session: runway_session_name(&home),
            };
            emit(&status, mode, |s| {
                println!("runtime_root={} runway={}", s.runtime_root, s.runway_session);
            })
        }
    }
}

fn handle_dashboard(project_opt: Option<&Path>, mode: OutputMode) -> Result<(), CliError> {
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

fn handle_export(args: ExportArgs, project_opt: Option<&Path>, mode: OutputMode) -> Result<(), CliError> {
    let (root, store) = open_project_store(project_opt)?;
    let content = match args.format {
        ExportFormatArg::Jsonl => JsonlExporter.export_string(&store)?,
        ExportFormatArg::Markdown => MarkdownExporter.export_string(&store)?,
    };
    if let Some(out_path) = args.output {
        let dest = if out_path.is_absolute() {
            out_path
        } else {
            root.join(out_path)
        };
        if let Some(parent) = dest.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::write(&dest, &content)?;
        emit(&dest.to_string_lossy().into_owned(), mode, |p| {
            println!("Exported to {p}");
        })
    } else if mode == OutputMode::Json {
        print_json(&content)
    } else {
        print!("{content}");
        Ok(())
    }
}

fn handle_import(args: ImportArgs, project_opt: Option<&Path>, mode: OutputMode) -> Result<(), CliError> {
    let (_, mut store) = open_project_store(project_opt)?;
    let input = fs::read_to_string(&args.input)?;
    let count = import_jsonl_into_store(&mut store, &input, "cli")?;
    emit(&count, mode, |n| println!("Imported {n} records"))
}

fn handle_backup(args: BackupArgs, project_opt: Option<&Path>, mode: OutputMode) -> Result<(), CliError> {
    let (_, store) = open_project_store(project_opt)?;
    match args.command {
        BackupCommand::Create { output } => {
            let receipt = store.backup_to(&output)?;
            emit(&receipt, mode, |r| {
                println!("Backed up {} bytes to {}", r.bytes, r.destination.display());
            })
        }
        BackupCommand::Verify => {
            let report = store.integrity_check()?;
            if !report.integrity_ok || report.foreign_key_violations > 0 {
                return Err(CliError::PolicyRefusal(format!(
                    "database integrity check failed: {:?}",
                    report.messages
                )));
            }
            emit(&report, mode, |r| {
                println!("integrity_ok={} fk_violations={}", r.integrity_ok, r.foreign_key_violations);
            })
        }
    }
}

fn handle_doc(args: DocArgs, project_opt: Option<&Path>, mode: OutputMode) -> Result<(), CliError> {
    let (root, store) = open_project_store(project_opt)?;
    let manifest = load_manifest_for_root(&root, None)?;
    match args.command {
        DocCommand::Render { output_dir } => {
            let dir = output_dir.unwrap_or_else(|| root.join(&manifest.export.docs_dir));
            fs::create_dir_all(&dir)?;
            let summary = MarkdownExporter.export_string(&store)?;
            let out_file = dir.join("PROJECT.md");
            fs::write(&out_file, summary)?;
            emit(&out_file.to_string_lossy().into_owned(), mode, |p| {
                println!("Rendered {p}");
            })
        }
    }
}

fn handle_doctor(project_opt: Option<&Path>, mode: OutputMode) -> Result<(), CliError> {
    let runner = StdProcessRunner;
    let detector = CapabilityDetector::new(&runner);
    let capabilities = detector.probe_all();
    let root = resolve_project_root(project_opt)?;
    let db_integrity = open_project_store(Some(&root))
        .ok()
        .and_then(|(_, store)| store.integrity_check().ok());

    #[derive(Serialize)]
    struct DoctorReport {
        root: String,
        capabilities: Vec<aikya_adapters::ToolCapability>,
        db_integrity: Option<aikya_store::IntegrityReport>,
    }
    let report = DoctorReport {
        root: root.to_string_lossy().into_owned(),
        capabilities,
        db_integrity,
    };
    emit(&report, mode, |r| {
        println!("AIKYA doctor ({})", r.root);
        for cap in &r.capabilities {
            println!(
                "  {:<12} {:<18} {}",
                cap.name,
                cap.role,
                if cap.available {
                    cap.version.as_deref().unwrap_or("present")
                } else {
                    "missing"
                }
            );
        }
    })
}

fn handle_config(
    args: ConfigArgs,
    project_opt: Option<&Path>,
    config_opt: Option<&Path>,
    mode: OutputMode,
) -> Result<(), CliError> {
    let root = resolve_project_root(project_opt)?;
    let path = config_opt
        .map(Path::to_path_buf)
        .unwrap_or_else(|| root.join(MANIFEST_FILENAME));
    match args.command {
        ConfigCommand::Path => emit(&path.to_string_lossy().into_owned(), mode, |p| println!("{p}")),
        ConfigCommand::Validate => {
            let m = load_manifest_for_root(&root, config_opt)?;
            emit(&m.project.slug, mode, |s| println!("Manifest `{s}` is valid."))
        }
        ConfigCommand::Show => {
            let m = load_manifest_for_root(&root, config_opt)?;
            emit(&m, mode, |manifest| {
                if let Ok(text) = manifest.to_toml_string() {
                    print!("{text}");
                }
            })
        }
    }
}

fn handle_theme(args: ThemeArgs, mode: OutputMode) -> Result<(), CliError> {
    let state_path = theme_state_file();
    match args.command {
        ThemeCommand::Get => {
            let current = fs::read_to_string(&state_path)
                .map(|s| s.trim().to_string())
                .unwrap_or_else(|_| "dark".to_string());
            emit(&current, mode, |v| println!("{v}"))
        }
        ThemeCommand::Set { variant } => {
            if variant != "dark" && variant != "light" {
                return Err(CliError::InvalidArgs(format!(
                    "theme variant must be `dark` or `light`, got `{variant}`"
                )));
            }
            if let Some(parent) = state_path.parent() {
                fs::create_dir_all(parent)?;
            }
            fs::write(&state_path, format!("{variant}\n"))?;
            emit(&variant, mode, |v| println!("Theme set to {v}"))
        }
    }
}

fn theme_state_file() -> PathBuf {
    if let Ok(state) = std::env::var("XDG_STATE_HOME") {
        if !state.trim().is_empty() {
            return PathBuf::from(state).join("aikya").join("theme-variant");
        }
    }
    let home = std::env::var_os("HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("/tmp"));
    home.join(".local/state/aikya/theme-variant")
}

fn handle_keybindings(
    args: KeybindingsArgs,
    project_opt: Option<&Path>,
    mode: OutputMode,
) -> Result<(), CliError> {
    let root = resolve_project_root(project_opt)?;
    let reg_path = root.join("registry").join("keybinds.toml");
    let exists = reg_path.is_file();
    match args.command {
        KeybindingsCommand::Show | KeybindingsCommand::Check => {
            #[derive(Serialize)]
            struct KbInfo {
                registry_path: String,
                present: bool,
            }
            let info = KbInfo {
                registry_path: reg_path.to_string_lossy().into_owned(),
                present: exists,
            };
            emit(&info, mode, |i| println!("{} (present={})", i.registry_path, i.present))
        }
        KeybindingsCommand::List => {
            let layers = ["kitty", "tmux", "fish", "fzf", "television", "neovim", "superfile"];
            emit(&layers, mode, |ls| {
                for l in ls {
                    println!("{l}");
                }
            })
        }
    }
}

fn handle_version(mode: OutputMode) -> Result<(), CliError> {
    #[derive(Serialize)]
    struct VersionInfo {
        version: &'static str,
        manifest_schema_version: u32,
        db_schema_version: i64,
        builtin_templates: &'static [&'static str],
    }
    let info = VersionInfo {
        version: env!("CARGO_PKG_VERSION"),
        manifest_schema_version: aikya_domain::MANIFEST_SCHEMA_VERSION,
        db_schema_version: SCHEMA_VERSION,
        builtin_templates: aikya_domain::BUILTIN_TEMPLATE_IDS,
    };
    emit(&info, mode, |v| {
        println!(
            "aikya {} (manifest v{}, db v{}, templates: {})",
            v.version,
            v.manifest_schema_version,
            v.db_schema_version,
            v.builtin_templates.join(", ")
        );
    })
}

fn current_uid() -> u32 {
    if let Ok(status) = fs::read_to_string("/proc/self/status") {
        for line in status.lines() {
            if let Some(rest) = line.strip_prefix("Uid:") {
                if let Some(uid_str) = rest.split_whitespace().next() {
                    if let Ok(uid) = uid_str.parse::<u32>() {
                        return uid;
                    }
                }
            }
        }
    }
    0
}

fn emit<T: Serialize, F: FnOnce(&T)>(value: &T, mode: OutputMode, human: F) -> Result<(), CliError> {
    match mode {
        OutputMode::Json => print_json(value),
        OutputMode::Quiet => Ok(()),
        OutputMode::Human | OutputMode::Tsv => {
            human(value);
            Ok(())
        }
    }
}
