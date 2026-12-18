use std::io;

use clap::{Args, CommandFactory, ValueEnum};
use clap_complete::{generate, shells};

use crate::cli::Cli;
use crate::error::CliError;

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum CompletionShell {
    Fish,
    Bash,
    Zsh,
}

#[derive(Debug, Args)]
pub struct CompletionArgs {
    #[arg(value_enum, help = "Target shell for completion generation.")]
    pub shell: CompletionShell,
}

pub fn render_completion(shell: CompletionShell, out: &mut dyn io::Write) {
    let mut cmd = Cli::command();
    match shell {
        CompletionShell::Fish => generate(shells::Fish, &mut cmd, "aikya", out),
        CompletionShell::Bash => generate(shells::Bash, &mut cmd, "aikya", out),
        CompletionShell::Zsh => generate(shells::Zsh, &mut cmd, "aikya", out),
    }
}

pub fn handle(args: CompletionArgs) -> Result<(), CliError> {
    let mut stdout = io::stdout().lock();
    render_completion(args.shell, &mut stdout);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generates_non_empty_completions_for_fish_bash_and_zsh() {
        for (shell, needle) in [
            (CompletionShell::Fish, "complete -c aikya"),
            (CompletionShell::Bash, "_aikya()"),
            (CompletionShell::Zsh, "#compdef aikya"),
        ] {
            let mut buf = Vec::new();
            render_completion(shell, &mut buf);
            let text = String::from_utf8(buf).expect("completion must be valid UTF-8");
            assert!(
                text.contains(needle),
                "missing `{needle}` in {shell:?} completion"
            );
            assert!(
                text.contains("dashboard"),
                "missing `dashboard` subcommand in {shell:?} completion"
            );
            assert!(
                text.contains("lifecycle"),
                "missing `lifecycle` subcommand in {shell:?} completion"
            );
        }
    }
}
