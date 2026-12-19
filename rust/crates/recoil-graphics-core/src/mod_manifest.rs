//! Data-only content package manifest validation.
//!
//! This is deliberately not a plugin loader. It establishes deterministic,
//! inspectable package metadata before any mod can affect runtime behavior.

use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use thiserror::Error;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ContentManifest {
    pub schema_version: u32,
    pub package_id: String,
    pub package_version: String,
    pub target_game: String,
    #[serde(default)]
    pub dependencies: Vec<Dependency>,
    #[serde(default)]
    pub assets: Vec<AssetOverride>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Dependency {
    pub package_id: String,
    pub minimum_version: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum AssetKind {
    Texture,
    Material,
    Model,
    Animation,
    Audio,
    Video,
    MissionData,
    Configuration,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AssetOverride {
    /// Stable logical asset key, not a filesystem path.
    pub asset_id: String,
    pub kind: AssetKind,
    /// Relative path inside the package.
    pub path: String,
    /// SHA-256 hex digest of the payload.
    pub sha256: String,
}

#[derive(Debug, Error, PartialEq, Eq)]
pub enum ManifestError {
    #[error("unsupported manifest schema version {0}")]
    UnsupportedSchema(u32),
    #[error("invalid package identifier '{0}'")]
    InvalidPackageId(String),
    #[error("invalid package version '{0}'")]
    InvalidPackageVersion(String),
    #[error("invalid target game '{0}'")]
    InvalidTargetGame(String),
    #[error("duplicate asset identifier '{0}'")]
    DuplicateAsset(String),
    #[error("invalid asset identifier '{0}'")]
    InvalidAssetId(String),
    #[error("asset path must be relative and must not escape package root: '{0}'")]
    UnsafeAssetPath(String),
    #[error("invalid SHA-256 digest for asset '{0}'")]
    InvalidDigest(String),
    #[error("duplicate dependency '{0}'")]
    DuplicateDependency(String),
    #[error("duplicate package identifier '{0}' in enabled package set")]
    DuplicatePackage(String),
    #[error("package '{package_id}' requires version {required} or newer, but {actual} is installed")]
    DependencyVersionTooLow { package_id: String, required: String, actual: String },
    #[error("package '{0}' depends on itself")]
    SelfDependency(String),
    #[error("missing dependency '{0}'")]
    MissingDependency(String),
    #[error("dependency cycle contains '{0}'")]
    DependencyCycle(String),
}

/// Validate the package's own metadata and asset paths.
///
/// This does not open files, verify hashes against payload bytes, or guarantee
/// the package is compatible with a particular executable.
pub fn validate_manifest(manifest: &ContentManifest) -> Result<(), ManifestError> {
    if manifest.schema_version != 1 {
        return Err(ManifestError::UnsupportedSchema(manifest.schema_version));
    }
    if !valid_token(&manifest.package_id) {
        return Err(ManifestError::InvalidPackageId(manifest.package_id.clone()));
    }
    if !valid_version(&manifest.package_version) {
        return Err(ManifestError::InvalidPackageVersion(manifest.package_version.clone()));
    }
    if !valid_token(&manifest.target_game) {
        return Err(ManifestError::InvalidTargetGame(manifest.target_game.clone()));
    }

    let mut assets = BTreeSet::new();
    for asset in &manifest.assets {
        if !valid_asset_id(&asset.asset_id) {
            return Err(ManifestError::InvalidAssetId(asset.asset_id.clone()));
        }
        if !assets.insert(asset.asset_id.clone()) {
            return Err(ManifestError::DuplicateAsset(asset.asset_id.clone()));
        }
        if !safe_relative_path(&asset.path) {
            return Err(ManifestError::UnsafeAssetPath(asset.path.clone()));
        }
        if asset.sha256.len() != 64 || !asset.sha256.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Err(ManifestError::InvalidDigest(asset.asset_id.clone()));
        }
    }

    let mut deps = BTreeSet::new();
    for dependency in &manifest.dependencies {
        if !valid_token(&dependency.package_id) {
            return Err(ManifestError::InvalidPackageId(dependency.package_id.clone()));
        }
        if dependency.package_id == manifest.package_id {
            return Err(ManifestError::SelfDependency(dependency.package_id.clone()));
        }
        if !deps.insert(dependency.package_id.clone()) {
            return Err(ManifestError::DuplicateDependency(dependency.package_id.clone()));
        }
        if let Some(version) = &dependency.minimum_version {
            if !valid_version(version) {
                return Err(ManifestError::InvalidPackageVersion(version.clone()));
            }
        }
    }
    Ok(())
}

/// Validate a complete enabled package set and return deterministic
/// dependency-first order. Lexical ordering breaks ties, so the same set
/// always mounts in the same order.
pub fn dependency_order<'a>(
    manifests: &'a [ContentManifest],
) -> Result<Vec<&'a str>, ManifestError> {
    let mut by_id = BTreeMap::new();
    for manifest in manifests {
        validate_manifest(manifest)?;
        if by_id.insert(manifest.package_id.as_str(), manifest).is_some() {
            return Err(ManifestError::DuplicatePackage(manifest.package_id.clone()));
        }
    }

    for manifest in manifests {
        for dep in &manifest.dependencies {
            let Some(installed) = by_id.get(dep.package_id.as_str()) else {
                return Err(ManifestError::MissingDependency(dep.package_id.clone()));
            };
            if let Some(required) = dep.minimum_version.as_deref() {
                if version_tuple(&installed.package_version) < version_tuple(required) {
                    return Err(ManifestError::DependencyVersionTooLow {
                        package_id: dep.package_id.clone(),
                        required: required.to_owned(),
                        actual: installed.package_version.clone(),
                    });
                }
            }
        }
    }

    let mut temporary = BTreeSet::new();
    let mut permanent = BTreeSet::new();
    let mut result = Vec::with_capacity(manifests.len());

    fn visit<'a>(
        id: &'a str,
        packages: &BTreeMap<&'a str, &'a ContentManifest>,
        temporary: &mut BTreeSet<&'a str>,
        permanent: &mut BTreeSet<&'a str>,
        result: &mut Vec<&'a str>,
    ) -> Result<(), ManifestError> {
        if permanent.contains(id) {
            return Ok(());
        }
        if !temporary.insert(id) {
            return Err(ManifestError::DependencyCycle(id.to_owned()));
        }
        let manifest = packages.get(id).expect("dependency existence checked");
        let mut dependencies: Vec<&str> =
            manifest.dependencies.iter().map(|d| d.package_id.as_str()).collect();
        dependencies.sort_unstable();
        for dependency in dependencies {
            visit(dependency, packages, temporary, permanent, result)?;
        }
        temporary.remove(id);
        permanent.insert(id);
        result.push(id);
        Ok(())
    }

    let mut ids: Vec<&str> = by_id.keys().copied().collect();
    ids.sort_unstable();
    for id in ids {
        visit(id, &by_id, &mut temporary, &mut permanent, &mut result)?;
    }
    Ok(result)
}

fn valid_token(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 96
        && value.bytes().all(|b| {
            b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.')
        })
}

fn valid_version(value: &str) -> bool {
    version_tuple(value).is_some()
}

/// Versions are intentionally limited to three numeric components. This is
/// sufficient for the current package schema and avoids pretending to support
/// full SemVer prerelease/build semantics.
fn version_tuple(value: &str) -> Option<[u64; 3]> {
    let mut parts = value.split('.');
    let mut parsed = [0_u64; 3];
    for slot in &mut parsed {
        let part = parts.next()?;
        if part.is_empty() || !part.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        *slot = part.parse().ok()?;
    }
    if parts.next().is_some() {
        return None;
    }
    Some(parsed)
}

fn valid_asset_id(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 192
        && value
            .split('/')
            .all(|part| !part.is_empty() && valid_token(part))
}

fn safe_relative_path(value: &str) -> bool {
    if value.is_empty() || value.starts_with('/') || value.starts_with('\\') {
        return false;
    }
    if value.contains('\\') || value.contains(':') || value.contains('\0') {
        return false;
    }
    value.split('/').all(|part| !part.is_empty() && part != "." && part != "..")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn package(id: &str, dependencies: &[&str]) -> ContentManifest {
        ContentManifest {
            schema_version: 1,
            package_id: id.into(),
            package_version: "1.0.0".into(),
            target_game: "recoil-1999".into(),
            dependencies: dependencies
                .iter()
                .map(|dep| Dependency {
                    package_id: (*dep).into(),
                    minimum_version: None,
                })
                .collect(),
            assets: vec![AssetOverride {
                asset_id: "texture/terrain/island_01".into(),
                kind: AssetKind::Texture,
                path: "assets/island_01.dds".into(),
                sha256: "a".repeat(64),
            }],
        }
    }

    #[test]
    fn validates_well_formed_data_package() {
        assert_eq!(validate_manifest(&package("terrain-pack", &[])), Ok(()));
    }

    #[test]
    fn rejects_path_traversal() {
        let mut item = package("bad-pack", &[]);
        item.assets[0].path = "../outside.bin".into();
        assert!(matches!(
            validate_manifest(&item),
            Err(ManifestError::UnsafeAssetPath(_))
        ));
    }

    #[test]
    fn rejects_duplicate_asset_ids() {
        let mut item = package("duplicate-pack", &[]);
        item.assets.push(item.assets[0].clone());
        assert!(matches!(
            validate_manifest(&item),
            Err(ManifestError::DuplicateAsset(_))
        ));
    }

    #[test]
    fn sorts_dependencies_before_dependents_deterministically() {
        let packages = vec![package("addon", &["base"]), package("base", &[])];
        assert_eq!(dependency_order(&packages).unwrap(), vec!["base", "addon"]);
    }

    #[test]
    fn rejects_duplicate_package_ids_with_specific_error() {
        let packages = vec![package("same", &[]), package("same", &[])];
        assert!(matches!(
            dependency_order(&packages),
            Err(ManifestError::DuplicatePackage(id)) if id == "same"
        ));
    }

    #[test]
    fn enforces_minimum_dependency_version() {
        let mut addon = package("addon", &["base"]);
        addon.dependencies[0].minimum_version = Some("1.2.0".into());
        let base = package("base", &[]);
        assert!(matches!(
            dependency_order(&[addon.clone(), base]),
            Err(ManifestError::DependencyVersionTooLow { package_id, required, actual })
                if package_id == "base" && required == "1.2.0" && actual == "1.0.0"
        ));

        let mut compatible_base = package("base", &[]);
        compatible_base.package_version = "1.2.0".into();
        assert_eq!(
            dependency_order(&[addon, compatible_base]).unwrap(),
            vec!["base", "addon"]
        );
    }

    #[test]
    fn rejects_missing_dependencies_and_cycles() {
        assert!(matches!(
            dependency_order(&[package("addon", &["missing"])]),
            Err(ManifestError::MissingDependency(_))
        ));
        assert!(matches!(
            dependency_order(&[package("alpha", &["beta"]), package("beta", &["alpha"])]),
            Err(ManifestError::DependencyCycle(_))
        ));
    }
}
