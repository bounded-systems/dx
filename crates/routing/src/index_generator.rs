use anyhow::Result;
use std::{
    collections::HashSet,
    env, fs,
    io::{self, BufRead, BufReader},
    path::{Path, PathBuf},
    process::Command,
};

use crate::command_index::{
    CommandCategorizer, CommandCategory, CommandEntry, CommandIndex, IndexSource,
};

/// Generator for comprehensive command index
pub struct IndexGenerator {
    categorizer: CommandCategorizer,
    platform: String,
}

impl IndexGenerator {
    /// Create a new index generator
    pub fn new() -> Result<Self> {
        let platform = Self::detect_platform();

        Ok(Self {
            categorizer: CommandCategorizer::default(),
            platform,
        })
    }

    /// Detect current platform identifier
    fn detect_platform() -> String {
        let triple = target_lexicon::HOST;
        format!("{}-{}", triple.architecture, triple.operating_system)
    }

    /// Generate command index from stdin (preferred for zsh $commands)
    pub fn generate_from_stdin(&self) -> Result<CommandIndex> {
        let stdin = io::stdin();
        let reader = BufReader::new(stdin);

        let mut index = CommandIndex::new(self.platform.clone());
        let mut seen_commands = HashSet::new();

        for line in reader.lines() {
            let command_name = line?.trim().to_string();

            if command_name.is_empty() {
                continue;
            }

            // Skip duplicates
            if seen_commands.contains(&command_name) {
                continue;
            }
            seen_commands.insert(command_name.clone());

            // Resolve command path using shell's which
            if let Some(host_path) = self.resolve_command_path(&command_name)? {
                let category = self.categorizer.categorize(&command_name, &host_path);

                let mut entry = CommandEntry::new(
                    command_name,
                    host_path,
                    category,
                    self.platform.clone(),
                    IndexSource::ZshCommands,
                );

                // Add curated hint if applicable
                if category == CommandCategory::NixPreferred {
                    if let Some(flake_attr) = self.get_curated_mapping(&entry.name) {
                        let entry_name = entry.name.clone();
                        entry = entry.with_curated_hint(flake_attr.clone(), entry_name);
                    }
                }

                index.add_command(entry);
            }
        }

        Ok(index)
    }

    /// Generate command index by scanning filesystem directories
    pub fn generate_from_scan(&self) -> Result<CommandIndex> {
        let mut index = CommandIndex::new(self.platform.clone());
        let mut seen_commands = HashSet::new();

        // Scan standard directories
        let scan_dirs = vec!["/bin", "/sbin", "/usr/bin"];

        for scan_dir in scan_dirs {
            if let Ok(entries) = fs::read_dir(scan_dir) {
                for entry in entries.flatten() {
                    let path = entry.path();

                    // Skip directories and non-executable files
                    if !path.is_file() || !self.is_executable(&path) {
                        continue;
                    }

                    let command_name = match path.file_name().and_then(|n| n.to_str()) {
                        Some(name) => name.to_string(),
                        None => continue,
                    };

                    // Skip duplicates (prefer earlier directories)
                    if seen_commands.contains(&command_name) {
                        continue;
                    }
                    seen_commands.insert(command_name.clone());

                    let host_path = path.to_string_lossy().to_string();
                    let category = self.categorizer.categorize(&command_name, &host_path);

                    let mut entry = CommandEntry::new(
                        command_name,
                        host_path,
                        category,
                        self.platform.clone(),
                        IndexSource::Scan,
                    );

                    // Add curated hint if applicable
                    if category == CommandCategory::NixPreferred {
                        if let Some(flake_attr) = self.get_curated_mapping(&entry.name) {
                            let entry_name = entry.name.clone();
                            entry = entry.with_curated_hint(flake_attr.clone(), entry_name);
                        }
                    }

                    index.add_command(entry);
                }
            }
        }

        Ok(index)
    }

    /// Resolve command path using system's which command
    fn resolve_command_path(&self, command: &str) -> Result<Option<String>> {
        let output = match Command::new("which").arg(command).output() {
            Ok(output) => output,
            Err(_) => {
                // 'which' command not available (e.g., in minimal build environments)
                return Ok(None);
            }
        };

        if output.status.success() {
            let path = String::from_utf8_lossy(&output.stdout).trim().to_string();
            if !path.is_empty() && Path::new(&path).exists() {
                Ok(Some(path))
            } else {
                Ok(None)
            }
        } else {
            Ok(None)
        }
    }

    /// Check if a file is executable
    fn is_executable(&self, path: &Path) -> bool {
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            if let Ok(metadata) = fs::metadata(path) {
                let permissions = metadata.permissions();
                // Check if any execute bit is set
                permissions.mode() & 0o111 != 0
            } else {
                false
            }
        }

        #[cfg(not(unix))]
        {
            // On non-Unix systems, assume files in bin directories are executable
            path.extension()
                .and_then(|ext| ext.to_str())
                .map(|ext| ext.to_lowercase())
                .map(|ext| ext == "exe")
                .unwrap_or(false)
        }
    }

    /// Get curated Nix mapping for a tool using the comprehensive curated resolver
    fn get_curated_mapping(&self, tool: &str) -> Option<String> {
        // Use the curated resolver to get accurate mappings
        if let Ok(curated_resolver) = crate::curated::CuratedResolver::new() {
            if let Ok(Some(resolved)) = curated_resolver.resolve(tool, &self.platform) {
                return Some(resolved.flake_attr);
            }
        }

        // Fallback to hardcoded mappings for essential tools that might not be in the resolver yet
        match tool {
            "ls" | "cp" | "mv" | "rm" | "cat" | "head" | "tail" | "sort" | "uniq" | "cut"
            | "tr" => Some("coreutils".to_string()),
            "find" | "xargs" | "locate" => Some("findutils".to_string()),
            "sed" => Some("gnused".to_string()),
            "awk" => Some("gawk".to_string()),
            "tar" => Some("gnutar".to_string()),
            "make" => Some("gnumake".to_string()),
            _ => None,
        }
    }

    /// Get the default index file path
    pub fn get_index_path() -> Result<PathBuf> {
        let state_dir = if let Some(xdg_state) = env::var_os("XDG_STATE_HOME") {
            PathBuf::from(xdg_state)
        } else if let Some(home) = env::var_os("HOME") {
            PathBuf::from(home).join(".local/state")
        } else {
            return Err(anyhow::anyhow!(
                "Cannot determine state directory (no $XDG_STATE_HOME or $HOME)"
            ));
        };

        Ok(state_dir
            .join("dx")
            .join("router")
            .join("command-index.json"))
    }

    /// Generate and save index to default location
    /// Saves both JSON (for human inspection) and bincode (for shim performance)
    pub fn generate_and_save(&self, use_stdin: bool) -> Result<(CommandIndex, PathBuf)> {
        let index = if use_stdin {
            self.generate_from_stdin()
        } else {
            self.generate_from_scan()
        }?;

        let base_path = Self::get_index_path()?.with_file_name("command-index"); // Remove extension to let save_with_bincode add .json/.bin

        let (json_path, _bincode_path) = index.save_with_bincode(&base_path)?;

        // Return the JSON path for backward compatibility
        Ok((index, json_path))
    }
}

/// Print index generation summary
pub fn print_index_summary(index: &CommandIndex, quiet: bool) {
    if quiet {
        // Single line summary for quiet mode
        println!(
            "indexed {} commands: {} baseline, {} nix-preferred, {} macos-essential, {} on-demand",
            index.metadata.count,
            index.metadata.coverage.system_baseline,
            index.metadata.coverage.nix_preferred,
            index.metadata.coverage.macos_essential,
            index.metadata.coverage.on_demand_host
        );
    } else {
        // Detailed summary
        println!(
            "dx router: indexed {} commands for {}",
            index.metadata.count, index.metadata.platform
        );

        let coverage = index.get_coverage_percentages();
        println!();
        println!("Coverage by category:");
        println!(
            "  system_baseline:  {:3} commands ({:5.1}%)",
            index.metadata.coverage.system_baseline, coverage.system_baseline
        );
        println!(
            "  nix_preferred:    {:3} commands ({:5.1}%)",
            index.metadata.coverage.nix_preferred, coverage.nix_preferred
        );
        println!(
            "  macos_essential:  {:3} commands ({:5.1}%)",
            index.metadata.coverage.macos_essential, coverage.macos_essential
        );
        println!(
            "  on_demand_host:   {:3} commands ({:5.1}%)",
            index.metadata.coverage.on_demand_host, coverage.on_demand_host
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    #[test]
    fn test_index_generator_creation() -> Result<()> {
        let generator = IndexGenerator::new()?;
        assert!(!generator.platform.is_empty());
        Ok(())
    }

    #[test]
    fn test_curated_mappings() {
        let generator = IndexGenerator::new().unwrap();

        assert_eq!(
            generator.get_curated_mapping("git"),
            Some("git".to_string())
        );
        assert_eq!(
            generator.get_curated_mapping("make"),
            Some("gnumake".to_string())
        );
        assert_eq!(generator.get_curated_mapping("nonexistent"), None);
    }

    #[test]
    fn test_path_resolution() -> Result<()> {
        let generator = IndexGenerator::new()?;

        // Test with a command that shouldn't exist
        assert!(generator
            .resolve_command_path("nonexistent-command-xyz-unique-name")?
            .is_none());

        // Test which command resolution - skip test if which is not available (build environments)
        match generator.resolve_command_path("sh") {
            Ok(Some(path)) => {
                assert!(path.contains("sh"));
                assert!(Path::new(&path).exists());
            }
            Ok(None) => {
                // sh not found - this can happen in minimal build environments
                eprintln!("Warning: 'sh' command not found via 'which' - probably in minimal build environment");
            }
            Err(_) => {
                // 'which' command not available - skip test
                eprintln!("Warning: 'which' command not available - skipping path resolution test");
                return Ok(()); // Consider this test passed since it's environment dependent
            }
        }

        Ok(())
    }
}
