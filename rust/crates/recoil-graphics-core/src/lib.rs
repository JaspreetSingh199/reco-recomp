pub mod mod_manifest;

use serde::{Deserialize, Serialize};
use std::{fmt, str::FromStr};
use thiserror::Error;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum BackendKind {
    LegacyGpu3d,
    D7vk,
    Dxvk,
}

impl fmt::Display for BackendKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::LegacyGpu3d => "legacy-gpu3d",
            Self::D7vk => "d7vk",
            Self::Dxvk => "dxvk",
        })
    }
}

impl FromStr for BackendKind {
    type Err = BackendConfigError;
    fn from_str(value: &str) -> Result<Self, Self::Err> {
        match value {
            "legacy-gpu3d" => Ok(Self::LegacyGpu3d),
            "d7vk" => Ok(Self::D7vk),
            "dxvk" => Ok(Self::Dxvk),
            other => Err(BackendConfigError::UnknownBackend(other.into())),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct BackendConfig {
    pub backend: BackendKind,
    pub provider_dir: Option<String>,
    pub allow_legacy_fallback: bool,
    pub diagnostics: bool,
}

impl Default for BackendConfig {
    fn default() -> Self {
        Self {
            backend: BackendKind::LegacyGpu3d,
            provider_dir: None,
            allow_legacy_fallback: false,
            diagnostics: false,
        }
    }
}

#[derive(Debug, Error, PartialEq, Eq)]
pub enum BackendConfigError {
    #[error("unknown backend '{0}'; expected legacy-gpu3d, d7vk, or dxvk")]
    UnknownBackend(String),
    #[error("D7VK is registered but not integrated: ABI and capability checks are pending")]
    D7vkNotIntegrated,
    #[error("DXVK is registered but requires an older-API translation bridge")]
    DxvkBridgeRequired,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProviderAvailability {
    Integrated,
    Planned,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ProviderDescriptor {
    pub kind: BackendKind,
    pub availability: ProviderAvailability,
    pub note: &'static str,
}

pub const PROVIDERS: &[ProviderDescriptor] = &[
    ProviderDescriptor {
        kind: BackendKind::LegacyGpu3d,
        availability: ProviderAvailability::Integrated,
        note: "Existing pcrecomp gpu3d/d3d6 path, Direct3D 5-shaped shim on D3D11.",
    },
    ProviderDescriptor {
        kind: BackendKind::D7vk,
        availability: ProviderAvailability::Planned,
        note: "D7VK provider; DirectDraw/older Direct3D adapter remains to be implemented.",
    },
    ProviderDescriptor {
        kind: BackendKind::Dxvk,
        availability: ProviderAvailability::Planned,
        note: "DXVK provider; requires an explicit DDraw/D3D2-to-D3D9 bridge.",
    },
];

/// Validate a request without silently switching to a different provider.
pub fn validate_selection(kind: BackendKind) -> Result<(), BackendConfigError> {
    match kind {
        BackendKind::LegacyGpu3d => Ok(()),
        BackendKind::D7vk => Err(BackendConfigError::D7vkNotIntegrated),
        BackendKind::Dxvk => Err(BackendConfigError::DxvkBridgeRequired),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_backend_names() {
        assert_eq!("d7vk".parse::<BackendKind>().unwrap(), BackendKind::D7vk);
        assert_eq!("dxvk".parse::<BackendKind>().unwrap(), BackendKind::Dxvk);
        assert_eq!("legacy-gpu3d".parse::<BackendKind>().unwrap(), BackendKind::LegacyGpu3d);
    }

    #[test]
    fn unknown_backend_is_rejected() {
        assert!(matches!(
            "opengl".parse::<BackendKind>(),
            Err(BackendConfigError::UnknownBackend(_))
        ));
    }

    #[test]
    fn only_legacy_provider_is_initially_available() {
        assert_eq!(validate_selection(BackendKind::LegacyGpu3d), Ok(()));
        assert_eq!(validate_selection(BackendKind::D7vk), Err(BackendConfigError::D7vkNotIntegrated));
        assert_eq!(validate_selection(BackendKind::Dxvk), Err(BackendConfigError::DxvkBridgeRequired));
    }

    #[test]
    fn config_round_trips() {
        let input = BackendConfig {
            backend: BackendKind::D7vk,
            provider_dir: Some("graphics/providers".into()),
            allow_legacy_fallback: true,
            diagnostics: true,
        };
        let encoded = serde_json::to_string(&input).unwrap();
        let output: BackendConfig = serde_json::from_str(&encoded).unwrap();
        assert_eq!(input, output);
    }
}
