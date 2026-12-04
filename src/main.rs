use clap::CommandFactory;
use clap_complete::CompleteEnv;
use clap_complete::env::{Bash, Elvish, Fish, Powershell, Shells, Zsh};
use color_eyre::Result as EyreResult;
use rnk::cli::bash_complete::BashWithDescriptions;
use rnk::cli::opts::MainOpts;
use rnk::error::Result;

#[tokio::main(flavor = "multi_thread")]
async fn main() -> EyreResult<()> {
    rnk::error::init()?;
    execute().await?;
    Ok(())
}

#[allow(clippy::result_large_err)]
async fn execute() -> Result<()> {
    CompleteEnv::with_factory(MainOpts::command)
        .shells(Shells(&[
            &Bash,
            &BashWithDescriptions,
            &Elvish,
            &Fish,
            &Powershell,
            &Zsh,
        ]))
        .complete();
    let opts = rnk::read_args();
    env_logger::Builder::new()
        .filter_level(opts.common_opts.verbosity.log_level_filter())
        .init();

    let result = rnk::execute_cmd(opts).await;
    result?;
    Ok(())
}
