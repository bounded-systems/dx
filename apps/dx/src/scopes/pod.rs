use crate::errors::{DxError, Result};
use clap::Args;
use serde_json::json;
use shell_escape::unix::escape;
use std::env;
use std::process::Command;
use std::{fs, path::Path};

const ALREADY_IN_POD: &str =
    "[dx] Already in pod. Set DX_ALLOW_NESTED=1 to start another one inside it.";

// Pod environment detection helpers
fn detect_active_pod() -> bool {
    std::env::var("DX_POD_ACTIVE").is_ok()
}

fn detect_switch_mode() -> bool {
    std::env::var("DX_SWITCH").is_ok()
}

fn detect_nested_allowed() -> bool {
    std::env::var("DX_ALLOW_NESTED")
        .map(|v| v == "1")
        .unwrap_or(false)
}

fn detect_autoswitch_disabled() -> bool {
    std::env::var("DX_DISABLE_AUTOSWITCH")
        .map(|v| v == "1")
        .unwrap_or(false)
}

/// Pod scope: containerized development shell management
/// Covers flake-based DevPods, Docker/Podman containers, and DevContainer integration

#[derive(Args, Debug)]
pub struct Run {
    /// devShell attribute to enter
    #[arg(long, default_value = ".#pure")]
    pub attr: String,

    /// Use pure shell (no host environment)
    #[arg(long)]
    pub pure: bool,

    /// Use impure shell (default)
    #[arg(long, conflicts_with = "pure")]
    pub impure: bool,

    /// Shell profile to enter
    #[arg(long)]
    pub profile: Option<String>,

    /// Container backend to use
    #[arg(long, value_parser = ["auto", "devpod", "docker", "podman"], default_value = "auto")]
    pub backend: String,

    /// Container image override (docker/podman only)
    #[arg(long)]
    pub image: Option<String>,

    /// Auto-stash dirty git tree before pod entry (WIP mode)
    #[arg(long)]
    pub wip: bool,

    /// Fail if git tree is dirty (strict mode)
    #[arg(long)]
    pub strict: bool,

    /// Emit Warp auto-warpify hook on pod entry (no dotfile changes)
    #[arg(long)]
    pub warpify: bool,

    /// Command to run in the pod after entering (pass after `--`)
    #[arg(last = true)]
    pub args: Vec<String>,
}

/// Container runtime detection and abstraction
#[derive(Debug, Clone, Copy)]
enum Runtime {
    Docker,
    Podman,
}

impl Runtime {
    fn binary(&self) -> &'static str {
        match self {
            Runtime::Docker => "docker",
            Runtime::Podman => "podman",
        }
    }
}

/// Test if a binary works by running a version/help command
fn test_binary_works(binary_path: &str, binary_name: &str) -> bool {
    // Different binaries have different ways to check if they work
    let test_args = match binary_name {
        "devpod" => vec!["version"], // devpod uses 'version' command
        _ => vec!["--version"],      // most binaries use --version flag
    };

    Command::new(binary_path)
        .args(test_args)
        .output()
        .map(|output| output.status.success())
        .unwrap_or(false)
}

/// Check if a binary is available by testing paths in priority order and return the path if found
fn find_binary(binary_name: &str) -> Option<String> {
    // Define search paths in priority order: Nix-installed tools first, then system paths
    let search_paths = [
        // Nix profile paths (highest priority)
        format!(
            "{}/.nix-profile/bin/{}",
            std::env::var("HOME").unwrap_or_default(),
            binary_name
        ),
        format!("/nix/var/nix/profiles/default/bin/{}", binary_name),
        // System paths (lower priority)
        format!("/usr/bin/{}", binary_name),
        format!("/usr/local/bin/{}", binary_name),
        format!("/opt/homebrew/bin/{}", binary_name),
        format!("/snap/bin/{}", binary_name),
    ];

    // First try running the binary directly (if it's in PATH)
    if test_binary_works(binary_name, binary_name) {
        return Some(binary_name.to_string());
    }

    // Try each path in priority order
    for path in &search_paths {
        if std::path::Path::new(path).is_file() {
            // Test if the binary actually works
            if test_binary_works(path, binary_name) {
                return Some(path.clone());
            }
        }
    }

    None
}

/// Check if a binary is available by testing common paths
fn is_binary_available(binary_name: &str) -> bool {
    find_binary(binary_name).is_some()
}

/// Detect available container runtime
fn detect_runtime(preferred: Option<Runtime>) -> Result<Runtime> {
    if let Some(runtime) = preferred {
        // Verify preferred runtime is available
        let binary = runtime.binary();
        if is_binary_available(binary) {
            Ok(runtime)
        } else {
            Err(DxError::new(
                crate::errors::DxErrorCode::DXE1001,
                format!(
                    "{} is not available. Please install {} or use a different backend.",
                    binary, binary
                ),
            ))
        }
    } else {
        // Auto-detect: prefer podman > docker (Nix-first approach)
        if is_binary_available("podman") {
            Ok(Runtime::Podman)
        } else if is_binary_available("docker") {
            Ok(Runtime::Docker)
        } else {
            Err(DxError::new(
                crate::errors::DxErrorCode::DXE1001,
                "No container runtime found. Please install Podman or Docker (preferably via Nix).",
            ))
        }
    }
}

impl Run {
    pub fn exec(self) -> Result<()> {
        let pod_type = if self.pure { "pure" } else { "impure" };
        eprintln!("🐳 Entering {} development pod...", pod_type);

        // Handle git WIP/strict modes before container launch
        self.handle_git_state()?;

        // Get current system and resolve flake attribute
        let system = crate::nix::NixUtil::current_system()?;
        let attr = self.resolve_flake_attr(&system);

        if let Some(profile) = &self.profile {
            eprintln!("📋 Using profile: {}", profile);
        }

        // Determine backend and execute
        match self.backend.as_str() {
            "devpod" => self.run_devpod_backend(&attr),
            "docker" => self.run_container_backend(&attr, Runtime::Docker),
            "podman" => self.run_container_backend(&attr, Runtime::Podman),
            "auto" => {
                // Auto-detect backend preference
                if self.is_devpod_preferred()? {
                    self.run_devpod_backend(&attr)
                } else {
                    let runtime = detect_runtime(None)?;
                    self.run_container_backend(&attr, runtime)
                }
            }
            unknown => Err(DxError::new(
                crate::errors::DxErrorCode::DXE1010,
                format!(
                    "Unknown backend: {}. Use: auto, devpod, docker, podman",
                    unknown
                ),
            )),
        }
    }

    /// Resolve flake attribute based on profile/attr configuration (mirrors shell.rs logic)
    fn resolve_flake_attr(&self, system: &str) -> String {
        if let Some(profile) = &self.profile {
            format!(".#devShells.{}.{}", system, profile)
        } else if self.pure {
            format!(".#devShells.{}.pure", system)
        } else {
            // For non-pure/non-profile, check if attr is a simple shell name or full path
            if self.attr.starts_with(".#") {
                self.attr.clone()
            } else {
                format!(".#devShells.{}.{}", system, self.attr)
            }
        }
    }

    /// Handle git state based on wip/strict modes
    fn handle_git_state(&self) -> Result<()> {
        // Check if we're in a git repository
        if !self.is_git_repo()? {
            return Ok(());
        }

        // Check if there are uncommitted changes
        if !self.has_uncommitted_changes()? {
            return Ok(());
        }

        if self.strict {
            return Err(DxError::new(
                crate::errors::DxErrorCode::DXE1001,
                "Git tree is dirty (strict mode). Options:\n  \
                 • Commit changes: git add -A && git commit -m 'WIP'\n  \
                 • Remove --strict flag\n  \
                 • Use --wip to auto-stash",
            ));
        } else if self.wip {
            eprintln!("⚠️  Uncommitted git changes detected");
            eprintln!("📦 Auto-stashing changes before pod entry (DX contract requirement)...");

            // Create a timestamped stash
            let timestamp = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_secs();
            let stash_msg = format!("dx-auto-stash-pod-{}", timestamp);

            // Stash both staged and unstaged changes
            self.git_stash(&stash_msg)?;

            eprintln!("✅ Changes stashed as: {}", stash_msg);
            eprintln!("💡 To restore later: git stash pop");
        }

        Ok(())
    }

    /// Check if current directory is a git repository
    fn is_git_repo(&self) -> Result<bool> {
        let output = Command::new("git")
            .args(["rev-parse", "--is-inside-work-tree"])
            .output();

        match output {
            Ok(output) => Ok(output.status.success()),
            Err(_) => Ok(false), // git not available or not a repo
        }
    }

    /// Check if there are uncommitted changes (staged or unstaged)
    fn has_uncommitted_changes(&self) -> Result<bool> {
        let output = Command::new("git")
            .args(["status", "--porcelain"])
            .output()
            .map_err(|e| {
                DxError::new(
                    crate::errors::DxErrorCode::DXE1010,
                    format!("Failed tocheck git status: {}", e),
                )
            })?;

        if !output.status.success() {
            return Err(DxError::new(
                crate::errors::DxErrorCode::DXE1010,
                "Git status check failed",
            ));
        }

        let status_output = String::from_utf8_lossy(&output.stdout);
        Ok(!status_output.trim().is_empty())
    }

    /// Create a git stash with the given message
    fn git_stash(&self, message: &str) -> Result<()> {
        let output = Command::new("git")
            .args(["stash", "push", "-u", "-m", message])
            .output()
            .map_err(|e| {
                DxError::new(
                    crate::errors::DxErrorCode::DXE1010,
                    format!("Failed tocreate git stash: {}", e),
                )
            })?;

        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            return Err(DxError::new(
                crate::errors::DxErrorCode::DXE1010,
                format!("Git stash failed: {}", stderr),
            ));
        }

        Ok(())
    }

    /// Check if devpod should be preferred over container runtimes
    fn is_devpod_preferred(&self) -> Result<bool> {
        // Check if devpod is available
        if is_binary_available("devpod") {
            // devpod is available, prefer it if .devcontainer exists or can be generated
            let devcontainer_path = std::path::Path::new(".devcontainer/devcontainer.json");
            return Ok(devcontainer_path.exists() || std::path::Path::new("flake.nix").exists());
        }

        Ok(false)
    }

    /// Generate devcontainer.json configuration for DevPod use
    fn generate_devcontainer(&self, attr: &str, image: &str) -> Result<()> {
        // Create .devcontainer directory if it doesn't exist
        fs::create_dir_all(".devcontainer").map_err(|e| {
            DxError::new(
                crate::errors::DxErrorCode::DXE1001,
                format!("Failed tocreate .devcontainer directory: {}", e),
            )
        })?;

        // Create devcontainer.json with flake integration
        let devcontainer = json!({
            "name": Path::new(".").canonicalize()
                .map_err(|e| DxError::new(
                    crate::errors::DxErrorCode::DXE1001,
                    format!("Failed toresolve current directory: {}", e)
                ))?
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or("dx-devpod")
                .to_string(),
            "image": image,
            "workspaceFolder": "/work",
            "mounts": [],
            "containerEnv": {
                "NIX_CONFIG": "experimental-features = nix-command flakes",
                "DX_STRICT_PATH": "1",
                "DX_NO_LOCK": "1",
            },
            "customizations": {
                "vscode": {
                    "extensions": [
                        "jnoortheen.nix-ide",
                        "rust-lang.rust-analyzer"
                    ]
                }
            },
            "postCreateCommand": format!("nix develop {} {} --no-write-lock-file --accept-flake-config -c true",
                attr,
                if self.pure { "" } else { "--impure" }
            ),
            "overrideCommand": false
        });

        // Write devcontainer.json
        let json_content = serde_json::to_string_pretty(&devcontainer).map_err(|e| {
            DxError::new(
                crate::errors::DxErrorCode::DXE1001,
                format!("Failed toserialize devcontainer.json: {}", e),
            )
        })?;

        fs::write(".devcontainer/devcontainer.json", json_content).map_err(|e| {
            DxError::new(
                crate::errors::DxErrorCode::DXE1001,
                format!("Failed towrite devcontainer.json: {}", e),
            )
        })?;

        eprintln!("✅ Generated .devcontainer/devcontainer.json");
        Ok(())
    }

    /// Run using DevPod backend
    /// Switch to a new pod by replacing the current process
    /// Uses execve on Unix platforms to avoid incrementing pod depth.
    /// On Windows (non-unix), falls back to spawn + wait + exit.
    fn exec_switch(&self, attr: &str) -> Result<()> {
        use std::os::unix::process::CommandExt;

        // Find devpod binary
        let devpod_bin = find_binary("devpod").ok_or_else(|| {
            DxError::new(
                crate::errors::DxErrorCode::DXE1001,
                "DevPod is not available. Please install DevPod or use a different backend.",
            )
        })?;

        // Build devpod command that will replace the current process
        let mut cmd = std::process::Command::new(&devpod_bin);
        cmd.args(["up", ".", "--provider", "docker"]);

        // Mark this as an intentional switch to avoid recursion
        cmd.env("DX_SWITCH", "1");

        // When switching, we explicitly don't want nesting
        cmd.env_remove("DX_ALLOW_NESTED");

        // Add DX_POD_ACTIVE marker
        cmd.env("DX_POD_ACTIVE", "1");

        // Ensure all stdio is inherited
        cmd.stdin(std::process::Stdio::inherit())
            .stdout(std::process::Stdio::inherit())
            .stderr(std::process::Stdio::inherit());

        // Execute the replace
        #[cfg(unix)]
        {
            // On Unix, use execve to replace the current process
            let err = cmd.exec();
            // Only reached on error
            Err(DxError::new(
                crate::errors::DxErrorCode::DXE1001,
                format!("Failed to replace current pod: {:?}", err),
            ))
        }

        #[cfg(not(unix))]
        {
            // On non-Unix platforms, fall back to spawn + wait + exit
            let status = cmd.spawn()?.wait()?;
            std::process::exit(status.code().unwrap_or(1));
        }
    }

    fn run_devpod_backend(&self, attr: &str) -> Result<()> {
        // Check if devpod is available
        let devpod_bin = find_binary("devpod").ok_or_else(|| {
            DxError::new(
                crate::errors::DxErrorCode::DXE1001,
                "DevPod is not available. Please install DevPod or use a different backend.",
            )
        })?;

        eprintln!("🚀 Using DevPod backend");

        // Nesting skips the switching logic and starts the workspace below
        if detect_nested_allowed() {
            eprintln!("[dx:debug] Nested pods explicitly allowed via DX_ALLOW_NESTED=1");
        } else if detect_active_pod() {
            let interactive = self.args.is_empty();
            let pod_switch = !detect_autoswitch_disabled();

            if pod_switch && interactive {
                eprintln!("🔄 Switching pod (auto)");
                return self.exec_switch(attr);
            } else if interactive {
                eprintln!("{ALREADY_IN_POD}");
                return Ok(());
            }
        }

        // Create or update devcontainer.json if needed
        let devcontainer_path = Path::new(".devcontainer/devcontainer.json");
        let image = self.image.clone().unwrap_or_else(|| {
            env::var("DX_NIX_IMAGE").unwrap_or_else(|_| "ghcr.io/nixos/nix:latest".to_string())
        });

        if !devcontainer_path.exists() {
            self.generate_devcontainer(attr, &image)?;
        }

        // Ensure Docker is in PATH for the agent
        let docker_bin = find_binary("docker").ok_or_else(|| {
            DxError::new(
                crate::errors::DxErrorCode::DXE1001,
                "Docker is required for DevPod. Please install Docker.",
            )
        })?;

        let docker_dir = Path::new(&docker_bin).parent().ok_or_else(|| {
            DxError::new(
                crate::errors::DxErrorCode::DXE1001,
                "Failed to determine Docker binary directory.",
            )
        })?;

        let mut cmd_env = std::collections::HashMap::new();
        cmd_env.insert(
            "PATH",
            format!(
                "{}{}{}",
                docker_dir.display(),
                std::path::MAIN_SEPARATOR,
                env::var("PATH").unwrap_or_default()
            ),
        );

        // Up the workspace first if running command
        if !self.args.is_empty() {
            eprintln!("📦 Starting DevPod workspace...");
            let mut up_cmd = Command::new(&devpod_bin);
            up_cmd.args(["up", ".", "--provider", "docker"]);
            up_cmd.envs(cmd_env.clone());

            let status = up_cmd.status().map_err(|e| {
                DxError::new(
                    crate::errors::DxErrorCode::DXE1001,
                    format!("Failed to start DevPod workspace: {}", e),
                )
            })?;

            if !status.success() {
                return Err(DxError::new(
                    crate::errors::DxErrorCode::DXE1001,
                    "Failed to start DevPod workspace.",
                ));
            }

            // Run command in workspace
            eprintln!("🚀 Running command in workspace...");
            let mut exec_cmd = Command::new(&devpod_bin);
            exec_cmd.args(["up", ".", "--command"]);
            exec_cmd.args(&self.args);
            exec_cmd.envs(cmd_env);

            let status = exec_cmd.status().map_err(|e| {
                DxError::new(
                    crate::errors::DxErrorCode::DXE1001,
                    format!("Failed to execute command in DevPod: {}", e),
                )
            })?;

            if !status.success() {
                eprintln!("⚠️  Command exited with non-zero status");
            } else {
                eprintln!("✅ Command completed successfully");
            }
        } else {
            // Interactive mode - just up with defaults
            eprintln!("🔄 Starting interactive DevPod session...");
            let mut cmd = Command::new(&devpod_bin);
            cmd.args(["up", ".", "--provider", "docker"]);
            cmd.envs(cmd_env);

            let status = cmd.status().map_err(|e| {
                DxError::new(
                    crate::errors::DxErrorCode::DXE1001,
                    format!("Failed to start DevPod session: {}", e),
                )
            })?;

            if !status.success() {
                return Err(DxError::new(
                    crate::errors::DxErrorCode::DXE1001,
                    "Failed to start DevPod session.",
                ));
            }

            eprintln!("✅ Interactive DevPod session ready");
        }

        Ok(())
    }

    /// Run using Docker/Podman container backend
    fn run_container_backend(&self, attr: &str, runtime: Runtime) -> Result<()> {
        let runtime_name = runtime.binary();
        eprintln!("🚀 Using {} backend", runtime_name);

        // Find the full path to the runtime binary
        let runtime_bin = find_binary(runtime_name).ok_or_else(|| {
            DxError::new(
                crate::errors::DxErrorCode::DXE1001,
                format!(
                    "{} is not available. Please install {} or use a different backend.",
                    runtime_name, runtime_name
                ),
            )
        })?;

        // Determine container image
        let image = self.image.clone().unwrap_or_else(|| {
            env::var("DX_NIX_IMAGE").unwrap_or_else(|_| "ghcr.io/nixos/nix:latest".to_string())
        });

        // Get current working directory for mounting and convert to absolute canonical path
        let current_dir = env::current_dir()
            .map_err(|e| {
                DxError::new(
                    crate::errors::DxErrorCode::DXE1001,
                    format!("Failed toget current directory: {}", e),
                )
            })?
            .canonicalize()
            .map_err(|e| {
                DxError::new(
                    crate::errors::DxErrorCode::DXE1001,
                    format!("Failed tocanonicalize path: {}", e),
                )
            })?;

        // Build container run command
        let mut cmd = Command::new(&runtime_bin);
        cmd.args(["run", "--rm"]);

        // Interactive mode if no args
        if self.args.is_empty() {
            cmd.args(["-it"]);
        }

        // Mount current directory to /work
        cmd.arg("-v");
        cmd.arg(format!("{}:/work", current_dir.display()));
        cmd.args(["-w", "/work"]);

        // Set environment variables for DX contract
        cmd.args([
            "-e",
            "NIX_CONFIG=experimental-features = nix-command flakes",
        ]);
        cmd.args(["-e", "DX_STRICT_PATH=1"]);
        cmd.args(["-e", "DX_NO_LOCK=1"]);

        // Try to preserve file ownership
        if let (Ok(uid_output), Ok(gid_output)) = (
            Command::new("id").arg("-u").output(),
            Command::new("id").arg("-g").output(),
        ) {
            if let (Ok(uid), Ok(gid)) = (
                String::from_utf8(uid_output.stdout),
                String::from_utf8(gid_output.stdout),
            ) {
                let uid = uid.trim();
                let gid = gid.trim();
                cmd.args(["-e", &format!("HOST_UID={}", uid)]);
                cmd.args(["-e", &format!("HOST_GID={}", gid)]);
                // Some images support user mapping
                cmd.args(["-u", &format!("{}:{}", uid, gid)]);
            }
        }

        // Use the specified image
        cmd.arg(&image);

        // Build nix develop command
        let mut nix_args = vec![
            "nix",
            "develop",
            attr,
            "--no-write-lock-file",
            "--accept-flake-config",
        ];

        // Add impure flag if needed
        if self.impure || !self.pure {
            nix_args.push("--impure");
        }

        if self.args.is_empty() {
            // Interactive shell
            nix_args.extend_from_slice(&["-c", "bash"]);
        } else {
            // Run specific command
            nix_args.push("-c");
            nix_args.extend(self.args.iter().map(|s| s.as_str()));
        }

        // Apply sterile environment and execute nix develop
        let sterile_env = format!(
            "env -i HOME=/root PATH=/bin:/usr/local/bin:/usr/bin:/nix/profile/bin:/nix/var/nix/profiles/default/bin NIX_CONFIG='experimental-features = nix-command flakes' {}",
            nix_args.iter()
                .map(|arg| escape(std::borrow::Cow::Borrowed(arg)).to_string())
                .collect::<Vec<_>>()
                .join(" ")
        );

        cmd.args(["sh", "-c", &sterile_env]);

        eprintln!("   Executing: {} run --rm {} {}", runtime_bin, &image, attr);

        // Execute the container
        let mut child = cmd.spawn().map_err(|e| {
            DxError::new(
                crate::errors::DxErrorCode::DXE1001,
                format!("Failed to spawn {} run: {}", runtime_bin, e),
            )
        })?;

        // Wait for the container to finish
        let exit_status = child.wait().map_err(|e| {
            DxError::new(
                crate::errors::DxErrorCode::DXE1001,
                format!("Failed to wait for container: {}", e),
            )
        })?;

        if !exit_status.success() {
            let exit_code = exit_status.code().unwrap_or(1);
            eprintln!("   Container exited with code: {}", exit_code);

            // Don't treat container exit codes as errors - just report them (same as container.rs)
            if exit_code != 0 {
                eprintln!("⚠️  Container command completed with non-zero exit code");
            }
        } else {
            eprintln!("✅ Container completed successfully");
        }

        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_flake_attr_resolution_with_profile() {
        let run = Run {
            attr: ".#pure".to_string(),
            pure: false,
            impure: false,
            profile: Some("dev".to_string()),
            backend: "auto".to_string(),
            image: None,
            wip: false,
            strict: false,
            warpify: false,
            args: vec![],
        };

        let system = "x86_64-linux";
        let resolved = run.resolve_flake_attr(system);
        assert_eq!(resolved, ".#devShells.x86_64-linux.dev");
    }

    #[test]
    fn test_flake_attr_resolution_pure() {
        let run = Run {
            attr: ".#pure".to_string(),
            pure: true,
            impure: false,
            profile: None,
            backend: "auto".to_string(),
            image: None,
            wip: false,
            strict: false,
            warpify: false,
            args: vec![],
        };

        let system = "aarch64-darwin";
        let resolved = run.resolve_flake_attr(system);
        assert_eq!(resolved, ".#devShells.aarch64-darwin.pure");
    }

    #[test]
    fn the_pod_hint_names_only_options_that_exist() {
        let command = <Run as clap::Args>::augment_args(clap::Command::new("pod"));
        let known: Vec<_> = command
            .get_arguments()
            .filter_map(|arg| arg.get_long())
            .collect();
        for word in ALREADY_IN_POD.split(|c: char| !c.is_alphanumeric() && c != '-') {
            if let Some(option) = word.strip_prefix("--") {
                assert!(known.contains(&option), "no --{option} in {known:?}");
            }
        }
    }

    #[test]
    fn test_flake_attr_resolution_full_path() {
        let run = Run {
            attr: ".#devShells.x86_64-linux.custom".to_string(),
            pure: false,
            impure: false,
            profile: None,
            backend: "auto".to_string(),
            image: None,
            wip: false,
            strict: false,
            warpify: false,
            args: vec![],
        };

        let system = "aarch64-darwin";
        let resolved = run.resolve_flake_attr(system);
        // Should use attr as-is since it starts with .#
        assert_eq!(resolved, ".#devShells.x86_64-linux.custom");
    }

    #[test]
    fn test_flake_attr_resolution_simple_name() {
        let run = Run {
            attr: "development".to_string(),
            pure: false,
            impure: false,
            profile: None,
            backend: "auto".to_string(),
            image: None,
            wip: false,
            strict: false,
            warpify: false,
            args: vec![],
        };

        let system = "x86_64-linux";
        let resolved = run.resolve_flake_attr(system);
        assert_eq!(resolved, ".#devShells.x86_64-linux.development");
    }

    #[test]
    fn devpod_starts_inside_a_pod_when_nesting_is_allowed() {
        let mut test_env = crate::scopes::test_env::TestEnv::new(&[
            ("DX_ALLOW_NESTED", Some("1")),
            ("DX_POD_ACTIVE", Some("1")),
            // Without this a wrong turn would replace the test process with DevPod
            ("DX_DISABLE_AUTOSWITCH", Some("1")),
        ]);
        test_env.fake_program("devpod");
        test_env.fake_program("docker");
        test_env.use_fakes_on_path();

        let run = Run {
            attr: ".#pure".to_string(),
            pure: true,
            impure: false,
            profile: None,
            backend: "devpod".to_string(),
            image: None,
            wip: false,
            strict: false,
            warpify: false,
            args: vec![],
        };
        run.run_devpod_backend(".#pure").unwrap();

        let calls = test_env.calls("devpod");
        assert!(calls.contains("up . --provider docker"), "{calls}");
    }

    #[test]
    fn test_runtime_binary_names() {
        assert_eq!(Runtime::Docker.binary(), "docker");
        assert_eq!(Runtime::Podman.binary(), "podman");
    }
}
