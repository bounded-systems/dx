use crate::errors::{DxError, Result};
use clap::{Args, CommandFactory};

/// Host scope: system-wide environment management
/// Covers Home Manager, router index, shims, PATH validation, foreign package managers

#[derive(Args, Debug)]
pub struct Check {
    /// Output in JSON format
    #[arg(long)]
    pub json: bool,

    /// Check specific component only
    #[arg(long, value_enum)]
    pub component: Option<HostComponent>,

    /// Fail if foreign package managers are detected
    #[arg(long)]
    pub forbid_foreign: bool,

    /// Include detailed foreign package scan
    #[arg(long)]
    pub scan_foreign: bool,
}

#[derive(Args, Debug)]
pub struct Build {
    /// Use flake.lock as-is (don't update)
    #[arg(long)]
    pub locked: bool,

    /// Update flake inputs before building
    #[arg(long, conflicts_with = "locked")]
    pub update: bool,

    /// Build all components (default)
    #[arg(long)]
    pub all: bool,

    /// Build only router index
    #[arg(long, conflicts_with = "all")]
    pub router_index: bool,

    /// Build only shims
    #[arg(long, conflicts_with = "all")]
    pub shims: bool,

    /// Build only completions
    #[arg(long, conflicts_with = "all")]
    pub completions: bool,

    /// Home Manager flake attribute
    #[arg(long, default_value = ".#homeConfigurations.${USER}.activationPackage")]
    pub attr: String,
}

#[derive(Args, Debug)]
pub struct Run {
    /// Spawn new login shell with strict PATH
    #[arg(long)]
    pub shell: bool,

    /// Show PATH diagnostic information
    #[arg(long)]
    pub path_info: bool,

    /// Command to execute in host context
    #[arg(last = true)]
    pub args: Vec<String>,
}

#[derive(clap::ValueEnum, Clone, Debug)]
pub enum HostComponent {
    Path,
    Router,
    Shims,
    Foreign,
    Completions,
    HomeManager,
}

impl Check {
    pub fn exec(self) -> Result<()> {
        eprintln!("🔍 Checking host environment...");

        if let Some(component) = &self.component {
            return self.check_component(component);
        }

        if self.json {
            // JSON output for all checks
            self.check_all_json()
        } else {
            // Human-readable output
            self.check_all_human()
        }
    }

    fn check_component(&self, component: &HostComponent) -> Result<()> {
        match component {
            HostComponent::Path => {
                if self.json {
                    crate::audit::audit_command(true)
                } else {
                    crate::audit::audit_command(false)
                }
            }
            HostComponent::Router => crate::router::RouterManager::handle_index_status(),
            HostComponent::Shims => {
                eprintln!("🔗 Checking shims...");
                crate::shim::shim_list_command()
            }
            HostComponent::Foreign => {
                eprintln!("🔍 Scanning for foreign package managers...");
                self.scan_foreign_packages()
            }
            HostComponent::Completions => {
                eprintln!("⚡ Checking completions...");
                self.check_completions()
            }
            HostComponent::HomeManager => {
                eprintln!("🏠 Checking Home Manager state...");
                self.check_home_manager()
            }
        }
    }

    fn check_all_json(&self) -> Result<()> {
        // Comprehensive JSON check - would need to collect all results
        crate::audit::audit_command(true)
    }

    fn check_all_human(&self) -> Result<()> {
        // Run all checks with human-readable output
        eprintln!("📋 Running comprehensive host environment check...");

        eprintln!("\n🔍 PATH validation:");
        crate::audit::audit_command(false)?;

        eprintln!("\n🚀 Router status:");
        crate::router::RouterManager::handle_index_status()?;

        eprintln!("\n🔗 Shim status:");
        crate::shim::shim_list_command()?;

        if self.scan_foreign {
            eprintln!("\n🔍 Foreign package managers:");
            self.scan_foreign_packages()?;
        }

        eprintln!("\n✅ Host environment check complete");
        Ok(())
    }

    fn scan_foreign_packages(&self) -> Result<()> {
        use std::path::Path;
        use std::process::Command;

        eprintln!("   Scanning for foreign package managers...");

        let mut found_any = false;

        // Check for Homebrew
        if Path::new("/opt/homebrew/bin/brew").exists() || Path::new("/usr/local/bin/brew").exists()
        {
            eprintln!("   ⚠️  Homebrew detected");
            found_any = true;

            // Get list of installed packages if detailed scan requested
            if self.scan_foreign {
                match Command::new("brew")
                    .args(["list", "--formula", "-1"])
                    .output()
                {
                    Ok(output) if output.status.success() => {
                        let packages = String::from_utf8_lossy(&output.stdout);
                        let count = packages.lines().count();
                        if count > 0 {
                            eprintln!("      {} formula packages installed", count);
                        }
                    }
                    _ => eprintln!("      Could not list Homebrew packages"),
                }
            }
        }

        // Check for user-installed Python packages
        match Command::new("pip3").args(["list", "--user"]).output() {
            Ok(output) if output.status.success() => {
                let packages = String::from_utf8_lossy(&output.stdout);
                let lines: Vec<&str> = packages.lines().collect();
                if lines.len() > 2 {
                    // Header lines + actual packages
                    eprintln!("   ⚠️  pip --user packages detected");
                    found_any = true;
                    if self.scan_foreign {
                        eprintln!("      {} user-installed Python packages", lines.len() - 2);
                    }
                }
            }
            _ => {} // pip3 not available or no user packages
        }

        // Check for cargo-installed binaries
        if let Some(home) = std::env::var_os("HOME") {
            let cargo_bin = Path::new(&home).join(".cargo/bin");
            if cargo_bin.exists() {
                // An unreadable directory is skipped.
                if let Ok(entries) = std::fs::read_dir(&cargo_bin) {
                    let count = entries.count();
                    if count > 0 {
                        eprintln!("   ⚠️  cargo install binaries detected");
                        found_any = true;
                        if self.scan_foreign {
                            eprintln!("      {} binaries in ~/.cargo/bin", count);
                        }
                    }
                }
            }
        }

        // Check for npm global packages
        match Command::new("npm")
            .args(["list", "-g", "--depth=0"])
            .output()
        {
            Ok(output) if output.status.success() => {
                let packages = String::from_utf8_lossy(&output.stdout);
                // npm list includes npm itself, so check for more than basic install
                let lines: Vec<&str> = packages
                    .lines()
                    .filter(|line| line.contains("├─") || line.contains("└─"))
                    .collect();
                if lines.len() > 1 {
                    // More than just npm itself
                    eprintln!("   ⚠️  npm global packages detected");
                    found_any = true;
                    if self.scan_foreign {
                        eprintln!("      {} global npm packages", lines.len());
                    }
                }
            }
            _ => {} // npm not available or no global packages
        }

        // Check for MacPorts
        if Path::new("/opt/local/bin/port").exists() {
            eprintln!("   ⚠️  MacPorts detected");
            found_any = true;
        }

        // Check for Fink
        if Path::new("/opt/sw/bin/fink").exists() {
            eprintln!("   ⚠️  Fink detected");
            found_any = true;
        }

        if !found_any {
            eprintln!("   ✅ No foreign package managers detected");
        } else if self.forbid_foreign {
            return Err(DxError::new(
                crate::errors::DxErrorCode::DXE1010,
                "Foreign package managers detected (use --scan-foreign for details)",
            ));
        }

        Ok(())
    }

    fn check_completions(&self) -> Result<()> {
        // TODO: Check completion installation status
        eprintln!("   Completion check not yet implemented");
        Ok(())
    }

    fn check_home_manager(&self) -> Result<()> {
        // TODO: Check HM generation, profile status, etc.
        eprintln!("   Home Manager check not yet implemented");
        Ok(())
    }
}

impl Build {
    pub fn exec(self) -> Result<()> {
        eprintln!("🔨 Building host environment...");

        if self.update && !self.locked {
            eprintln!("📦 Updating flake inputs...");
            // TODO: Implement flake update
            return Err(DxError::new(
                crate::errors::DxErrorCode::DXE1010,
                "Flake update not yet implemented",
            ));
        }

        if self.all || (!self.router_index && !self.shims && !self.completions) {
            // Build all components (default)
            self.build_all()
        } else {
            // Build selected components
            self.build_selected()
        }
    }

    fn build_all(&self) -> Result<()> {
        eprintln!("🚀 Building router index...");
        crate::router::RouterManager::handle_index_refresh(false, false)?;

        eprintln!("🔗 Building shims...");
        crate::shim::shim_sync_command()?;

        eprintln!("⚡ Building completions...");
        self.build_completions()?;

        eprintln!("🏠 Building Home Manager configuration...");
        self.build_home_manager()?;

        eprintln!("✅ Host environment built successfully");
        Ok(())
    }

    fn build_selected(&self) -> Result<()> {
        if self.router_index {
            eprintln!("🚀 Building router index...");
            crate::router::RouterManager::handle_index_refresh(false, false)?;
        }
        if self.shims {
            eprintln!("🔗 Building shims...");
            crate::shim::shim_sync_command()?;
        }
        if self.completions {
            eprintln!("⚡ Building completions...");
            self.build_completions()?;
        }

        eprintln!("✅ Selected components built successfully");
        Ok(())
    }

    fn build_completions(&self) -> Result<()> {
        use std::fs;
        use std::path::Path;

        eprintln!("   Generating shell completions...");

        // Get dx paths for storing completions
        let dx_paths = crate::xdg_paths::DxPaths::new().map_err(|e| {
            DxError::new(
                crate::errors::DxErrorCode::DXE1001,
                format!("Failed to get DX paths: {:?}", e),
            )
        })?;

        let completions_dir = dx_paths.config_root.join("completions");
        fs::create_dir_all(&completions_dir).map_err(|e| {
            DxError::new(
                crate::errors::DxErrorCode::DXE1001,
                format!("Failed to create completions directory: {}", e),
            )
        })?;

        // Generate completions for different shells
        let shells = vec![
            ("bash", clap_complete::Shell::Bash),
            ("zsh", clap_complete::Shell::Zsh),
            ("fish", clap_complete::Shell::Fish),
        ];

        for (shell_name, shell) in shells {
            let completion_file = completions_dir.join(format!("dx.{}", shell_name));

            // Generate completion
            let mut file = fs::File::create(&completion_file).map_err(|e| {
                DxError::new(
                    crate::errors::DxErrorCode::DXE1001,
                    format!("Failed to create completion file: {}", e),
                )
            })?;

            let mut cli = crate::Cli::command();
            clap_complete::generate(shell, &mut cli, "dx", &mut file);

            eprintln!(
                "      Generated {} completion: {}",
                shell_name,
                completion_file.display()
            );
        }

        // Provide installation instructions
        eprintln!(
            "   📦 Completions generated in: {}",
            completions_dir.display()
        );
        eprintln!("   📋 To install:");
        eprintln!(
            "      zsh: echo 'source {}' >> ~/.zshrc",
            completions_dir.join("dx.zsh").display()
        );
        eprintln!(
            "      bash: echo 'source {}' >> ~/.bashrc",
            completions_dir.join("dx.bash").display()
        );
        eprintln!(
            "      fish: cp {} ~/.config/fish/completions/",
            completions_dir.join("dx.fish").display()
        );

        Ok(())
    }

    fn build_home_manager(&self) -> Result<()> {
        // TODO: Build Home Manager configuration
        eprintln!("   Home Manager build not yet implemented");
        Ok(())
    }
}

impl Run {
    pub fn exec(self) -> Result<()> {
        if self.shell {
            eprintln!("🏠 Spawning host shell with strict PATH...");
            return self.spawn_host_shell();
        }

        if self.path_info {
            eprintln!("🔍 HOST PATH Information:");
            return crate::path::print();
        }

        if !self.args.is_empty() {
            eprintln!("🚀 Running command in host context: {:?}", self.args);
            return self.run_command();
        }

        // Default: show host status
        eprintln!("🏠 Host environment status:");
        self.show_env_status()
    }

    fn spawn_host_shell(&self) -> Result<()> {
        // TODO: Spawn new shell with controlled environment
        Err(DxError::new(
            crate::errors::DxErrorCode::DXE1010,
            "Host shell spawn not yet implemented",
        ))
    }

    fn run_command(&self) -> Result<()> {
        // TODO: Execute command in host context
        Err(DxError::new(
            crate::errors::DxErrorCode::DXE1010,
            "Host command execution not yet implemented",
        ))
    }

    fn show_env_status(&self) -> Result<()> {
        let in_devshell = crate::envctl::detect_devshell();
        let gated = std::env::var("DX_SHELL_GATED").is_ok();

        let status = if in_devshell {
            "devshell (open)"
        } else {
            "login (restricted)"
        };
        println!("   Environment: {}", status);

        if gated {
            println!("   PATH is gated by dx env");
        }

        Ok(())
    }
}
