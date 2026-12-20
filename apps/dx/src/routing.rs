use crate::errors::{DxError, Result};
use crate::xdg_paths::{DxPaths, ExtensionDir};

/// Parsed command specification
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommandSpec {
    pub extension: String,
    pub command: String,
}

impl CommandSpec {
    /// Parse a command specification from a string
    ///
    /// Examples:
    /// - "setup" -> CommandSpec { extension: "core", command: "setup" }
    /// - "env:report" -> CommandSpec { extension: "core", command: "env:report" }
    /// - "services:gitea:up" -> CommandSpec { extension: "services", command: "gitea:up" }
    pub fn parse(input: &str) -> Result<Self> {
        if input.is_empty() {
            return Err(DxError::no_command_provided());
        }

        if let Some((potential_ext, cmd)) = input.split_once(':') {
            // Format: ext:cmd
            if potential_ext.is_empty() || cmd.is_empty() {
                return Err(DxError::invalid_command_spec(input));
            }

            // Check if this looks like a known extension by checking common patterns
            // Core commands can have colons (like env:report)
            // Known non-core extensions: services, docker, etc.
            if is_known_extension(potential_ext) {
                Ok(Self {
                    extension: potential_ext.to_string(),
                    command: cmd.to_string(),
                })
            } else {
                // Treat the whole thing as a core command
                Ok(Self {
                    extension: "core".to_string(),
                    command: input.to_string(),
                })
            }
        } else {
            // Format: cmd (implicit core extension)
            Ok(Self {
                extension: "core".to_string(),
                command: input.to_string(),
            })
        }
    }

    /// Format as a display string
    pub fn display(&self) -> String {
        if self.extension == "core" {
            self.command.clone()
        } else {
            format!("{}:{}", self.extension, self.command)
        }
    }
}

/// Check if a string is a known non-core extension name
/// This helps disambiguate between "ext:cmd" and "core_cmd:with:colons"
fn is_known_extension(name: &str) -> bool {
    // First try to check if the extension actually exists
    if let Ok(dx_paths) = DxPaths::new() {
        // Check XDG config location
        let config_ext_dir = ExtensionDir::new(dx_paths.config_ext_dir(name));
        if config_ext_dir.exists() {
            return true;
        }

        // Check repo-local location
        let repo_ext_dir = ExtensionDir::new(dx_paths.repo_local_ext_dir(name));
        if repo_ext_dir.exists() {
            return true;
        }
    }

    // Fallback: hardcoded list of common extension patterns
    // This handles the case where extensions aren't installed yet
    matches!(
        name,
        "services" | "docker" | "git" | "nix" | "cargo" | "npm" | "python"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_core_command() {
        let spec = CommandSpec::parse("setup").unwrap();
        assert_eq!(spec.extension, "core");
        assert_eq!(spec.command, "setup");
        assert_eq!(spec.display(), "setup");
    }

    #[test]
    fn test_parse_core_command_with_colons() {
        let spec = CommandSpec::parse("env:report").unwrap();
        assert_eq!(spec.extension, "core");
        assert_eq!(spec.command, "env:report");
        assert_eq!(spec.display(), "env:report");
    }

    #[test]
    fn test_parse_extension_command() {
        let spec = CommandSpec::parse("services:gitea:up").unwrap();
        assert_eq!(spec.extension, "services");
        assert_eq!(spec.command, "gitea:up");
        assert_eq!(spec.display(), "services:gitea:up");
    }

    #[test]
    fn test_parse_empty_input() {
        let result = CommandSpec::parse("");
        assert!(result.is_err());
        if let Err(err) = result {
            assert!(matches!(err.code, crate::errors::DxErrorCode::DXE1011));
        }
    }

    #[test]
    fn test_parse_invalid_spec() {
        let result = CommandSpec::parse(":");
        assert!(result.is_err());

        let result = CommandSpec::parse("ext:");
        assert!(result.is_err());

        let result = CommandSpec::parse(":cmd");
        assert!(result.is_err());
    }
}
