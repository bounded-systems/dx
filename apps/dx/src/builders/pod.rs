use anyhow::Result;
use serde_json::json;
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone)]
pub enum Mode {
    Pure,
    Impure,
}

impl Mode {
    pub fn as_str(&self) -> &'static str {
        match self {
            Mode::Pure => "pure",
            Mode::Impure => "impure",
        }
    }

    pub fn flake_args(&self) -> &'static [&'static str] {
        match self {
            Mode::Pure => &[],
            Mode::Impure => &["--impure"],
        }
    }
}

pub struct PodBuilder {
    pub flake_attr: String,
    pub mode: Mode,
    pub env_vars: HashMap<String, String>,
    pub workspace_dir: PathBuf,
}

impl PodBuilder {
    pub fn new(flake_attr: impl Into<String>, mode: Mode) -> Self {
        Self {
            flake_attr: flake_attr.into(),
            mode,
            env_vars: HashMap::new(),
            workspace_dir: std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")),
        }
    }

    pub fn validate_flake(&self) -> Result<()> {
        // Check flake.nix exists
        let flake_path = self.workspace_dir.join("flake.nix");
        if !flake_path.exists() {
            anyhow::bail!("No flake.nix found in workspace directory");
        }

        // TODO: Parse and validate flake.nix content when needed

        Ok(())
    }

    pub fn generate_devcontainer(&self) -> Result<()> {
        let devcontainer_dir = self.workspace_dir.join(".devcontainer");
        fs::create_dir_all(&devcontainer_dir)?;

        let image = self.env_vars.get("DX_NIX_IMAGE")
            .cloned()
            .unwrap_or_else(|| "ghcr.io/nixos/nix:latest".to_string());

        let devcontainer = json!({
            "name": self.workspace_dir.file_name()
                .and_then(|s| s.to_str())
                .unwrap_or("dx-devpod")
                .to_string(),
            "image": image,
            "workspaceFolder": "/work",
            "mounts": [
                {
                    "source": "${localWorkspaceFolder}",
                    "target": "/work",
                    "type": "bind",
                    "consistency": "cached"
                }
            ],
            "containerEnv": {
                "NIX_CONFIG": "experimental-features = nix-command flakes",
                "DX_STRICT_PATH": "1",
                "DX_NO_LOCK": "1",
                "DIRENV_LOG_FORMAT": "",
            },
            "customizations": {
                "vscode": {
                    "extensions": [
                        "jnoortheen.nix-ide",
                        "rust-lang.rust-analyzer"
                    ]
                }
            },
            "postCreateCommand": format!(
                "nix develop {} {} --no-write-lock-file --accept-flake-config -c true",
                self.flake_attr,
                if matches!(self.mode, Mode::Impure) { "--impure" } else { "" }
            ),
            "overrideCommand": false
        });

        let json_content = serde_json::to_string_pretty(&devcontainer)?;
        fs::write(devcontainer_dir.join("devcontainer.json"), json_content)?;

        Ok(())
    }

    pub fn build(&self) -> Result<()> {
        // 1. Validate flake.nix
        self.validate_flake()?;

        // 2. Generate or update devcontainer.json
        self.generate_devcontainer()?;

        // 3. Find DevPod binary
        let devpod = crate::scopes::pod::find_binary("devpod")
            .ok_or_else(|| anyhow::anyhow!("DevPod binary not found"))?;

        // 4. Find Docker binary (required by DevPod)
        let docker = crate::scopes::pod::find_binary("docker")
            .ok_or_else(|| anyhow::anyhow!("Docker binary not found (required by DevPod)"))?;

        // 5. Build environment variables
        let mut cmd_env = std::collections::HashMap::new();
        let docker_dir = Path::new(&docker).parent()
            .ok_or_else(|| anyhow::anyhow!("Failed to determine Docker binary directory"))?;
        cmd_env.insert(
            "PATH".to_string(),
            format!(
                "{}{}{}",
                docker_dir.display(),
                std::path::MAIN_SEPARATOR,
                std::env::var("PATH").unwrap_or_default()
            )
        );

        // 6. Build and start DevPod workspace
        let mut cmd = std::process::Command::new(&devpod);
        cmd.args(["up", ".", "--provider", "docker"]);
        cmd.envs(cmd_env);
        cmd.stdin(std::process::Stdio::inherit())
            .stdout(std::process::Stdio::inherit())
            .stderr(std::process::Stdio::inherit());

        let status = cmd.status()?;
        if !status.success() {
            anyhow::bail!("Failed to build DevPod workspace");
        }

        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use tempfile::TempDir;

    #[test]
    fn test_generate_devcontainer() -> Result<()> {
        let temp_dir = TempDir::new()?;
        
        // Create flake.nix
        fs::write(
            temp_dir.path().join("flake.nix"),
            "{ inputs = {}; outputs = {}; }"
        )?;

        let builder = PodBuilder {
            flake_attr: ".#pure".into(),
            mode: Mode::Pure,
            env_vars: HashMap::new(),
            workspace_dir: temp_dir.path().to_path_buf(),
        };

        builder.generate_devcontainer()?;

        // Verify devcontainer.json exists and is valid
        let devcontainer_path = temp_dir.path().join(".devcontainer/devcontainer.json");
        assert!(devcontainer_path.exists());

        let content = fs::read_to_string(devcontainer_path)?;
        let json: serde_json::Value = serde_json::from_str(&content)?;

        assert!(json.get("image").is_some());
        assert!(json.get("workspaceFolder").is_some());
        assert!(json.get("postCreateCommand").is_some());

        Ok(())
    }

    #[test]
    fn test_flake_validation() -> Result<()> {
        let temp_dir = TempDir::new()?;
        let builder = PodBuilder {
            flake_attr: ".#pure".into(),
            mode: Mode::Pure,
            env_vars: HashMap::new(),
            workspace_dir: temp_dir.path().to_path_buf(),
        };

        // Should fail without flake.nix
        assert!(builder.validate_flake().is_err());

        // Should succeed with flake.nix
        fs::write(
            temp_dir.path().join("flake.nix"),
            "{ inputs = {}; outputs = {}; }"
        )?;
        assert!(builder.validate_flake().is_ok());

        Ok(())
    }

    #[test]
    fn test_mode_flake_args() {
        assert!(Mode::Pure.flake_args().is_empty());
        assert_eq!(Mode::Impure.flake_args(), &["--impure"]);
    }
}
