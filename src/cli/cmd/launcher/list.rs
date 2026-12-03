use super::Context;
use crate::{
    cli::sink::Error as SinkError,
    httpclient::{self, data::SessionMode},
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
            Ok(Some(project)) => ctx
                .client
                .list_project_launchers(&project.id)
                .await
                .context(HttpClientSnafu)?,
            _ => ctx.client.list_launchers().await.context(HttpClientSnafu)?,
        };

        if let Some(mode) = self.mode {
            result.retain(|e| e.launcher_type == mode);
        }
        ctx.write_result(&result).await.context(WriteResultSnafu)
    }
}
