use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::fmt;

use crate::error::{DomainError, DomainResult};

pub const TEMPLATE_SCHEMA_VERSION: u32 = 1;

pub const BUILTIN_TEMPLATE_IDS: &[&str] = &[
    "software-v1",
    "infra-v1",
    "research-v1",
    "minimal-v1",
];

const SOFTWARE_V1_TOML: &str = include_str!("../../../templates/software-v1.toml");
const INFRA_V1_TOML: &str = include_str!("../../../templates/infra-v1.toml");
const RESEARCH_V1_TOML: &str = include_str!("../../../templates/research-v1.toml");
const MINIMAL_V1_TOML: &str = include_str!("../../../templates/minimal-v1.toml");

/// Classification of a lifecycle transition or history event.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TransitionKind {
    Forward,
    Backward,
    Reopen,
    Migration,
    Init,
}

impl TransitionKind {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Forward => "forward",
            Self::Backward => "backward",
            Self::Reopen => "reopen",
            Self::Migration => "migration",
            Self::Init => "init",
        }
    }

    pub fn parse(value: &str) -> DomainResult<Self> {
        match value.trim().to_ascii_lowercase().as_str() {
            "forward" => Ok(Self::Forward),
            "backward" => Ok(Self::Backward),
            "reopen" => Ok(Self::Reopen),
            "migration" => Ok(Self::Migration),
            "init" => Ok(Self::Init),
            other => Err(DomainError::Validation(format!(
                "unknown lifecycle transition kind `{other}`"
            ))),
        }
    }

    pub fn is_template_edge(&self) -> bool {
        matches!(self, Self::Forward | Self::Backward | Self::Reopen)
    }
}

impl fmt::Display for TransitionKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Validate a canonical identifier matching `^[a-z0-9][a-z0-9_-]{0,63}$`.
pub fn is_valid_identifier(value: &str) -> bool {
    let bytes = value.as_bytes();
    if bytes.is_empty() || bytes.len() > 64 {
        return false;
    }
    let first = bytes[0];
    if !(first.is_ascii_lowercase() || first.is_ascii_digit()) {
        return false;
    }
    bytes
        .iter()
        .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || *b == b'-' || *b == b'_')
}

/// Phase definition within a versioned lifecycle template.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PhaseDefinition {
    pub id: String,
    pub name: String,
    pub order: u32,
    pub description: String,
    #[serde(default)]
    pub required_deliverables: Vec<String>,
    #[serde(default)]
    pub terminal: bool,
}

/// Named transition rule connecting two phases with explicit gates.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TransitionRule {
    pub id: String,
    pub name: String,
    pub from: String,
    pub to: String,
    pub kind: TransitionKind,
    #[serde(default)]
    pub requires_approval: bool,
    #[serde(default)]
    pub approval_role: String,
    #[serde(default)]
    pub required_deliverables: Vec<String>,
    #[serde(default)]
    pub required_work_items_closed: bool,
    #[serde(default)]
    pub min_passed_workflows: Vec<crate::workflow::WorkflowKind>,
    #[serde(default)]
    pub description: String,
}

/// Versioned data-driven lifecycle template loaded from `templates/<id>.toml`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LifecycleTemplate {
    pub schema_version: u32,
    pub id: String,
    pub name: String,
    pub version: u32,
    pub description: String,
    pub initial_phase: String,
    #[serde(default)]
    pub terminal_phases: Vec<String>,
    pub phases: Vec<PhaseDefinition>,
    pub transitions: Vec<TransitionRule>,
}

impl LifecycleTemplate {
    pub fn from_toml_str(input: &str) -> DomainResult<Self> {
        let tpl: Self =
            toml::from_str(input).map_err(|e| DomainError::TemplateParse(e.to_string()))?;
        tpl.validate()?;
        Ok(tpl)
    }

    pub fn phase(&self, phase_id: &str) -> Option<&PhaseDefinition> {
        self.phases.iter().find(|p| p.id == phase_id)
    }

    pub fn transitions_from(&self, phase_id: &str) -> Vec<&TransitionRule> {
        self.transitions
            .iter()
            .filter(|t| t.from == phase_id)
            .collect()
    }

    /// Validate schema version, identifiers, phases, reachability, acyclicity, and outgoing forward edges.
    pub fn validate(&self) -> DomainResult<()> {
        if self.schema_version != TEMPLATE_SCHEMA_VERSION {
            return Err(DomainError::UnsupportedSchemaVersion {
                expected: TEMPLATE_SCHEMA_VERSION,
                found: self.schema_version,
            });
        }
        if self.version < 1 {
            return Err(DomainError::InvalidTemplate {
                template: self.id.clone(),
                reason: "template version must be at least 1".to_string(),
            });
        }
        if !is_valid_identifier(&self.id) || self.name.trim().is_empty() {
            return Err(DomainError::InvalidTemplate {
                template: self.id.clone(),
                reason: "template id must match `^[a-z0-9][a-z0-9_-]{0,63}$` and name must not be empty".to_string(),
            });
        }
        if self.phases.is_empty() {
            return Err(DomainError::InvalidTemplate {
                template: self.id.clone(),
                reason: "template must declare at least one phase".to_string(),
            });
        }

        let mut phase_map: BTreeMap<&str, &PhaseDefinition> = BTreeMap::new();
        let mut orders = BTreeSet::new();
        for phase in &self.phases {
            if phase.id.trim().is_empty() || phase.name.trim().is_empty() {
                return Err(DomainError::InvalidTemplate {
                    template: self.id.clone(),
                    reason: "every phase must have a non-empty id and name".to_string(),
                });
            }
            if phase.order == 0 {
                return Err(DomainError::InvalidTemplate {
                    template: self.id.clone(),
                    reason: format!("phase `{}` order must be >= 1", phase.id),
                });
            }
            if phase_map.insert(phase.id.as_str(), phase).is_some() {
                return Err(DomainError::InvalidTemplate {
                    template: self.id.clone(),
                    reason: format!("duplicate phase id `{}`", phase.id),
                });
            }
            if !orders.insert(phase.order) {
                return Err(DomainError::InvalidTemplate {
                    template: self.id.clone(),
                    reason: format!("duplicate phase order {}", phase.order),
                });
            }
            if phase
                .required_deliverables
                .iter()
                .any(|d| d.trim().is_empty())
            {
                return Err(DomainError::InvalidTemplate {
                    template: self.id.clone(),
                    reason: format!("phase `{}` contains an empty required_deliverables entry", phase.id),
                });
            }
        }

        if !phase_map.contains_key(self.initial_phase.as_str()) {
            return Err(DomainError::InvalidTemplate {
                template: self.id.clone(),
                reason: format!("initial_phase `{}` does not exist", self.initial_phase),
            });
        }

        for term_id in &self.terminal_phases {
            match phase_map.get(term_id.as_str()) {
                None => {
                    return Err(DomainError::InvalidTemplate {
                        template: self.id.clone(),
                        reason: format!("terminal phase `{term_id}` does not exist"),
                    });
                }
                Some(p) if !p.terminal => {
                    return Err(DomainError::InvalidTemplate {
                        template: self.id.clone(),
                        reason: format!(
                            "phase `{term_id}` listed in terminal_phases must have terminal = true"
                        ),
                    });
                }
                _ => {}
            }
        }

        let mut transition_ids = BTreeSet::new();
        let mut forward_adj: BTreeMap<&str, Vec<&str>> = BTreeMap::new();

        for tr in &self.transitions {
            if tr.id.trim().is_empty() || tr.name.trim().is_empty() {
                return Err(DomainError::InvalidTemplate {
                    template: self.id.clone(),
                    reason: "every transition must have a non-empty id and name".to_string(),
                });
            }
            if !tr.kind.is_template_edge() {
                return Err(DomainError::InvalidTemplate {
                    template: self.id.clone(),
                    reason: format!("transition `{}` uses history-only kind `{}`", tr.id, tr.kind),
                });
            }
            if !transition_ids.insert(tr.id.as_str()) {
                return Err(DomainError::InvalidTemplate {
                    template: self.id.clone(),
                    reason: format!("duplicate transition id `{}`", tr.id),
                });
            }
            if tr.from == tr.to {
                return Err(DomainError::InvalidTemplate {
                    template: self.id.clone(),
                    reason: format!("transition `{}` cannot loop to self", tr.id),
                });
            }
            if tr.required_deliverables.iter().any(|d| d.trim().is_empty()) {
                return Err(DomainError::InvalidTemplate {
                    template: self.id.clone(),
                    reason: format!("transition `{}` contains an empty required_deliverables entry", tr.id),
                });
            }
            let from_phase = phase_map.get(tr.from.as_str()).ok_or_else(|| {
                DomainError::InvalidTemplate {
                    template: self.id.clone(),
                    reason: format!("transition `{}` unknown from phase `{}`", tr.id, tr.from),
                }
            })?;
            let to_phase = phase_map.get(tr.to.as_str()).ok_or_else(|| {
                DomainError::InvalidTemplate {
                    template: self.id.clone(),
                    reason: format!("transition `{}` unknown to phase `{}`", tr.id, tr.to),
                }
            })?;

            match tr.kind {
                TransitionKind::Forward => {
                    if from_phase.terminal {
                        return Err(DomainError::InvalidTemplate {
                            template: self.id.clone(),
                            reason: format!(
                                "terminal phase `{}` cannot define forward transition `{}`",
                                tr.from, tr.id
                            ),
                        });
                    }
                    if to_phase.order <= from_phase.order {
                        return Err(DomainError::InvalidTemplate {
                            template: self.id.clone(),
                            reason: format!(
                                "forward transition `{}` must move to higher phase order",
                                tr.id
                            ),
                        });
                    }
                    forward_adj
                        .entry(tr.from.as_str())
                        .or_default()
                        .push(tr.to.as_str());
                }
                TransitionKind::Backward => {
                    if from_phase.terminal {
                        return Err(DomainError::InvalidTemplate {
                            template: self.id.clone(),
                            reason: format!(
                                "terminal phase `{}` cannot define backward transition `{}`",
                                tr.from, tr.id
                            ),
                        });
                    }
                    if to_phase.order >= from_phase.order {
                        return Err(DomainError::InvalidTemplate {
                            template: self.id.clone(),
                            reason: format!(
                                "backward transition `{}` must move to lower phase order",
                                tr.id
                            ),
                        });
                    }
                }
                TransitionKind::Reopen => {
                    if !from_phase.terminal || to_phase.terminal {
                        return Err(DomainError::InvalidTemplate {
                            template: self.id.clone(),
                            reason: format!(
                                "reopen transition `{}` must start at a terminal phase and enter a non-terminal phase",
                                tr.id
                            ),
                        });
                    }
                }
                TransitionKind::Migration | TransitionKind::Init => unreachable!(),
            }
        }

        // Invariant 7: every non-terminal phase must have at least one outgoing forward transition.
        for phase in &self.phases {
            if !phase.terminal && !forward_adj.contains_key(phase.id.as_str()) {
                return Err(DomainError::InvalidTemplate {
                    template: self.id.clone(),
                    reason: format!(
                        "non-terminal phase `{}` has no outgoing forward transition",
                        phase.id
                    ),
                });
            }
        }

        // Verify all phases are reachable via forward transitions from `initial_phase`.
        let mut reachable = BTreeSet::new();
        let mut queue = VecDeque::new();
        reachable.insert(self.initial_phase.as_str());
        queue.push_back(self.initial_phase.as_str());

        while let Some(curr) = queue.pop_front() {
            if let Some(nexts) = forward_adj.get(curr) {
                for &next in nexts {
                    if reachable.insert(next) {
                        queue.push_back(next);
                    }
                }
            }
        }

        if reachable.len() != phase_map.len() {
            let unreachable: Vec<&str> = phase_map
                .keys()
                .copied()
                .filter(|k| !reachable.contains(k))
                .collect();
            return Err(DomainError::InvalidTemplate {
                template: self.id.clone(),
                reason: format!("unreachable phases from initial_phase: {unreachable:?}"),
            });
        }

        // Verify forward subgraph is acyclic (Kahn's check).
        let mut in_deg: BTreeMap<&str, usize> = phase_map.keys().map(|&k| (k, 0)).collect();
        for nexts in forward_adj.values() {
            for &next in nexts {
                *in_deg.entry(next).or_insert(0) += 1;
            }
        }
        let mut q: VecDeque<&str> = in_deg
            .iter()
            .filter_map(|(&k, &d)| (d == 0).then_some(k))
            .collect();
        let mut visited_count = 0;
        while let Some(u) = q.pop_front() {
            visited_count += 1;
            if let Some(nexts) = forward_adj.get(u) {
                for &v in nexts {
                    if let Some(d) = in_deg.get_mut(v) {
                        *d -= 1;
                        if *d == 0 {
                            q.push_back(v);
                        }
                    }
                }
            }
        }
        if visited_count != phase_map.len() {
            return Err(DomainError::InvalidTemplate {
                template: self.id.clone(),
                reason: "forward lifecycle graph contains a cycle".to_string(),
            });
        }

        Ok(())
    }
}

/// Return raw TOML source for a built-in versioned template.
pub fn builtin_template_source(id: &str) -> DomainResult<&'static str> {
    match id {
        "software-v1" => Ok(SOFTWARE_V1_TOML),
        "infra-v1" => Ok(INFRA_V1_TOML),
        "research-v1" => Ok(RESEARCH_V1_TOML),
        "minimal-v1" => Ok(MINIMAL_V1_TOML),
        other => Err(DomainError::UnknownTemplate(other.to_string())),
    }
}

/// Load and validate a built-in template by ID.
pub fn builtin_template(id: &str) -> DomainResult<LifecycleTemplate> {
    let raw = builtin_template_source(id)?;
    LifecycleTemplate::from_toml_str(raw)
}

/// Load and validate all built-in templates.
pub fn all_builtin_templates() -> DomainResult<Vec<LifecycleTemplate>> {
    BUILTIN_TEMPLATE_IDS
        .iter()
        .map(|id| builtin_template(id))
        .collect()
}
