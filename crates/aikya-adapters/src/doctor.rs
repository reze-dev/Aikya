//! Host capability, socket, and deployment diagnostics (Lane 3).

use crate::capability::{CapabilityDetector, ToolCapability};
use crate::process::ProcessRunner;

/// Probe default host capabilities without mutating user state.
pub fn collect_capabilities(runner: &dyn ProcessRunner) -> Vec<ToolCapability> {
    CapabilityDetector::new(runner).probe_all()
}
