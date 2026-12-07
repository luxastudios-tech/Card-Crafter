//! `project.json`: the manifest that identifies a project folder.

use crate::error::{CoreError, CoreResult};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

/// Version of the manifest's own shape. Bump with a migration in [`migrate_manifest`].
pub const FORMAT_VERSION: u32 = 1;

/// Version of the running application.
pub const APP_VERSION: &str = env!("CARGO_PKG_VERSION");

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Compatibility {
    pub created_with: String,
    pub last_saved_with: String,
    pub min_app_version: String,
    pub database_schema_version: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ExtensionDependency {
    pub id: String,
    pub version: String,
    #[serde(default)]
    pub bundled: bool,
}

/// An addon installed in the project (see docs/addons.md).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct InstalledAddon {
    pub id: String,
    pub version: String,
    /// `sha256:` of the package's addon.json: identifies the exact package.
    pub package_hash: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ProjectManifest {
    pub format_version: u32,
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub description: String,
    pub created_at: String,
    pub modified_at: String,
    pub compatibility: Compatibility,
    #[serde(default)]
    pub extensions: Vec<ExtensionDependency>,
    /// Addons installed in this project, kept up to date by CardForge.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub addons: Vec<InstalledAddon>,
    #[serde(default)]
    pub settings: Map<String, Value>,
    /// Fields written by newer CardForge versions are preserved untouched.
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

impl ProjectManifest {
    pub fn new(name: &str, description: &str, db_version: u32) -> Self {
        let now = crate::fsutil::now_iso();
        Self {
            format_version: FORMAT_VERSION,
            id: uuid::Uuid::new_v4().to_string(),
            name: name.trim().to_string(),
            description: description.trim().to_string(),
            created_at: now.clone(),
            modified_at: now,
            compatibility: Compatibility {
                created_with: APP_VERSION.into(),
                last_saved_with: APP_VERSION.into(),
                min_app_version: "0.1.0".into(),
                database_schema_version: db_version,
            },
            extensions: Vec::new(),
            addons: Vec::new(),
            settings: Map::new(),
            extra: Map::new(),
        }
    }

    /// Structural validation. Returns `TooNew` when a newer CardForge is required.
    pub fn validate(&self) -> CoreResult<()> {
        if self.format_version == 0 {
            return Err(CoreError::Validation(
                "formatVersion must be at least 1".into(),
            ));
        }
        if self.format_version > FORMAT_VERSION {
            return Err(CoreError::TooNew {
                required: format!("project format {}", self.format_version),
                current: format!("project format {FORMAT_VERSION}"),
            });
        }
        uuid::Uuid::parse_str(&self.id).map_err(|_| {
            CoreError::Validation(format!("id \"{}\" is not a valid UUID", self.id))
        })?;
        validate_name(&self.name)?;
        for (field, v) in [
            ("createdAt", &self.created_at),
            ("modifiedAt", &self.modified_at),
        ] {
            chrono::DateTime::parse_from_rfc3339(v).map_err(|_| {
                CoreError::Validation(format!("{field} \"{v}\" is not an RFC 3339 timestamp"))
            })?;
        }
        let min = semver::Version::parse(&self.compatibility.min_app_version).map_err(|_| {
            CoreError::Validation(format!(
                "compatibility.minAppVersion \"{}\" is not a semantic version",
                self.compatibility.min_app_version
            ))
        })?;
        let app = semver::Version::parse(APP_VERSION).expect("crate version is semver");
        if min > app {
            return Err(CoreError::TooNew {
                required: format!("CardForge {min}"),
                current: format!("CardForge {app}"),
            });
        }
        Ok(())
    }
}

pub fn validate_name(name: &str) -> CoreResult<()> {
    let n = name.trim();
    if n.is_empty() {
        return Err(CoreError::Validation(
            "project name must not be empty".into(),
        ));
    }
    if n.chars().count() > 120 {
        return Err(CoreError::Validation(
            "project name must be at most 120 characters".into(),
        ));
    }
    Ok(())
}

/// Parse a manifest from raw JSON, applying format migrations first.
pub fn parse_manifest(value: Value) -> CoreResult<ProjectManifest> {
    let value = migrate_manifest(value)?;
    let m: ProjectManifest = serde_json::from_value(value)
        .map_err(|e| CoreError::Validation(format!("project.json: {e}")))?;
    m.validate()?;
    Ok(m)
}

/// Upgrade older manifest shapes to the current one. No older shapes exist
/// yet; this is the hook future versions add steps to.
pub fn migrate_manifest(value: Value) -> CoreResult<Value> {
    let Value::Object(map) = value else {
        return Err(CoreError::Validation(
            "project.json must be a JSON object".into(),
        ));
    };
    let version = map
        .get("formatVersion")
        .and_then(Value::as_u64)
        .unwrap_or(0);
    if version == 0 {
        return Err(CoreError::Validation(
            "project.json is missing formatVersion".into(),
        ));
    }
    // future: if version == 1 { ...upgrade to 2...; }
    Ok(Value::Object(map))
}
