use serde::Serialize;

use crate::error::CliError;

/// Output mode resolved from global CLI flags.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OutputMode {
    Human,
    Json,
    Tsv,
    Quiet,
}

#[derive(Debug, Serialize)]
pub struct JsonSuccessEnvelope<T: Serialize> {
    pub schema_version: u32,
    pub ok: bool,
    pub result: T,
}

#[derive(Debug, Serialize)]
pub struct JsonErrorBody<'a> {
    pub code: &'a str,
    pub exit_code: i32,
    pub message: &'a str,
}

#[derive(Debug, Serialize)]
pub struct JsonErrorEnvelope<'a> {
    pub schema_version: u32,
    pub ok: bool,
    pub error: JsonErrorBody<'a>,
}

pub fn print_json<T: Serialize>(value: &T) -> Result<(), CliError> {
    let envelope = JsonSuccessEnvelope {
        schema_version: 1,
        ok: true,
        result: value,
    };
    println!("{}", serde_json::to_string_pretty(&envelope).map_err(|e| CliError::InvalidArgs(e.to_string()))?);
    Ok(())
}

pub fn print_json_error(err: &CliError) {
    let msg = err.to_string();
    let envelope = JsonErrorEnvelope {
        schema_version: 1,
        ok: false,
        error: JsonErrorBody {
            code: err.code_str(),
            exit_code: err.exit_code().as_i32(),
            message: &msg,
        },
    };
    if let Ok(json) = serde_json::to_string_pretty(&envelope) {
        println!("{json}");
    }
}
