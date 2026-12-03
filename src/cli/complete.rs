use std::{collections::HashMap, ffi};

use crate::{
    cli::opts::MainOpts,
    data::project_id::ProjectId,
    httpclient::{
        Client,
        data::{
            ProjectDetails, ResourceClass, ResourcePool, SessionLauncher, SessionMode,
            SessionStartResponse,
        },
    },
};

use clap::{Parser, builder::StyledStr, error::Error as ClapError};
use clap_complete::CompletionCandidate;

use super::opts::CommonOpts;

// Helper function to create completion-candidate functions that are
// async and use the client and common options for their
// implementation.
fn make_sync_completer<F, Fut>(current: &ffi::OsStr, func: F) -> Vec<CompletionCandidate>
where
    F: Fn(Client, CommonOpts) -> Fut + Clone + Send + 'static,
    Fut: Future<Output = Vec<CompletionCandidate>> + Send + 'static,
{
    let Some(_current) = current.to_str() else {
        return vec![];
    };

    let Ok(opts) = parse_common_opts() else {
        eprintln!("Completions failed: Error parsing common options");
        return vec![];
    };

    let Ok(client) = opts.create_client(None) else {
        eprintln!("Completions failed: Error creating http renku client");
        return vec![];
    };

    tokio::task::block_in_place(move || {
        tokio::runtime::Handle::current().block_on(func(client, opts))
    })
}

/// Parses the part of the arguments that make up CommonOpts.
///
/// This is so code completions have access to global options
/// like project scope or verbosity
fn parse_common_opts() -> Result<CommonOpts, ClapError> {
    // this is a bit nasty, due to lack of a better option:
    // We try to parse the command, slowly cutting off pieces from
    // the right side and appending the `version` command until
    // it parses successfully
    let args: Vec<_> = std::env::args().skip(2).collect();
    for i in (1..=args.len()).rev() {
        let version = "version".to_string();
        let it = args[0..i].iter().chain(std::iter::once(&version));
        if let Ok(parsed) = MainOpts::try_parse_from(it) {
            return Ok(parsed.common_opts);
        }
    }
    // if we could not parse, just parse the whole thing again so
    // there is a proper error output
    MainOpts::try_parse_from(args).map(|e| e.common_opts)
}

fn make_launcher_completion_candidate(
    launcher: &SessionLauncher,
    project: &str,
) -> CompletionCandidate {
    let mut help = StyledStr::new();
    help.push_str(&launcher.name);
    help.push_str(" - ");
    help.push_str(project);
    CompletionCandidate::new(launcher.id.clone()).help(Some(help))
}

async fn make_job_name_completion_candidate(
    client: &Client,
    session: &SessionStartResponse,
) -> CompletionCandidate {
    let mut help = StyledStr::new();
    let cc = CompletionCandidate::new(session.name.clone());

    if let Ok(Some(launcher)) = client.get_launcher(&session.launcher_id).await {
        help.push_str(&launcher.name);
        help.push_str("/");
        help.push_str(session.status.state.to_str());
    } else {
        help.push_str(&session.launcher_id);
        help.push_str("/");
        help.push_str(session.status.state.to_str());
        eprintln!("Cannot get launcher for {}", session.launcher_id);
    }

    let Ok(Some(project)) = client.get_project_by_id(&session.project_id).await else {
        eprintln!("Cannot get project details for: {}", session.project_id);
        return cc.help(Some(help));
    };

    help.push_str(" - ");
    help.push_str(&project.name);

    cc.help(Some(help))
}

async fn resolve_project(client: &Client, id: ProjectId) -> Option<ProjectDetails> {
    match client.get_project(&id).await {
        Ok(Some(p)) => Some(p),
        Ok(None) => {
            eprintln!("Project context not found: {}", id);
            None
        }
        Err(msg) => {
            eprintln!("Error getting project for id '{}': {}", id, msg);
            None
        }
    }
}

async fn resolve_project_id(client: &Client, id: ProjectId) -> Option<String> {
    resolve_project(client, id).await.map(|p| p.id)
}

/// Complete a job session launcher id
pub fn complete_job_launcher_id(current: &ffi::OsStr) -> Vec<CompletionCandidate> {
    make_sync_completer(current, async |client, opts| {
        complete_launcher_id(client, opts, SessionMode::NonInteractive).await
    })
}

/// Complete a interactive session launcher id
pub fn complete_session_launcher_id(current: &ffi::OsStr) -> Vec<CompletionCandidate> {
    make_sync_completer(current, async |client, opts| {
        complete_launcher_id(client, opts, SessionMode::Interactive).await
    })
}

/// Maximum number of the user's projects fetched to label launcher
/// completions.
const MAX_COMPLETION_PROJECTS: u16 = 500;

async fn complete_launcher_id(
    client: Client,
    opts: CommonOpts,
    mode: SessionMode,
) -> Vec<CompletionCandidate> {
    let project_ctx = opts.get_project_context().ok().flatten();
    let result: Vec<CompletionCandidate> = match project_ctx {
        Some(id) => {
            let Some(project) = resolve_project(&client, id).await else {
                return vec![];
            };
            let launchers = match client.list_project_launchers(&project.id).await {
                Err(msg) => {
                    eprintln!(
                        "Completions failed: Error getting list of launchers: {}",
                        msg
                    );
                    return vec![];
                }
                Ok(res) => res,
            };
            launchers
                .0
                .iter()
                .filter(|e| e.launcher_type == mode)
                .map(|e| make_launcher_completion_candidate(e, &project.name))
                .collect()
        }
        None => complete_all_launchers(&client, mode).await,
    };
    if result.is_empty() {
        eprintln!("No {} launchers found.", mode);
    }
    result
}

/// Completes launchers when no project context is given.
///
/// The global launcher list includes launchers of all public
/// projects, which can be thousands. Fetching project details per
/// launcher is far too slow for shell completion, so all launchers
/// are offered. Launchers of projects the user is a direct member of
/// are labelled with their project name, taken from a single
/// (paginated) project listing; all others with their project id.
async fn complete_all_launchers(client: &Client, mode: SessionMode) -> Vec<CompletionCandidate> {
    let launchers = match client.list_launchers().await {
        Err(msg) => {
            eprintln!(
                "Completions failed: Error getting list of launchers: {}",
                msg
            );
            return vec![];
        }
        Ok(res) => res,
    };
    let launchers: Vec<&SessionLauncher> = launchers
        .0
        .iter()
        .filter(|e| e.launcher_type == mode)
        .collect();

    let projects: HashMap<String, String> =
        match client.list_projects(true, MAX_COMPLETION_PROJECTS).await {
            Ok((list, _)) => list.0.into_iter().map(|p| (p.id, p.name)).collect(),
            Err(msg) => {
                eprintln!("Cannot get list of projects: {}", msg);
                HashMap::new()
            }
        };
    launchers
        .iter()
        .map(|e| {
            let project = projects.get(&e.project_id).unwrap_or(&e.project_id);
            make_launcher_completion_candidate(e, project)
        })
        .collect()
}

/// Complete a job name
pub fn complete_job_name(current: &ffi::OsStr) -> Vec<CompletionCandidate> {
    make_sync_completer(current, async |client, opts| {
        complete_session_name(client, opts, SessionMode::NonInteractive).await
    })
}
/// Complete a interactive session name
pub fn complete_interactive_session_name(current: &ffi::OsStr) -> Vec<CompletionCandidate> {
    make_sync_completer(current, async |client, opts| {
        complete_session_name(client, opts, SessionMode::Interactive).await
    })
}

async fn complete_session_name(
    client: Client,
    opts: CommonOpts,
    mode: SessionMode,
) -> Vec<CompletionCandidate> {
    let jobs = match client.list_sessions(Some(mode)).await {
        Err(msg) => {
            eprintln!("Completions failed: Error getting list of jobs: {}", msg);
            return vec![];
        }
        Ok(res) => res,
    };
    let mut result: Vec<CompletionCandidate> = vec![];
    let project_ctx = opts.get_project_context().ok().flatten();
    let project_id = match project_ctx {
        Some(id) => resolve_project_id(&client, id).await,
        None => None,
    };
    for job in jobs.0.iter().filter(|e| match &project_id {
        Some(id) => id == &e.project_id,
        None => true,
    }) {
        let cc = make_job_name_completion_candidate(&client, job).await;
        result.push(cc);
    }
    if result.is_empty() {
        eprintln!("No job launchers found.");
    }
    result
}

pub fn complete_project_id(current: &ffi::OsStr) -> Vec<CompletionCandidate> {
    make_sync_completer(current, async |client, _| {
        let projects = match client.list_projects(true, 100).await {
            Err(msg) => {
                eprintln!(
                    "Completions failed: Error getting list of projects: {}",
                    msg
                );
                return vec![];
            }
            Ok(res) => res,
        };

        let mut result: Vec<CompletionCandidate> = vec![];
        for project in projects.0.0.iter() {
            let cc = make_project_completion_candidate(project).await;
            result.push(cc);
        }
        if result.is_empty() {
            eprintln!("No projects found.");
        }
        result
    })
}
async fn make_project_completion_candidate(project: &ProjectDetails) -> CompletionCandidate {
    let mut help = StyledStr::new();
    help.push_str(&project.name);
    if let Some(desc) = &project.description {
        help.push_str(" - ");
        help.push_str(desc);
    }
    let cc = CompletionCandidate::new(format!("{}/{}", project.namespace, project.slug));

    cc.help(Some(help))
}

/// Complete a resource class id
pub fn complete_resource_class_id(current: &ffi::OsStr) -> Vec<CompletionCandidate> {
    make_sync_completer(current, async |client, _| {
        let pools = match client.list_resource_pools().await {
            Err(msg) => {
                eprintln!(
                    "Completions failed: Error getting list of resource classes: {}",
                    msg
                );
                return vec![];
            }
            Ok(res) => res,
        };

        let result: Vec<CompletionCandidate> = pools
            .iter()
            .flat_map(|pool| {
                pool.classes
                    .iter()
                    .map(|rc| make_resource_class_completion_candidate(pool, rc))
            })
            .collect();
        if result.is_empty() {
            eprintln!("No resource classes found.");
        }
        result
    })
}

fn make_resource_class_completion_candidate(
    pool: &ResourcePool,
    rc: &ResourceClass,
) -> CompletionCandidate {
    let mut help = StyledStr::new();
    help.push_str(&format!(
        "{} ({}) - {} CPU, {} GB RAM",
        rc.name, pool.name, rc.cpu, rc.memory
    ));
    if rc.gpu > 0 {
        help.push_str(&format!(", {} GPU", rc.gpu));
    }
    if rc.default {
        help.push_str(" (default)");
    }
    CompletionCandidate::new(rc.id.to_string()).help(Some(help))
}
