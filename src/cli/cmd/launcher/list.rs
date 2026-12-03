use super::Context;
use crate::{
    cli::sink::Error as SinkError,
    httpclient::{
        self,
        data::{ProjectDetails, SessionMode},
    },
};

use clap::Parser;

use snafu::{ResultExt, Snafu};

/// Listing launchers [alias: ls].
///
/// List currently running launchers.
#[derive(Parser, Debug)]
pub struct Input {
    #[arg(long, short)]
    pub mode: Option<SessionMode>,
}

#[derive(Debug, Snafu)]
pub enum Error {
    #[snafu(display("Error writing data: {}", source))]
    WriteResult { source: SinkError },

    #[snafu(display("Http error: {}", source))]
    HttpClient { source: httpclient::Error },
}

impl Input {
    pub async fn exec(&self, ctx: Context) -> Result<(), Error> {
        let mut result = match ctx.resolve_project_context().await {
            Ok(Some(project)) => {
                let mut launchers = ctx
                    .client
                    .list_project_launchers(&project.id)
                    .await
                    .context(HttpClientSnafu)?;
                let slug = project.full_slug();
                for l in launchers.0.iter_mut() {
                    l.project_slug = Some(slug.clone());
                }
                launchers
            }
            _ => {
                let mut launchers = ctx.client.list_launchers().await.context(HttpClientSnafu)?;
                match ctx.client.member_projects().await {
                    Ok(projects) => {
                        // Only the slugs of the user's own projects are
                        // known, fetching all others is too slow.
                        for l in launchers.0.iter_mut() {
                            l.project_slug =
                                projects.get(&l.project_id).map(ProjectDetails::full_slug);
                        }
                        // List launchers of the user's own projects first.
                        launchers.sort_first(|e| projects.contains_key(&e.project_id))
                    }
                    Err(err) => log::warn!("Cannot get list of projects: {}", err),
                }
                launchers
            }
        };

        if let Some(mode) = self.mode {
            result.retain(|e| e.launcher_type == mode);
        }
        ctx.write_result(&result).await.context(WriteResultSnafu)
    }
}
