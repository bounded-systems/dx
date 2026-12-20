use crate::errors::{DxError, Result};
use std::env;
use std::path::{Path, PathBuf};

/// Structure to hold diagnostic results
#[derive(Debug)]
pub struct FlakeDiagnostics {
    pub flake_status: FlakeStatus,
    pub git_status: GitStatus,
    pub nix_status: NixStatus,
    pub container_status: ContainerStatus,
}

#[derive(Debug)]
pub struct FlakeStatus {
    pub has_flake_nix: bool,
    pub has_flake_lock: bool,
    pub lock_tracked: bool,
    pub errors: Vec<String>,
}

#[derive(Debug)]
pub struct GitStatus {
    pub available: bool,
    pub in_repo: bool,
    pub errors: Vec<String>,
}

#[derive(Debug)]
pub struct NixStatus {
    pub available: bool,
    pub version: Option<String>,
    pub flakes_enabled: bool,
    pub errors: Vec<String>,
}

#[derive(Debug)]
pub struct ContainerStatus {
    pub has_podman: bool,
    pub has_docker: bool,
    pub errors: Vec<String>,
}

/// Doctor functionality for diagnosing flake issues
pub struct FlakeDoctor;

impl FlakeDoctor {
    /// Run all diagnostics and return results
    pub fn diagnose(path: &Path, verbose: bool) -> Result<FlakeDiagnostics> {
        let mut flake_status = Self::check_flake_files(path)?;
        let mut git_status = Self::check_git(path)?;
        let mut nix_status = Self::check_nix()?;
        let mut container_status = Self::check_containers()?;

        if verbose {
            // Add extra context in verbose mode
            Self::add_verbose_details(
                path,
                &mut flake_status,
                &mut git_status,
                &mut nix_status,
                &mut container_status,
            )?;
        }

        Ok(FlakeDiagnostics {
            flake_status,
            git_status,
            nix_status,
            container_status,
        })
    }

    /// Print diagnostic results with appropriate formatting
    pub fn print_results(diagnostics: &FlakeDiagnostics, verbose: bool) {
        // Flake files status
        println!("📄 Flake Files:");
        println!(
            "  flake.nix:  {}",
            if diagnostics.flake_status.has_flake_nix {
                "✓"
            } else {
                "✗"
            }
        );
        println!(
            "  flake.lock: {}",
            if diagnostics.flake_status.has_flake_lock {
                "✓"
            } else {
                "✗"
            }
        );
        if diagnostics.flake_status.has_flake_lock {
            println!(
                "  Tracked:    {}",
                if diagnostics.flake_status.lock_tracked {
                    "✓"
                } else {
                    "✗"
                }
            );
        }
        if !diagnostics.flake_status.errors.is_empty() {
            println!("  Issues:");
            for error in &diagnostics.flake_status.errors {
                println!("    - {}", error);
            }
        }
        println!();

        // Git status
        println!("🔄 Git Status:");
        println!(
            "  Available:  {}",
            if diagnostics.git_status.available {
                "✓"
            } else {
                "✗"
            }
        );
        println!(
            "  In repo:    {}",
            if diagnostics.git_status.in_repo {
                "✓"
            } else {
                "✗"
            }
        );
        if !diagnostics.git_status.errors.is_empty() {
            println!("  Issues:");
            for error in &diagnostics.git_status.errors {
                println!("    - {}", error);
            }
        }
        println!();

        // Nix status
        println!("❄️  Nix Status:");
        println!(
            "  Available:  {}",
            if diagnostics.nix_status.available {
                "✓"
            } else {
                "✗"
            }
        );
        if let Some(version) = &diagnostics.nix_status.version {
            println!("  Version:    {}", version);
        }
        println!(
            "  Flakes:     {}",
            if diagnostics.nix_status.flakes_enabled {
                "✓"
            } else {
                "✗"
            }
        );
        if !diagnostics.nix_status.errors.is_empty() {
            println!("  Issues:");
            for error in &diagnostics.nix_status.errors {
                println!("    - {}", error);
            }
        }
        println!();

        // Container status
        println!("🐋 Container Runtime:");
        println!(
            "  Podman:     {}",
            if diagnostics.container_status.has_podman {
                "✓"
            } else {
                "✗"
            }
        );
        println!(
            "  Docker:     {}",
            if diagnostics.container_status.has_docker {
                "✓"
            } else {
                "✗"
            }
        );
        if !diagnostics.container_status.errors.is_empty() {
            println!("  Issues:");
            for error in &diagnostics.container_status.errors {
                println!("    - {}", error);
            }
        }
        println!();

        // Print fix suggestions if issues were found
        if Self::has_issues(diagnostics) {
            println!("📋 Suggested fixes:");
            for suggestion in Self::get_fix_suggestions(diagnostics) {
                println!("  {}", suggestion);
            }
        } else {
            println!("✅ No issues found");
        }
    }

    /// Check flake files status
    fn check_flake_files(path: &Path) -> Result<FlakeStatus> {
        let mut status = FlakeStatus {
            has_flake_nix: false,
            has_flake_lock: false,
            lock_tracked: false,
            errors: Vec::new(),
        };

        let flake_nix = path.join("flake.nix");
        let flake_lock = path.join("flake.lock");

        // Check files
        status.has_flake_nix = flake_nix.exists();
        status.has_flake_lock = flake_lock.exists();

        // Check if flake.lock is tracked
        if status.has_flake_lock {
            status.lock_tracked = Self::is_file_git_tracked(&flake_lock)?;
        }

        // Add relevant errors
        if !status.has_flake_nix {
            status.errors.push("flake.nix missing".to_string());
        }
        if !status.has_flake_lock {
            status.errors.push("flake.lock missing".to_string());
        } else if !status.lock_tracked {
            status
                .errors
                .push("flake.lock not tracked by git".to_string());
        }

        Ok(status)
    }

    /// Check git availability and status
    fn check_git(path: &Path) -> Result<GitStatus> {
        let mut status = GitStatus {
            available: false,
            in_repo: false,
            errors: Vec::new(),
        };

        // Check git command availability
        let git_check = std::process::Command::new("git").arg("--version").output();

        match git_check {
            Ok(_) => {
                status.available = true;

                // Check if in git repo
                let repo_check = std::process::Command::new("git")
                    .arg("rev-parse")
                    .arg("--is-inside-work-tree")
                    .current_dir(path)
                    .output();

                match repo_check {
                    Ok(output) => {
                        status.in_repo = output.status.success();
                        if !status.in_repo {
                            status.errors.push("Not in a git repository".to_string());
                        }
                    }
                    Err(_) => {
                        status
                            .errors
                            .push("Failed to check git repository status".to_string());
                    }
                }
            }
            Err(_) => {
                status.errors.push("Git not available".to_string());
            }
        }

        Ok(status)
    }

    /// Check nix installation status
    fn check_nix() -> Result<NixStatus> {
        let mut status = NixStatus {
            available: false,
            version: None,
            flakes_enabled: false,
            errors: Vec::new(),
        };

        // Check nix command availability
        let nix_check = std::process::Command::new("nix").arg("--version").output();

        match nix_check {
            Ok(output) => {
                status.available = true;
                status.version = String::from_utf8(output.stdout)
                    .ok()
                    .map(|s| s.trim().to_string());

                // Check flakes feature
                let flakes_check = std::process::Command::new("nix")
                    .arg("flake")
                    .arg("--help")
                    .output();

                match flakes_check {
                    Ok(output) => {
                        status.flakes_enabled = output.status.success();
                        if !status.flakes_enabled {
                            status.errors.push("Flakes not enabled".to_string());
                        }
                    }
                    Err(_) => {
                        status
                            .errors
                            .push("Failed to check flakes status".to_string());
                    }
                }
            }
            Err(_) => {
                status.errors.push("Nix not available".to_string());
            }
        }

        Ok(status)
    }

    /// Check container runtime availability
    fn check_containers() -> Result<ContainerStatus> {
        let mut status = ContainerStatus {
            has_podman: false,
            has_docker: false,
            errors: Vec::new(),
        };

        // Check podman
        let podman_check = std::process::Command::new("podman")
            .arg("--version")
            .output();

        status.has_podman = podman_check.is_ok();

        // Check docker
        let docker_check = std::process::Command::new("docker")
            .arg("--version")
            .output();

        status.has_docker = docker_check.is_ok();

        // Add error if neither is available
        if !status.has_podman && !status.has_docker {
            status
                .errors
                .push("No container runtime available".to_string());
        }

        Ok(status)
    }

    /// Check if a file is tracked by git
    fn is_file_git_tracked(path: &Path) -> Result<bool> {
        let output = std::process::Command::new("git")
            .args(["ls-files", "--error-unmatch"])
            .arg(path)
            .output();

        match output {
            Ok(output) => Ok(output.status.success()),
            Err(_) => Ok(false),
        }
    }

    /// Add verbose details to diagnostic results
    fn add_verbose_details(
        path: &Path,
        flake_status: &mut FlakeStatus,
        git_status: &mut GitStatus,
        nix_status: &mut NixStatus,
        container_status: &mut ContainerStatus,
    ) -> Result<()> {
        // Add any detailed checks here for verbose mode
        Ok(())
    }

    /// Check if there are any issues in the diagnostic results
    fn has_issues(diagnostics: &FlakeDiagnostics) -> bool {
        !diagnostics.flake_status.errors.is_empty()
            || !diagnostics.git_status.errors.is_empty()
            || !diagnostics.nix_status.errors.is_empty()
            || !diagnostics.container_status.errors.is_empty()
    }

    /// Get fix suggestions based on diagnostic results
    fn get_fix_suggestions(diagnostics: &FlakeDiagnostics) -> Vec<String> {
        let mut suggestions = Vec::new();

        // Flake files
        if !diagnostics.flake_status.has_flake_nix {
            suggestions.push("Create flake.nix: dx flake init".to_string());
        }
        if !diagnostics.flake_status.has_flake_lock {
            suggestions.push("Generate flake.lock: dx flake lock".to_string());
        }
        if !diagnostics.flake_status.lock_tracked && diagnostics.flake_status.has_flake_lock {
            suggestions.push("Track flake.lock: git add flake.lock".to_string());
        }

        // Git issues
        if !diagnostics.git_status.available {
            suggestions.push("Install git via package manager".to_string());
        }
        if !diagnostics.git_status.in_repo {
            suggestions.push("Initialize git repo: git init".to_string());
        }

        // Nix issues
        if !diagnostics.nix_status.available {
            suggestions.push("Install Nix: see https://nixos.org/download.html".to_string());
        }
        if !diagnostics.nix_status.flakes_enabled {
            suggestions.push("Enable flakes in nix.conf or via environment".to_string());
        }

        // Container issues
        if !diagnostics.container_status.has_podman && !diagnostics.container_status.has_docker {
            suggestions.push("Install podman (preferred) or docker".to_string());
        }

        suggestions
    }
}
