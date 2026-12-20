//! Build metadata embedded in the dx binary

use serde::{Deserialize, Serialize};

/// Build information embedded at compile time
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BuildInfo {
    pub pkg_version: String,
    pub flake_rev: Option<String>,
    pub build_time: Option<String>,
    pub system: String,
}

impl BuildInfo {
    /// Get build information from environment variables set by Nix
    pub fn current() -> Self {
        let pkg_version = env!("CARGO_PKG_VERSION").to_string();

        let flake_rev = option_env!("DX_FLAKE_REV").map(|s| s.to_string());
        let build_time = option_env!("DX_BUILD_TIME_UTC").map(|s| s.to_string());

        let system = current_system();

        Self {
            pkg_version,
            flake_rev,
            build_time,
            system,
        }
    }

    /// Print version information in human-readable format
    pub fn print_human(&self) {
        println!("dx {}", self.pkg_version);

        if let Some(rev) = &self.flake_rev {
            println!("git revision: {}", rev);
        }

        if let Some(time) = &self.build_time {
            println!("build time: {}", time);
        }

        println!("system: {}", self.system);
    }

    /// Print version information in JSON format
    pub fn print_json(&self) -> Result<(), serde_json::Error> {
        let json = serde_json::to_string_pretty(self)?;
        println!("{}", json);
        Ok(())
    }
}

/// Get current system architecture string (matches dx-updater's logic)
fn current_system() -> String {
    let triple = target_lexicon::HOST;
    match (triple.architecture, triple.operating_system) {
        (target_lexicon::Architecture::X86_64, target_lexicon::OperatingSystem::Linux) => {
            "x86_64-linux".to_string()
        }
        (target_lexicon::Architecture::Aarch64(_), target_lexicon::OperatingSystem::Linux) => {
            "aarch64-linux".to_string()
        }
        (target_lexicon::Architecture::X86_64, target_lexicon::OperatingSystem::MacOSX { .. }) => {
            "x86_64-darwin".to_string()
        }
        (
            target_lexicon::Architecture::Aarch64(_),
            target_lexicon::OperatingSystem::MacOSX { .. },
        ) => "aarch64-darwin".to_string(),
        _ => format!("{}", triple),
    }
}
