use serde::{Deserialize, Serialize};
use std::fmt;

use crate::error::{DomainError, DomainResult};
use crate::template::{builtin_template, is_valid_identifier, LifecycleTemplate, BUILTIN_TEMPLATE_IDS};
use crate::workflow::ToolchainKind;

pub const MANIFEST_SCHEMA_VERSION: u32 = 1;
pub const DEFAULT_EXPORT_JSONL_PATH: &str = ".aikya-export.jsonl";
pub const DEFAULT_EXPORT_DOCS_DIR: &str = "docs/generated";

/// Declarative workspace layout selection aligned with `tmux/layouts/*.conf`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WorkspaceLayout {
    #[default]
    Auto,
    General,
    Rust,
    Go,
    Python,
    Cpp,
    Zig,
    Infra,
    Monitor,
}

impl WorkspaceLayout {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::General => "general",
            Self::Rust => "rust",
            Self::Go => "go",
            Self::Python => "python",
            Self::Cpp => "cpp",
            Self::Zig => "zig",
            Self::Infra => "infra",
            Self::Monitor => "monitor",
        }
    }

    pub fn parse(value: &str) -> DomainResult<Self> {
        match value.trim().to_ascii_lowercase().as_str() {
            "auto" => Ok(Self::Auto),
            "general" => Ok(Self::General),
            "rust" => Ok(Self::Rust),
            "go" => Ok(Self::Go),
            "python" => Ok(Self::Python),
            "cpp" => Ok(Self::Cpp),
            "zig" => Ok(Self::Zig),
            "infra" => Ok(Self::Infra),
            "monitor" => Ok(Self::Monitor),
            other => Err(DomainError::InvalidManifest {
                field: "workspace.layout".to_string(),
                reason: format!("unsupported layout `{other}`"),
            }),
        }
    }
}

impl fmt::Display for WorkspaceLayout {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// `[project]` section in `.aikya.toml`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProjectMeta {
    pub id: String,
    pub slug: String,
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default_branch: Option<String>,
}

/// `[lifecycle]` section in `.aikya.toml`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LifecycleConfig {
    pub template: String,
    #[serde(default = "default_template_version")]
    pub template_version: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub initial_phase: Option<String>,
}

fn default_template_version() -> u32 {
    1
}

/// `[toolchains]` section in `.aikya.toml` (strictly declarative, never executes commands).
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ToolchainsConfig {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub primary: Option<ToolchainKind>,
    #[serde(default)]
    pub enabled: Vec<String>,
}

/// `[workspace]` section in `.aikya.toml`.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WorkspaceConfig {
    #[serde(default)]
    pub layout: WorkspaceLayout,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub notes_vault: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub notes_subdir: Option<String>,
}

/// `[export]` section in `.aikya.toml`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ExportConfig {
    #[serde(default = "default_jsonl_path")]
    pub jsonl_path: String,
    #[serde(default = "default_docs_dir")]
    pub docs_dir: String,
}

impl Default for ExportConfig {
    fn default() -> Self {
        Self {
            jsonl_path: default_jsonl_path(),
            docs_dir: default_docs_dir(),
        }
    }
}

fn default_jsonl_path() -> String {
    DEFAULT_EXPORT_JSONL_PATH.to_string()
}

fn default_docs_dir() -> String {
    DEFAULT_EXPORT_DOCS_DIR.to_string()
}

/// Committed `.aikya.toml` project manifest schema (v1).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Manifest {
    pub schema_version: u32,
    pub project: ProjectMeta,
    pub lifecycle: LifecycleConfig,
    #[serde(default)]
    pub toolchains: ToolchainsConfig,
    #[serde(default)]
    pub workspace: WorkspaceConfig,
    #[serde(default)]
    pub export: ExportConfig,
}

impl Manifest {
    /// Construct a validated default manifest for `aikya init`.
    pub fn new(
        id: impl Into<String>,
        slug: impl Into<String>,
        name: impl Into<String>,
        template_id: impl Into<String>,
        primary_toolchain: Option<ToolchainKind>,
    ) -> DomainResult<Self> {
        let template_id = template_id.into();
        let enabled = primary_toolchain
            .map(|t| vec![t.as_str().to_string()])
            .unwrap_or_default();
        let manifest = Self {
            schema_version: MANIFEST_SCHEMA_VERSION,
            project: ProjectMeta {
                id: id.into(),
                slug: slug.into(),
                name: name.into(),
                description: None,
                default_branch: Some("main".to_string()),
            },
            lifecycle: LifecycleConfig {
                template: template_id,
                template_version: 1,
                initial_phase: None,
            },
            toolchains: ToolchainsConfig {
                primary: primary_toolchain,
                enabled,
            },
            workspace: WorkspaceConfig {
                layout: WorkspaceLayout::Auto,
                notes_vault: None,
                notes_subdir: None,
            },
            export: ExportConfig::default(),
        };
        manifest.validate()?;
        Ok(manifest)
    }

    pub fn from_toml_str(input: &str) -> DomainResult<Self> {
        let manifest: Self =
            toml::from_str(input).map_err(|e| DomainError::ManifestParse(e.to_string()))?;
        manifest.validate()?;
        Ok(manifest)
    }

    pub fn to_toml_string(&self) -> DomainResult<String> {
        self.validate()?;
        toml::to_string_pretty(self).map_err(|e| DomainError::ManifestParse(e.to_string()))
    }

    /// Validate schema version, identifiers, declarative toolchains, and safe relative paths.
    pub fn validate(&self) -> DomainResult<()> {
        if self.schema_version != MANIFEST_SCHEMA_VERSION {
            return Err(DomainError::UnsupportedSchemaVersion {
                expected: MANIFEST_SCHEMA_VERSION,
                found: self.schema_version,
            });
        }
        if self.project.id.trim().is_empty() || self.project.id.contains('\0') {
            return Err(DomainError::InvalidManifest {
                field: "project.id".to_string(),
                reason: "project id must not be empty".to_string(),
            });
        }
        if !is_valid_identifier(&self.project.slug) {
            return Err(DomainError::InvalidManifest {
                field: "project.slug".to_string(),
                reason: "project slug must match `^[a-z0-9][a-z0-9_-]{0,63}$`".to_string(),
            });
        }
        if self.project.name.trim().is_empty() {
            return Err(DomainError::InvalidManifest {
                field: "project.name".to_string(),
                reason: "project name must not be empty".to_string(),
            });
        }
        if let Some(ref branch) = self.project.default_branch {
            if branch.trim().is_empty() || branch.contains('\0') || branch.contains("..") {
                return Err(DomainError::InvalidManifest {
                    field: "project.default_branch".to_string(),
                    reason: "default branch must be a valid branch name".to_string(),
                });
            }
        }
        if !is_valid_identifier(&self.lifecycle.template) {
            return Err(DomainError::InvalidManifest {
                field: "lifecycle.template".to_string(),
                reason: "template identifier must match `^[a-z0-9][a-z0-9_-]{0,63}$`".to_string(),
            });
        }
        if self.lifecycle.template_version < 1 {
            return Err(DomainError::InvalidManifest {
                field: "lifecycle.template_version".to_string(),
                reason: "template_version must be at least 1".to_string(),
            });
        }
        if BUILTIN_TEMPLATE_IDS.contains(&self.lifecycle.template.as_str())
            && self.lifecycle.template_version == 1
        {
            if let Some(ref initial) = self.lifecycle.initial_phase {
                let tpl = builtin_template(&self.lifecycle.template)?;
                if tpl.phase(initial).is_none() {
                    return Err(DomainError::InvalidManifest {
                        field: "lifecycle.initial_phase".to_string(),
                        reason: format!(
                            "phase `{initial}` does not exist in template `{}`",
                            self.lifecycle.template
                        ),
                    });
                }
            }
        }
        if self.toolchains.primary == Some(ToolchainKind::Generic) {
            return Err(DomainError::InvalidManifest {
                field: "toolchains.primary".to_string(),
                reason: "unsupported toolchain `generic`; use rust, zig, go, cpp, or python".to_string(),
            });
        }
        for tc in &self.toolchains.enabled {
            let parsed = ToolchainKind::parse(tc).map_err(|_| DomainError::InvalidManifest {
                field: "toolchains.enabled".to_string(),
                reason: format!(
                    "unsupported toolchain `{tc}`; use rust, zig, go, cpp, or python"
                ),
            })?;
            if parsed == ToolchainKind::Generic {
                return Err(DomainError::InvalidManifest {
                    field: "toolchains.enabled".to_string(),
                    reason: "unsupported toolchain `generic`; use rust, zig, go, cpp, or python".to_string(),
                });
            }
        }
        if let Some(ref subdir) = self.workspace.notes_subdir {
            if !subdir.trim().is_empty() {
                validate_relative_path("workspace.notes_subdir", subdir)?;
            }
        }
        validate_relative_path("export.jsonl_path", &self.export.jsonl_path)?;
        validate_relative_path("export.docs_dir", &self.export.docs_dir)?;
        Ok(())
    }

    /// Validate manifest fields and pinned template compatibility against a loaded template.
    pub fn validate_with_template(&self, template: &LifecycleTemplate) -> DomainResult<()> {
        self.validate()?;
        template.validate()?;
        if self.lifecycle.template != template.id || self.lifecycle.template_version != template.version {
            return Err(DomainError::InvalidManifest {
                field: "lifecycle.template".to_string(),
                reason: format!(
                    "manifest pins `{}@{}` instead of `{}@{}`",
                    self.lifecycle.template,
                    self.lifecycle.template_version,
                    template.id,
                    template.version
                ),
            });
        }
        if let Some(ref initial) = self.lifecycle.initial_phase {
            if template.phase(initial).is_none() {
                return Err(DomainError::InvalidManifest {
                    field: "lifecycle.initial_phase".to_string(),
                    reason: format!(
                        "phase `{initial}` does not exist in template `{}`",
                        template.id
                    ),
                });
            }
        }
        Ok(())
    }

    pub fn resolved_initial_phase(&self) -> DomainResult<String> {
        if let Some(ref phase) = self.lifecycle.initial_phase {
            return Ok(phase.clone());
        }
        let tpl = builtin_template(&self.lifecycle.template)?;
        Ok(tpl.initial_phase)
    }
}

fn validate_relative_path(field: &str, value: &str) -> DomainResult<()> {
    if value.trim().is_empty() {
        return Err(DomainError::InvalidManifest {
            field: field.to_string(),
            reason: "path must not be empty".to_string(),
        });
    }
    if value.contains('\0')
        || value.starts_with('/')
        || value.starts_with('\\')
        || value.split(['/', '\\']).any(|seg| seg == "..")
    {
        return Err(DomainError::InvalidManifest {
            field: field.to_string(),
            reason: "path must be relative and must not contain `..` or NUL".to_string(),
        });
    }
    Ok(())
}
