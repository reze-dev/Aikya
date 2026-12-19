mod cli;
mod commands;
mod error;
mod output;

use std::process;

use clap::Parser;

use crate::cli::Cli;
use crate::commands::dispatch;
use crate::error::ExitCode;
use crate::output::print_json_error;

fn main() {
    let cli = Cli::parse();
    let json_mode = cli.json;
    let quiet_mode = cli.quiet;

    match dispatch(cli) {
        Ok(()) => process::exit(ExitCode::Ok.as_i32()),
        Err(err) => {
            let code = err.exit_code().as_i32();
            if json_mode {
                print_json_error(&err);
            } else if !quiet_mode {
                eprintln!("error: {err}");
            }
            process::exit(code);
        }
    }
}
