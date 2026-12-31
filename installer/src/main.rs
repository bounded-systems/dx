use anyhow::{anyhow, Context, Result};
use chrono::Utc;
use clap::Parser;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use tempfile::TempDir;

/// What gives way to the new Home Manager configuration, relative to the home folder.
const HM_CONFIG: &str = ".config/home-manager";
const SHELL_FILES: [&str; 5] = [".zshenv", ".zshrc", ".bashrc", ".bash_profile", ".profile"];

#[derive(Parser)]
#[command(name = "dx-installer")]
#[command(about = "Hermetic installer for dx development environment via Home Manager")]
struct Args {
    /// Quiet output (JSON logs only)
    #[arg(short = 'q', long = "quiet")]
    quiet: bool,

    /// Verbose output for debugging
    #[arg(short = 'v', long = "verbose")]
    verbose: bool,

    /// Dry run - show what would be done without making changes
    #[arg(short = 'n', long = "dry-run")]
    dry_run: bool,

    /// Force installation even if checks fail
    #[arg(long = "force")]
    force: bool,
}

#[derive(Serialize, Deserialize, Debug)]
struct BackupManifest {
    timestamp: String,
    hostname: String,
    user: String,
    files: HashMap<String, FileEntry>,
}

#[derive(Serialize, Deserialize, Debug)]
struct FileEntry {
    source_path: String,
    backup_path: String,
    size: u64,
    mode: u32,
    sha256: String,
    mtime: i64,
}

#[derive(Serialize)]
struct LogEntry {
    level: String,
    message: String,
    timestamp: String,
    details: Option<serde_json::Value>,
}

struct InstallContext {
    args: Args,
    home_dir: PathBuf,
    user: String,
    hostname: String,
    timestamp: String,
    backup_dir: Option<PathBuf>,
    /// What `move_aside` has moved and `put_back` has not returned, relative to the home folder.
    moved: Vec<&'static str>,
    #[allow(dead_code)]
    temp_dir: TempDir,
}

impl InstallContext {
    fn new(args: Args) -> Result<Self> {
        let home_dir =
            home::home_dir().ok_or_else(|| anyhow!("Could not determine home directory"))?;

        let user = std::env::var("USER")
            .or_else(|_| std::env::var("USERNAME"))
            .context("Could not determine username")?;

        let hostname = std::env::var("HOSTNAME").unwrap_or_else(|_| {
            std::process::Command::new("hostname")
                .output()
                .ok()
                .and_then(|output| String::from_utf8(output.stdout).ok())
                .map(|s| s.trim().to_string())
                .unwrap_or_else(|| "localhost".to_string())
        });

        let timestamp = Utc::now().format("%Y%m%d-%H%M%S").to_string();
        let temp_dir = tempfile::tempdir().context("Could not create temp directory")?;

        Ok(InstallContext {
            args,
            home_dir,
            user,
            hostname,
            timestamp,
            backup_dir: None,
            moved: Vec::new(),
            temp_dir,
        })
    }

    fn log(&self, level: &str, message: &str, details: Option<serde_json::Value>) {
        let entry = LogEntry {
            level: level.to_string(),
            message: message.to_string(),
            timestamp: Utc::now().to_rfc3339(),
            details,
        };

        if self.args.quiet {
            if let Ok(json) = serde_json::to_string(&entry) {
                println!("{}", json);
            }
        } else {
            println!("[{}] {}", level, message);
            if self.args.verbose && entry.details.is_some() {
                if let Ok(pretty) = serde_json::to_string_pretty(&entry.details) {
                    println!("  {}", pretty);
                }
            }
        }
    }

    fn info(&self, message: &str) {
        self.log("INFO", message, None);
    }

    fn warn(&self, message: &str) {
        self.log("WARN", message, None);
    }

    fn error(&self, message: &str) {
        self.log("ERROR", message, None);
    }
}

impl InstallContext {
    fn preflight_checks(&self) -> Result<()> {
        // Check we're not running as root
        if unsafe { libc::geteuid() } == 0 {
            return Err(anyhow!("Refusing to run as root"));
        }

        // Check for existing dx in PATH that's not from ~/.dx/bin
        if let Ok(dx_path) = which::which("dx") {
            let expected_path = self.home_dir.join(".dx/bin/dx");
            if dx_path != expected_path && !self.args.force {
                self.warn(&format!(
                    "Found dx at {:?}, expected {:?}. PATH will be clobbered.",
                    dx_path, expected_path
                ));
            }
        }

        self.info("Preflight checks passed");
        Ok(())
    }

    fn create_backup_dir(&mut self) -> Result<&PathBuf> {
        if self.backup_dir.is_none() {
            let backup_path = self.home_dir.join(".dx/bak").join(&self.timestamp);

            if !self.args.dry_run {
                fs::create_dir_all(&backup_path).with_context(|| {
                    format!("Failed to create backup directory {:?}", backup_path)
                })?;
            }

            self.info(&format!(
                "Created backup directory: ~/.dx/bak/{}",
                self.timestamp
            ));
            self.backup_dir = Some(backup_path);
        }

        Ok(self.backup_dir.as_ref().unwrap())
    }

    fn calculate_sha256(&self, path: &Path) -> Result<String> {
        let contents = fs::read(path)
            .with_context(|| format!("Failed to read file for checksum: {:?}", path))?;
        let hash = Sha256::digest(&contents);
        Ok(hex::encode(hash))
    }

    fn backup_file(&mut self, source: &Path, rel_dest: &str) -> Result<FileEntry> {
        let backup_dir = self.create_backup_dir()?.clone();
        let backup_path = backup_dir.join(rel_dest);

        // Ensure parent directory exists
        if let Some(parent) = backup_path.parent() {
            if !self.args.dry_run {
                fs::create_dir_all(parent)?;
            }
        }

        let metadata = source.metadata()?;
        let sha256 = self.calculate_sha256(source)?;

        let entry = FileEntry {
            source_path: source.display().to_string(),
            backup_path: backup_path.display().to_string(),
            size: metadata.len(),
            mode: metadata.permissions().mode(),
            sha256,
            mtime: metadata
                .modified()?
                .duration_since(std::time::UNIX_EPOCH)?
                .as_secs() as i64,
        };

        if !self.args.dry_run {
            fs::copy(source, &backup_path)
                .with_context(|| format!("Failed to backup {:?} to {:?}", source, backup_path))?;

            // Preserve permissions
            let perms = std::fs::Permissions::from_mode(metadata.permissions().mode());
            fs::set_permissions(&backup_path, perms)?;
        }

        self.info(&format!("Backed up: {:?} → {:?}", source, backup_path));
        Ok(entry)
    }

    fn find_and_backup_legacy_files(&mut self) -> Result<BackupManifest> {
        let mut manifest = BackupManifest {
            timestamp: self.timestamp.clone(),
            hostname: self.hostname.clone(),
            user: self.user.clone(),
            files: HashMap::new(),
        };

        // Legacy locations to check
        let locations = [
            (self.home_dir.join(".dx/bin"), "dx_bin"),
            (self.home_dir.join(".config/dx/bin"), "config_dx_bin"),
            (self.home_dir.join(".local/bin"), "local_bin"),
        ];

        for (dir, category) in &locations {
            if !dir.exists() {
                continue;
            }

            self.info(&format!("Scanning {:?} for dx binaries", dir));

            for entry in fs::read_dir(dir)? {
                let entry = entry?;
                let path = entry.path();
                let name = entry.file_name().to_string_lossy().to_string();

                if path.is_file()
                    && (name == "dx" || name.starts_with("dx-") || name.starts_with("dx_"))
                {
                    let backup_key = format!("{}_{}", category, name);
                    let backup_entry =
                        self.backup_file(&path, &format!("{}/{}", category, name))?;
                    manifest.files.insert(backup_key, backup_entry);
                }
            }
        }

        Ok(manifest)
    }

    /// Copy what Home Manager will replace. Nothing leaves its place here; see `move_aside`.
    fn backup_home_manager_config(&mut self, manifest: &mut BackupManifest) -> Result<()> {
        let hm_config = self.home_dir.join(HM_CONFIG);

        if hm_config.exists() {
            self.warn("Existing Home Manager configuration found - will be moved to backup");

            // Recursively backup HM configuration
            self.backup_directory_recursive(&hm_config, "hm", manifest)?;
        }

        // Also backup shell configuration files that Home Manager will manage
        for file in SHELL_FILES {
            let file_path = self.home_dir.join(file);
            if file_path.exists() {
                self.info(&format!("Backing up shell configuration: {}", file));
                let backup_entry = self.backup_file(&file_path, &format!("shell/{}", file))?;
                manifest.files.insert(
                    format!("shell_{}", file.trim_start_matches('.')),
                    backup_entry,
                );
            }
        }

        Ok(())
    }

    /// Where `move_aside` puts a file of the home folder.
    fn moved_path(&self, file: &str) -> PathBuf {
        self.home_dir
            .join(".dx/bak")
            .join(&self.timestamp)
            .join("moved")
            .join(file)
    }

    /// Make room for the files Home Manager will link. Each one is renamed, so at every moment
    /// it is whole, either in its place or in the backup folder.
    fn move_aside(&mut self) -> Result<()> {
        let files: Vec<&'static str> = std::iter::once(HM_CONFIG)
            .chain(SHELL_FILES)
            .filter(|file| self.home_dir.join(file).exists())
            .collect();
        if files.is_empty() {
            return Ok(());
        }

        // Said first, so that it is on the screen even if the installer is cut off.
        self.info(&format!(
            "Moving aside: {}. If the installation is cut off, bring them back with:\n{}",
            files.join(", "),
            self.way_back(&files)
        ));
        if self.args.dry_run {
            return Ok(());
        }

        for file in files {
            let place = self.home_dir.join(file);
            let moved = self.moved_path(file);
            if let Some(parent) = moved.parent() {
                fs::create_dir_all(parent)
                    .with_context(|| format!("Failed to create {:?}", parent))?;
            }
            fs::rename(&place, &moved)
                .with_context(|| format!("Failed to move {:?} to {:?}", place, moved))?;
            self.moved.push(file);
        }
        Ok(())
    }

    /// Undo `move_aside`. A link in the place is Home Manager's new one and is replaced.
    /// Anything else there is left alone, and the old file stays in the backup folder.
    fn put_back(&mut self) {
        for file in std::mem::take(&mut self.moved) {
            let place = self.home_dir.join(file);
            let free = match fs::symlink_metadata(&place) {
                Ok(found) => found.file_type().is_symlink() && fs::remove_file(&place).is_ok(),
                Err(error) => error.kind() == std::io::ErrorKind::NotFound,
            };
            if free && fs::rename(self.moved_path(file), &place).is_ok() {
                self.info(&format!("Put back: ~/{}", file));
            } else {
                self.warn(&format!("Could not put back: ~/{}", file));
                self.moved.push(file);
            }
        }
    }

    /// One line per moved file that brings it back.
    fn way_back(&self, files: &[&str]) -> String {
        files
            .iter()
            .map(|file| format!("  mv ~/.dx/bak/{}/moved/{file} ~/{file}", self.timestamp))
            .collect::<Vec<_>>()
            .join("\n")
    }

    fn backup_directory_recursive(
        &mut self,
        dir: &Path,
        prefix: &str,
        manifest: &mut BackupManifest,
    ) -> Result<()> {
        for entry in fs::read_dir(dir)? {
            let entry = entry?;
            let path = entry.path();
            let name = entry.file_name().to_string_lossy().to_string();

            if path.is_file() {
                let rel_path = path.strip_prefix(&self.home_dir).unwrap_or(&path);
                let backup_key = format!("{}_{}", prefix, name);
                let backup_entry =
                    self.backup_file(&path, &format!("{}/{}", prefix, rel_path.display()))?;
                manifest.files.insert(backup_key, backup_entry);
            } else if path.is_dir() {
                self.backup_directory_recursive(&path, prefix, manifest)?;
            }
        }
        Ok(())
    }

    fn write_backup_manifest(&mut self, manifest: &BackupManifest) -> Result<()> {
        let backup_dir = self.create_backup_dir()?.clone();
        let manifest_path = backup_dir.join("manifest.json");

        if !self.args.dry_run {
            let manifest_json = serde_json::to_string_pretty(manifest)
                .context("Failed to serialize backup manifest")?;

            fs::write(&manifest_path, manifest_json)
                .with_context(|| format!("Failed to write manifest to {:?}", manifest_path))?;
        }

        self.info(&format!("Wrote backup manifest: {:?}", manifest_path));
        Ok(())
    }

    /// Build the configuration and return its activation script. A dry run builds nothing.
    fn build_home_manager(&self) -> Result<Option<PathBuf>> {
        self.info("Building Home Manager configuration...");

        // homeConfigurations is at flake root level, not per-system
        let activation_attr = format!(".#homeConfigurations.{}.activationPackage", self.user);

        // Build the activation package
        let mut build_cmd = Command::new("nix");
        build_cmd
            .args([
                "build",
                "--extra-experimental-features",
                "nix-command flakes",
                "--no-link",
                "--print-out-paths",
                &activation_attr,
            ])
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());

        if self.args.dry_run {
            self.info(&format!("Would run: {:?}", build_cmd));
            return Ok(None);
        }

        let build_output = build_cmd.output().context("Failed to execute nix build")?;

        if !build_output.status.success() {
            let stderr = String::from_utf8_lossy(&build_output.stderr);
            return Err(anyhow!("nix build failed: {}", stderr));
        }

        let activation_path = String::from_utf8(build_output.stdout)?.trim().to_string();

        self.info(&format!("Built activation package: {}", activation_path));

        let activate_script = Path::new(&activation_path).join("activate");
        if activation_path.is_empty() || !activate_script.is_file() {
            return Err(anyhow!(
                "nix build gave no activation script: {:?}",
                activate_script
            ));
        }
        Ok(Some(activate_script))
    }

    fn activate_home_manager(&self, activate_script: &Path) -> Result<()> {
        let activate_output = Command::new(activate_script).output().with_context(|| {
            format!("Failed to execute activation script: {:?}", activate_script)
        })?;

        if !activate_output.status.success() {
            let stderr = String::from_utf8_lossy(&activate_output.stderr);
            return Err(anyhow!("Home Manager activation failed: {}", stderr));
        }

        self.info("Home Manager configuration activated successfully");
        Ok(())
    }

    fn validate_installation(&self) -> Result<()> {
        let dx_path = self.home_dir.join(".dx/bin/dx");

        if !dx_path.exists() {
            return Err(anyhow!(
                "dx binary not found at expected location: {:?}",
                dx_path
            ));
        }

        // Test that dx is executable
        let output = Command::new(&dx_path)
            .arg("--version")
            .output()
            .context("Failed to execute dx --version")?;

        if !output.status.success() {
            return Err(anyhow!("dx --version failed"));
        }

        // Check PATH in a fresh shell
        let path_check = Command::new("bash")
            .args(["-lc", "echo $PATH"])
            .output()
            .context("Failed to check PATH in login shell")?;

        let path_str = String::from_utf8_lossy(&path_check.stdout);
        let expected_path = format!("{}/.dx/bin:/bin:/sbin", self.home_dir.display());

        if path_str.trim() != expected_path {
            self.warn(&format!(
                "PATH may not be correctly set. Expected: {}, Got: {}",
                expected_path,
                path_str.trim()
            ));
        }

        self.info("Installation validation passed");
        Ok(())
    }

    fn run(&mut self) -> Result<()> {
        self.info("Starting dx installation via Home Manager");

        // Preflight checks
        self.preflight_checks()?;

        // Build first: until this has succeeded, nothing may leave its place
        let activate_script = self.build_home_manager()?;

        // Backup legacy files
        let mut manifest = self.find_and_backup_legacy_files()?;

        // Backup Home Manager configuration
        self.backup_home_manager_config(&mut manifest)?;

        // Write backup manifest
        self.write_backup_manifest(&manifest)?;

        // Make room, then activate Home Manager configuration
        let activated = self.move_aside().and_then(|()| match &activate_script {
            Some(script) => self.activate_home_manager(script),
            None => Ok(()),
        });
        if activated.is_err() {
            self.put_back();
        }
        activated?;

        // Validate installation
        self.validate_installation()?;

        // Write installation provenance
        self.write_install_provenance()?;

        self.info("dx installation completed successfully");

        if !manifest.files.is_empty() {
            self.info(&format!(
                "Backed up {} files to ~/.dx/bak/{}",
                manifest.files.len(),
                self.timestamp
            ));
        }

        Ok(())
    }

    fn write_install_provenance(&self) -> Result<()> {
        let provenance = serde_json::json!({
            "installed_at": Utc::now().to_rfc3339(),
            "method": "dx-installer",
            "installer_version": "0.1.0",
            "user": self.user,
            "hostname": self.hostname,
            "path_policy": format!("{}/.dx/bin:/bin:/sbin", self.home_dir.display()),
            "backup_timestamp": self.timestamp,
            "flake_location": std::env::current_dir().ok().map(|p| p.display().to_string()),
        });

        let provenance_path = self.home_dir.join(".dx/install-provenance.json");

        if !self.args.dry_run {
            fs::write(&provenance_path, serde_json::to_string_pretty(&provenance)?)
                .with_context(|| format!("Failed to write provenance to {:?}", provenance_path))?;
        }

        self.info(&format!(
            "Wrote installation provenance: {:?}",
            provenance_path
        ));
        Ok(())
    }
}

fn main() -> Result<()> {
    let args = Args::parse();
    let mut context = InstallContext::new(args)?;

    if let Err(e) = context.run() {
        context.error(&format!("Installation failed: {}", e));

        // Print rollback instructions
        if !context.args.quiet {
            eprintln!();
            if context.moved.is_empty() {
                eprintln!("Your shell files and Home Manager configuration are in their places.");
            } else {
                eprintln!("=== ROLLBACK INSTRUCTIONS ===");
                eprintln!("To bring back your earlier files:");
                eprintln!("{}", context.way_back(&context.moved));
                if context.moved.contains(&HM_CONFIG) {
                    eprintln!("Then, to use your earlier Home Manager configuration again:");
                    eprintln!("  nix run home-manager -- switch");
                }
            }
        }

        return Err(e);
    }

    Ok(())
}
