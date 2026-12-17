use crate::capability::find_in_path;
use crate::error::{AdapterError, AdapterResult};
use crate::process::{ProcessRunner, ProcessSpec};

/// Interactive selection adapter preferring Television (`tv`) with automatic `fzf` fallback.
pub trait PickerAdapter: Send + Sync {
    fn select(&self, candidates: &[String], prompt: &str) -> AdapterResult<String>;
}

pub struct AutoPickerAdapter<'a> {
    runner: &'a dyn ProcessRunner,
}

impl<'a> AutoPickerAdapter<'a> {
    pub fn new(runner: &'a dyn ProcessRunner) -> Self {
        Self { runner }
    }
}

impl PickerAdapter for AutoPickerAdapter<'_> {
    fn select(&self, candidates: &[String], prompt: &str) -> AdapterResult<String> {
        let input = candidates.join("\n").into_bytes();
        let (program, args): (&str, Vec<String>) = if find_in_path("tv").is_some() {
            ("tv", vec!["--no-preview".into()])
        } else if find_in_path("fzf").is_some() {
            ("fzf", vec!["--prompt".into(), prompt.to_string()])
        } else {
            return Err(AdapterError::CapabilityMissing(
                "tv or fzf interactive picker".to_string(),
            ));
        };

        let spec = ProcessSpec::new(program).args(args).stdin(input).timeout(None);
        let out = self.runner.run(&spec)?;
        if out.exit_code == Some(130) || out.exit_code == Some(1) && out.stdout.is_empty() {
            return Err(AdapterError::UserCancelled);
        }
        if !out.success() {
            return Err(AdapterError::CommandFailed {
                program: program.to_string(),
                exit_code: out.exit_code,
                stderr: out.stderr_lossy(),
            });
        }
        Ok(out.stdout_lossy().trim_end_matches('\n').to_string())
    }
}
