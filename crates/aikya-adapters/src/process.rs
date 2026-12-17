use std::collections::VecDeque;
use std::ffi::{OsStr, OsString};
use std::io::{Read, Write};
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use crate::error::{AdapterError, AdapterResult};

pub const DEFAULT_MAX_OUTPUT_BYTES: usize = 1024 * 1024;
pub const DEFAULT_TIMEOUT: Duration = Duration::from_secs(30);

/// Explicit argv-only process specification (never invokes `sh -c` with user input).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProcessSpec {
    pub program: OsString,
    pub args: Vec<OsString>,
    pub cwd: Option<PathBuf>,
    pub env_clear: bool,
    pub env_set: Vec<(OsString, OsString)>,
    pub env_remove: Vec<OsString>,
    pub timeout: Option<Duration>,
    pub stdin_bytes: Option<Vec<u8>>,
    pub max_output_bytes: usize,
}

impl ProcessSpec {
    pub fn new(program: impl Into<OsString>) -> Self {
        Self {
            program: program.into(),
            args: Vec::new(),
            cwd: None,
            env_clear: false,
            env_set: Vec::new(),
            env_remove: Vec::new(),
            timeout: Some(DEFAULT_TIMEOUT),
            stdin_bytes: None,
            max_output_bytes: DEFAULT_MAX_OUTPUT_BYTES,
        }
    }

    pub fn arg(mut self, arg: impl Into<OsString>) -> Self {
        self.args.push(arg.into());
        self
    }

    pub fn args<I, S>(mut self, args: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: Into<OsString>,
    {
        self.args.extend(args.into_iter().map(Into::into));
        self
    }

    pub fn cwd(mut self, cwd: impl Into<PathBuf>) -> Self {
        self.cwd = Some(cwd.into());
        self
    }

    pub fn env_clear(mut self, clear: bool) -> Self {
        self.env_clear = clear;
        self
    }

    pub fn env(mut self, key: impl Into<OsString>, val: impl Into<OsString>) -> Self {
        self.env_set.push((key.into(), val.into()));
        self
    }

    pub fn env_remove(mut self, key: impl Into<OsString>) -> Self {
        self.env_remove.push(key.into());
        self
    }

    pub fn timeout(mut self, timeout: Option<Duration>) -> Self {
        self.timeout = timeout;
        self
    }

    pub fn stdin(mut self, bytes: Vec<u8>) -> Self {
        self.stdin_bytes = Some(bytes);
        self
    }

    /// Reject NUL bytes in program, argv, cwd, and environment entries before execution.
    pub fn validate(&self) -> AdapterResult<()> {
        validate_no_nul("program", &self.program)?;
        if self.program.is_empty() {
            return Err(AdapterError::InvalidArg(
                "program must not be empty".to_string(),
            ));
        }
        for arg in &self.args {
            validate_no_nul("arg", arg)?;
        }
        if let Some(ref cwd) = self.cwd {
            validate_no_nul("cwd", cwd.as_os_str())?;
        }
        for (k, v) in &self.env_set {
            validate_no_nul("env_key", k)?;
            validate_no_nul("env_val", v)?;
        }
        for k in &self.env_remove {
            validate_no_nul("env_remove", k)?;
        }
        Ok(())
    }

    pub fn argv_strings(&self) -> Vec<String> {
        let mut out = Vec::with_capacity(1 + self.args.len());
        out.push(self.program.to_string_lossy().into_owned());
        for a in &self.args {
            out.push(a.to_string_lossy().into_owned());
        }
        out
    }
}

fn validate_no_nul(label: &str, value: &OsStr) -> AdapterResult<()> {
    #[cfg(unix)]
    {
        use std::os::unix::ffi::OsStrExt;
        if value.as_bytes().contains(&0) {
            return Err(AdapterError::InvalidArg(format!(
                "{label} must not contain NUL bytes"
            )));
        }
    }
    #[cfg(not(unix))]
    {
        if value.to_string_lossy().contains('\0') {
            return Err(AdapterError::InvalidArg(format!(
                "{label} must not contain NUL bytes"
            )));
        }
    }
    Ok(())
}

/// Captured synchronous subprocess execution output.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProcessOutput {
    pub exit_code: Option<i32>,
    pub stdout: Vec<u8>,
    pub stderr: Vec<u8>,
    pub duration: Duration,
    pub timed_out: bool,
    pub truncated: bool,
}

impl ProcessOutput {
    pub fn success(&self) -> bool {
        !self.timed_out && self.exit_code == Some(0)
    }

    pub fn stdout_lossy(&self) -> String {
        String::from_utf8_lossy(&self.stdout).into_owned()
    }

    pub fn stderr_lossy(&self) -> String {
        String::from_utf8_lossy(&self.stderr).into_owned()
    }
}

/// Synchronous subprocess execution boundary.
pub trait ProcessRunner: Send + Sync {
    fn run(&self, spec: &ProcessSpec) -> AdapterResult<ProcessOutput>;

    fn run_interactive(&self, spec: &ProcessSpec) -> AdapterResult<i32>;
}

/// Production synchronous `std::process::Command` runner with bounded output and timeouts.
#[derive(Debug, Default, Clone, Copy)]
pub struct StdProcessRunner;

impl StdProcessRunner {
    fn build_command(spec: &ProcessSpec) -> AdapterResult<Command> {
        spec.validate()?;
        let mut cmd = Command::new(&spec.program);
        cmd.args(&spec.args);
        if let Some(ref cwd) = spec.cwd {
            cmd.current_dir(cwd);
        }
        if spec.env_clear {
            cmd.env_clear();
        }
        for key in &spec.env_remove {
            cmd.env_remove(key);
        }
        for (key, val) in &spec.env_set {
            cmd.env(key, val);
        }
        Ok(cmd)
    }
}

impl ProcessRunner for StdProcessRunner {
    fn run(&self, spec: &ProcessSpec) -> AdapterResult<ProcessOutput> {
        let mut cmd = Self::build_command(spec)?;
        cmd.stdin(if spec.stdin_bytes.is_some() {
            Stdio::piped()
        } else {
            Stdio::null()
        });
        cmd.stdout(Stdio::piped());
        cmd.stderr(Stdio::piped());

        let started = Instant::now();
        let mut child = match cmd.spawn() {
            Ok(child) => child,
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
                return Err(AdapterError::CapabilityMissing(
                    spec.program.to_string_lossy().into_owned(),
                ));
            }
            Err(err) => return Err(AdapterError::Io(err)),
        };

        if let Some(ref bytes) = spec.stdin_bytes {
            if let Some(mut stdin) = child.stdin.take() {
                let _ = stdin.write_all(bytes);
            }
        }

        let max_bytes = spec.max_output_bytes.max(1);
        let stdout_pipe = child.stdout.take();
        let stderr_pipe = child.stderr.take();

        let out_handle = thread::spawn(move || read_bounded(stdout_pipe, max_bytes));
        let err_handle = thread::spawn(move || read_bounded(stderr_pipe, max_bytes));

        let mut timed_out = false;
        let status = match spec.timeout {
            None => child.wait()?,
            Some(limit) => loop {
                if let Some(status) = child.try_wait()? {
                    break status;
                }
                if started.elapsed() >= limit {
                    timed_out = true;
                    let _ = child.kill();
                    break child.wait()?;
                }
                thread::sleep(Duration::from_millis(10));
            },
        };

        let (stdout, out_trunc) = out_handle.join().unwrap_or_default();
        let (stderr, err_trunc) = err_handle.join().unwrap_or_default();
        let duration = started.elapsed();

        if timed_out {
            return Err(AdapterError::Timeout {
                program: spec.program.to_string_lossy().into_owned(),
                timeout_ms: spec.timeout.map(|d| d.as_millis() as u64).unwrap_or(0),
            });
        }

        Ok(ProcessOutput {
            exit_code: status.code(),
            stdout,
            stderr,
            duration,
            timed_out,
            truncated: out_trunc || err_trunc,
        })
    }

    fn run_interactive(&self, spec: &ProcessSpec) -> AdapterResult<i32> {
        let mut cmd = Self::build_command(spec)?;
        let status = match cmd.status() {
            Ok(status) => status,
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
                return Err(AdapterError::CapabilityMissing(
                    spec.program.to_string_lossy().into_owned(),
                ));
            }
            Err(err) => return Err(AdapterError::Io(err)),
        };
        Ok(status.code().unwrap_or(1))
    }
}

fn read_bounded<R: Read>(reader: Option<R>, limit: usize) -> (Vec<u8>, bool) {
    let Some(mut r) = reader else {
        return (Vec::new(), false);
    };
    let mut buf = Vec::new();
    let mut chunk = [0u8; 4096];
    let mut truncated = false;
    loop {
        match r.read(&mut chunk) {
            Ok(0) => break,
            Ok(n) => {
                if buf.len() < limit {
                    let keep = (limit - buf.len()).min(n);
                    buf.extend_from_slice(&chunk[..keep]);
                    if keep < n {
                        truncated = true;
                    }
                } else {
                    truncated = true;
                }
            }
            Err(_) => break,
        }
    }
    (buf, truncated)
}

/// Deterministic in-memory mock runner for offline adapter unit tests.
#[derive(Debug, Default, Clone)]
pub struct MockProcessRunner {
    recorded: Arc<Mutex<Vec<ProcessSpec>>>,
    responses: Arc<Mutex<VecDeque<AdapterResult<ProcessOutput>>>>,
}

impl MockProcessRunner {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn push_ok(&self, stdout: impl Into<Vec<u8>>) {
        self.push_response(Ok(ProcessOutput {
            exit_code: Some(0),
            stdout: stdout.into(),
            stderr: Vec::new(),
            duration: Duration::from_millis(1),
            timed_out: false,
            truncated: false,
        }));
    }

    pub fn push_response(&self, resp: AdapterResult<ProcessOutput>) {
        self.responses.lock().unwrap().push_back(resp);
    }

    pub fn recorded(&self) -> Vec<ProcessSpec> {
        self.recorded.lock().unwrap().clone()
    }
}

impl ProcessRunner for MockProcessRunner {
    fn run(&self, spec: &ProcessSpec) -> AdapterResult<ProcessOutput> {
        spec.validate()?;
        self.recorded.lock().unwrap().push(spec.clone());
        self.responses
            .lock()
            .unwrap()
            .pop_front()
            .unwrap_or_else(|| {
                Ok(ProcessOutput {
                    exit_code: Some(0),
                    stdout: Vec::new(),
                    stderr: Vec::new(),
                    duration: Duration::from_millis(0),
                    timed_out: false,
                    truncated: false,
                })
            })
    }

    fn run_interactive(&self, spec: &ProcessSpec) -> AdapterResult<i32> {
        let out = self.run(spec)?;
        Ok(out.exit_code.unwrap_or(0))
    }
}
