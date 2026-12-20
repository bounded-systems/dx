use crate::errors::{DxError, Result};
use clap::Args;

/// Container scope: containerized environment management
/// Covers Docker images, OCI archives, SBOM validation, deterministic builds

#[derive(Args, Debug)]
pub struct Check {
    /// Output in JSON format
    #[arg(long)]
    pub json: bool,

    /// Validate SBOM & determinism against flake-rebuilt image
    #[arg(long)]
    pub sbom: bool,

    /// Check image security policies
    #[arg(long)]
    pub security: bool,

    /// Container name to check
    pub name: Option<String>,

    /// Verify image reproducibility
    #[arg(long)]
    pub reproducible: bool,
}

#[derive(Args, Debug)]
pub struct Build {
    /// Flake attribute of the image (e.g., .#images.dev)
    #[arg(long, default_value = ".#images.dev")]
    pub attr: String,

    /// Use flake.lock as-is (don't update)
    #[arg(long)]
    pub locked: bool,

    /// Update flake inputs before building
    #[arg(long, conflicts_with = "locked")]
    pub update: bool,

    /// Produce OCI archive instead of loading to daemon
    #[arg(long)]
    pub oci_archive: bool,

    /// Container/image name to build
    pub name: Option<String>,

    /// Build with custom tag
    #[arg(long)]
    pub tag: Option<String>,

    /// Generate SBOM during build
    #[arg(long)]
    pub sbom: bool,
}

#[derive(Args, Debug)]
pub struct Run {
    /// Container action to perform
    #[command(subcommand)]
    pub action: Option<ContainerAction>,

    /// Name/tag to run (if no action specified)
    #[arg(long, default_value = "dx:dev")]
    pub image: String,

    /// Command executed inside container
    #[arg(last = true)]
    pub args: Vec<String>,
}

#[derive(clap::Subcommand, Debug)]
pub enum ContainerAction {
    /// Start containers
    Up {
        /// Container name
        name: Option<String>,
        /// Run in detached mode
        #[arg(short, long)]
        detach: bool,
    },
    /// Stop containers
    Down {
        /// Container name
        name: Option<String>,
        /// Remove volumes
        #[arg(short, long)]
        volumes: bool,
    },
    /// Show container logs
    Logs {
        /// Container name
        name: Option<String>,
        /// Follow logs
        #[arg(short, long)]
        follow: bool,
        /// Number of lines to show
        #[arg(long, default_value = "100")]
        tail: u32,
    },
    /// Prune unused containers and images
    Prune {
        /// Remove all stopped containers
        #[arg(long)]
        containers: bool,
        /// Remove unused images
        #[arg(long)]
        images: bool,
        /// Remove everything (containers, images, networks, volumes)
        #[arg(long)]
        all: bool,
    },
}

impl Check {
    pub fn exec(self) -> Result<()> {
        eprintln!("🐳 Checking container environment...");

        if let Some(name) = &self.name {
            eprintln!("🎯 Checking container: {}", name);
        }

        if self.json {
            return self.check_json();
        }

        self.check_human()
    }

    fn check_json(&self) -> Result<()> {
        // TODO: Implement JSON container checks
        eprintln!("📊 JSON container check not yet implemented");
        Ok(())
    }

    fn check_human(&self) -> Result<()> {
        eprintln!("📋 Running container environment checks...");

        // Check Docker daemon availability
        self.check_docker_daemon()?;

        if self.sbom {
            eprintln!("📦 Checking SBOM and determinism...");
            self.check_sbom()?;
        }

        if self.security {
            eprintln!("🔒 Checking security policies...");
            self.check_security()?;
        }

        if self.reproducible {
            eprintln!("🔄 Verifying image reproducibility...");
            self.check_reproducibility()?;
        }

        eprintln!("✅ Container environment check complete");
        Ok(())
    }

    fn check_docker_daemon(&self) -> Result<()> {
        eprintln!("🔍 Checking Docker daemon...");
        // TODO: Check if docker daemon is running
        eprintln!("   Docker daemon check not yet implemented");
        Ok(())
    }

    fn check_sbom(&self) -> Result<()> {
        // TODO: Compare image SBOM to flake build
        eprintln!("   SBOM validation not yet implemented");
        Ok(())
    }

    fn check_security(&self) -> Result<()> {
        // TODO: Run security scans on container images
        eprintln!("   Security check not yet implemented");
        Ok(())
    }

    fn check_reproducibility(&self) -> Result<()> {
        // TODO: Verify container images are reproducible
        eprintln!("   Reproducibility check not yet implemented");
        Ok(())
    }
}

impl Build {
    pub fn exec(self) -> Result<()> {
        eprintln!("🔨 Building container image...");

        if self.update && !self.locked {
            eprintln!("📦 Updating flake inputs...");
            // TODO: Implement flake update
            return Err(DxError::new(
                crate::errors::DxErrorCode::DXE1010,
                "Flake update not yet implemented",
            ));
        }

        let attr = if let Some(name) = &self.name {
            format!(".#images.{}", name)
        } else {
            self.attr.clone()
        };

        eprintln!("🚀 Building container: {}", attr);

        if self.oci_archive {
            self.build_oci_archive(&attr)
        } else {
            self.build_and_load(&attr)
        }
    }

    fn build_and_load(&self, attr: &str) -> Result<()> {
        eprintln!("   Building and loading to Docker daemon: {}", attr);

        if self.sbom {
            eprintln!("📦 Generating SBOM...");
        }

        // Build the container image using Nix
        let store_paths = crate::nix::NixUtil::build_attr(attr, false, true)?;

        if store_paths.is_empty() {
            return Err(DxError::new(
                crate::errors::DxErrorCode::DXE1001,
                "No container image built from flake attribute",
            ));
        }

        // Load the first store path (should be the container image)
        let image_path = &store_paths[0];
        eprintln!("   Built container image: {}", image_path);

        // Load into Docker daemon
        self.load_to_docker(image_path)?;

        if let Some(ref tag) = self.tag {
            eprintln!("   Tagged as: {}", tag);
        }

        eprintln!("✅ Container built and loaded successfully");
        Ok(())
    }

    fn load_to_docker(&self, image_path: &str) -> Result<()> {
        use std::process::Command;

        eprintln!("   Loading image to Docker daemon...");

        // Check if docker is available
        let status = Command::new("docker")
            .args(["version", "--format", "'{{.Server.Version}}'"])
            .output();

        match status {
            Ok(output) if output.status.success() => {
                eprintln!("   Docker daemon is running");
            }
            _ => {
                return Err(DxError::new(
                    crate::errors::DxErrorCode::DXE1001,
                    "Docker daemon is not available. Please ensure Docker is running.",
                ));
            }
        }

        // Load the container image
        let load_result = Command::new("docker")
            .args(["load", "-i", image_path])
            .output()
            .map_err(|e| {
                DxError::new(
                    crate::errors::DxErrorCode::DXE1001,
                    format!("Failed to execute docker load: {}", e),
                )
            })?;

        if !load_result.status.success() {
            let error_msg = String::from_utf8_lossy(&load_result.stderr);
            return Err(DxError::new(
                crate::errors::DxErrorCode::DXE1001,
                format!("Failed to load container image: {}", error_msg),
            ));
        }

        let output_msg = String::from_utf8_lossy(&load_result.stdout);
        eprintln!("   {}", output_msg.trim());

        // Apply custom tag if specified
        if let Some(ref tag) = self.tag {
            // Extract the loaded image name from docker load output
            if let Some(loaded_line) = output_msg
                .lines()
                .find(|line| line.contains("Loaded image:"))
            {
                if let Some(image_name) = loaded_line.split("Loaded image: ").nth(1) {
                    let tag_result = Command::new("docker")
                        .args(["tag", image_name.trim(), tag])
                        .output();

                    if let Ok(tag_output) = tag_result {
                        if tag_output.status.success() {
                            eprintln!("   Tagged image as: {}", tag);
                        }
                    }
                }
            }
        }

        Ok(())
    }

    fn build_oci_archive(&self, attr: &str) -> Result<()> {
        eprintln!("   Building OCI archive: {}", attr);

        if self.sbom {
            eprintln!("📦 Generating SBOM...");
        }

        // TODO: Execute `nix build {attr}` and copy to OCI archive
        eprintln!("   OCI archive build not yet implemented");
        Ok(())
    }
}

impl Run {
    pub fn exec(self) -> Result<()> {
        if let Some(ref action) = self.action {
            return self.handle_action(action);
        }

        // Default: run container with given image and args
        eprintln!("🐳 Running container: {}", self.image);
        self.run_container()
    }

    fn handle_action(&self, action: &ContainerAction) -> Result<()> {
        match action {
            ContainerAction::Up { name, detach } => {
                let container_name = name.as_deref().unwrap_or("dx-dev");
                eprintln!("🚀 Starting container: {}", container_name);
                if *detach {
                    eprintln!("   Running in detached mode");
                }
                // TODO: docker-compose up or docker run
                eprintln!("   Container start not yet implemented");
                Ok(())
            }
            ContainerAction::Down { name, volumes } => {
                let container_name = name.as_deref().unwrap_or("dx-dev");
                eprintln!("⏹️ Stopping container: {}", container_name);
                if *volumes {
                    eprintln!("   Removing volumes");
                }
                // TODO: docker-compose down or docker stop
                eprintln!("   Container stop not yet implemented");
                Ok(())
            }
            ContainerAction::Logs { name, follow, tail } => {
                let container_name = name.as_deref().unwrap_or("dx-dev");
                eprintln!("📋 Showing logs for: {} (tail: {})", container_name, tail);
                if *follow {
                    eprintln!("   Following logs...");
                }
                // TODO: docker logs
                eprintln!("   Container logs not yet implemented");
                Ok(())
            }
            ContainerAction::Prune {
                containers,
                images,
                all,
            } => {
                eprintln!("🧹 Pruning container resources...");
                if *all {
                    eprintln!("   Pruning everything (containers, images, networks, volumes)");
                } else {
                    if *containers {
                        eprintln!("   Pruning containers");
                    }
                    if *images {
                        eprintln!("   Pruning images");
                    }
                }
                // TODO: docker system prune
                eprintln!("   Container prune not yet implemented");
                Ok(())
            }
        }
    }

    fn run_container(&self) -> Result<()> {
        use std::process::Command;

        if self.args.is_empty() {
            eprintln!("   Starting interactive shell in container");
        } else {
            eprintln!("   Running command: {:?}", self.args);
        }

        // Check if docker is available
        let status = Command::new("docker")
            .args(["version", "--format", "'{{.Client.Version}}'"])
            .output();

        match status {
            Ok(output) if output.status.success() => {
                // Docker is available
            }
            _ => {
                return Err(DxError::new(
                    crate::errors::DxErrorCode::DXE1001,
                    "Docker is not available. Please ensure Docker is installed and running.",
                ));
            }
        }

        // Build docker run command
        let mut docker_args = vec!["run", "--rm"];

        // Add interactive flags if no specific command
        if self.args.is_empty() {
            docker_args.extend_from_slice(&["-it"]);
        }

        // Add the image name
        docker_args.push(&self.image);

        // Add user-specified arguments
        let args_str: Vec<&str> = self.args.iter().map(|s| s.as_str()).collect();
        docker_args.extend_from_slice(&args_str);

        eprintln!("   Executing: docker {}", docker_args.join(" "));

        // Execute docker run
        let mut child = Command::new("docker")
            .args(&docker_args)
            .spawn()
            .map_err(|e| {
                DxError::new(
                    crate::errors::DxErrorCode::DXE1001,
                    format!("Failed to spawn docker run: {}", e),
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

            // Don't treat container exit codes as errors - just report them
            if exit_code != 0 {
                eprintln!("⚠️  Container command completed with non-zero exit code");
            }
        } else {
            eprintln!("✅ Container completed successfully");
        }

        Ok(())
    }
}
