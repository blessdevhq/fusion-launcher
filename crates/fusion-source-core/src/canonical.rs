//! Normalized, version-independent contracts consumed by planning and future execution.
//!
//! This module carries no Tauri, GUI framework or filesystem dependencies. Validation
//! and inheritance resolution belong to `evolution`; execution consumes the resolved form.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use super::schema::{
    CapabilityFallback, CapabilityRequirements, ConfigTemplateSpec, CriticalFileSpec, DigestSpec,
    GithubReleaseProvider, LayerContent, LayerKind, LayerSource, LayerSpec, LocalPlacementPolicy,
    OrchestratorSpec, PatchSpec, PersistenceSpec, PostSetupStep, ProcessSpec, RuntimeSpec,
    SourceInfo, SourcePackageEntry,
};

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct QualifiedPackageId {
    pub source_id: String,
    #[serde(alias = "gameId")]
    pub package_id: String,
}

impl QualifiedPackageId {
    pub fn new(source_id: impl Into<String>, package_id: impl Into<String>) -> Self {
        Self {
            source_id: source_id.into(),
            package_id: package_id.into(),
        }
    }
}

pub type QualifiedGameId = QualifiedPackageId;

impl std::fmt::Display for QualifiedPackageId {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "{}::{}", self.source_id, self.package_id)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CanonicalSourceIndex {
    pub schema_version: String,
    pub source_info: SourceInfo,
    #[serde(alias = "games")]
    pub packages: Vec<SourcePackageEntry>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CanonicalPackageManifest {
    pub schema_version: String,
    pub source_id: String,
    pub id: String,
    pub title: String,
    pub version: String,
    pub platform: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cover_url: Option<String>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub metadata: BTreeMap<String, serde_json::Value>,
    pub extends: Option<QualifiedPackageId>,
    pub capabilities: CapabilityRequirements,
    pub fallback: Vec<CapabilityFallback>,
    pub layers: BTreeMap<String, CanonicalLayer>,
    /// Stable dependency-first topological order; map iteration is not execution order.
    pub layer_order: Vec<String>,
    pub runtime: Option<RuntimeSpec>,
    pub launch: Option<ProcessSpec>,
    pub orchestrator: Option<OrchestratorSpec>,
    pub persistence: PersistenceSpec,
    pub config_templates: Vec<ConfigTemplateSpec>,
    pub post_setup_steps: Vec<PostSetupStep>,
    /// Applies to external local-locator bases. Managed CAS/workspace share library_root's volume.
    pub local_placement: LocalPlacementPolicy,
}

pub type CanonicalGameManifest = CanonicalPackageManifest;

/// A published CAS object is immutable. A hardlink shares these read-only bytes.
/// Writable paths, patch outputs and generated configs must become separate files.
/// This applies to managed CAS objects; it never authorizes changing permissions
/// or bytes of the external installation discovered by a local locator.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CasAccess {
    ReadOnly,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CanonicalLayer {
    pub id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    pub kind: LayerKind,
    pub content: LayerContent,
    pub depends_on: Vec<String>,
    pub source: LayerSource,
    pub transport_digest: Option<DigestSpec>,
    pub size_bytes: Option<u64>,
    pub mount_path: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub archive_subpath: Option<String>,
    pub optional: bool,
    pub default_enabled: bool,
    /// Layer-relative patterns; planning resolves them beneath this layer's mount_path.
    pub writable_copy_paths: Vec<String>,
    pub critical_files: Vec<CriticalFileSpec>,
    pub dynamic_provider: Option<GithubReleaseProvider>,
    pub patch: Option<PatchSpec>,
    pub cas_access: CasAccess,
}

impl From<LayerSpec> for CanonicalLayer {
    fn from(layer: LayerSpec) -> Self {
        Self {
            id: layer.id,
            title: layer.title,
            description: layer.description,
            kind: layer.kind,
            content: layer.content,
            depends_on: layer.depends_on,
            source: layer.source,
            transport_digest: layer.transport_digest,
            size_bytes: layer.size_bytes,
            mount_path: layer.mount_path,
            archive_subpath: layer.archive_subpath,
            optional: layer.optional,
            default_enabled: layer.default_enabled,
            writable_copy_paths: layer.writable_copy_paths,
            critical_files: layer.critical_files,
            dynamic_provider: layer.dynamic_provider,
            patch: layer.patch,
            cas_access: CasAccess::ReadOnly,
        }
    }
}

impl From<CanonicalLayer> for LayerSpec {
    fn from(layer: CanonicalLayer) -> Self {
        Self {
            id: layer.id,
            title: layer.title,
            description: layer.description,
            kind: layer.kind,
            content: layer.content,
            depends_on: layer.depends_on,
            source: layer.source,
            transport_digest: layer.transport_digest,
            size_bytes: layer.size_bytes,
            mount_path: layer.mount_path,
            archive_subpath: layer.archive_subpath,
            optional: layer.optional,
            default_enabled: layer.default_enabled,
            writable_copy_paths: layer.writable_copy_paths,
            critical_files: layer.critical_files,
            dynamic_provider: layer.dynamic_provider,
            patch: layer.patch,
        }
    }
}
