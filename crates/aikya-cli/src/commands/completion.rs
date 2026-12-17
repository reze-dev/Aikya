use std::io;

use clap::{Args, CommandFactory, ValueEnum};
use clap_complete::{generate, shells};

use crate::cli::Cli;
use crate::error::CliError;

#[derive(Debug, Clone, Copy, ValueEnum)]
pub enum CompletionShell {
    Fish,
    Bash,
}

#[derive(Debug, Args)]
pub struct CompletionArgs {
    #[arg(value_enum, help = "Target shell for completion generation.")]
    pub shell: CompletionShell,
}

pub fn handle(args: CompletionArgs) -> Result<(), CliError> {
    let mut cmd = Cli::command();
    match args.shell {
        CompletionShell::Fish => generate(shells::Fish, &mut cmd, "aikya", &mut io::stdout()),
        CompletionShell::Bash => generate(shells::Bash, &mut cmd, "aikya", &mut io::stdout()),
    }
    Ok(())
}
