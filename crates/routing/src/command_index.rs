use anyhow::{Context, Result};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::{
    collections::HashMap,
    fs,
    path::{Path, PathBuf},
};

/// Schema for comprehensive command index used by dx router
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CommandIndex {
    /// Metadata about the index
    pub metadata: IndexMetadata,

    /// Map of command name to command entry
    pub commands: HashMap<String, CommandEntry>,
}

/// Metadata about the command index generation
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct IndexMetadata {
    /// When the index was generated
    pub generated_at: DateTime<Utc>,

    /// Platform identifier (e.g., "aarch64-darwin", "x86_64-linux")
    pub platform: String,

    /// Total number of commands indexed
    pub count: usize,

    /// Coverage statistics
    pub coverage: IndexCoverage,
}

/// Coverage statistics for different command categories
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct IndexCoverage {
    /// Number of system baseline commands (/bin, /sbin)
    pub system_baseline: usize,

    /// Number of Nix-preferred commands (have curated mappings)
    pub nix_preferred: usize,

    /// Number of macOS essential commands (require host paths)
    pub macos_essential: usize,

    /// Number of on-demand host commands (everything else)
    pub on_demand_host: usize,
}

/// Entry for a single command in the index
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CommandEntry {
    /// Command name (e.g., "git", "ssh", "ls")
    pub name: String,

    /// Absolute path to the host binary (if found)
    pub host_path: String,

    /// Category determining how this command should be routed
    pub category: CommandCategory,

    /// Platform this entry applies to
    pub platform: String,

    /// How this command was discovered
    pub source: IndexSource,

    /// Hint for Nix routing (if applicable)
    #[serde(skip_serializing_if = "Option::is_none")]
    pub curated_hint: Option<CuratedHint>,

    /// When this entry was last verified to exist
    pub last_verified_at: DateTime<Utc>,
}

/// Categories for command routing behavior
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Hash)]
pub enum CommandCategory {
    /// Commands in /bin or /sbin that are always available (no routing needed)
    #[serde(rename = "system_baseline")]
    SystemBaseline,

    /// Developer tools that should prefer Nix versions when available
    #[serde(rename = "nix_preferred")]
    NixPreferred,

    /// Essential macOS system tools that must use host paths
    #[serde(rename = "macos_essential")]
    MacOSEssential,

    /// Other host commands available on-demand via dx route
    #[serde(rename = "on_demand_host")]
    OnDemandHost,
}

/// How a command was discovered for indexing
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
pub enum IndexSource {
    /// Discovered by scanning filesystem directories
    #[serde(rename = "scan")]
    Scan,

    /// Provided by shell $commands variable (e.g., zsh)
    #[serde(rename = "zsh-commands")]
    ZshCommands,
}

/// Hint for routing through curated Nix mappings
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CuratedHint {
    /// Nixpkgs flake attribute (e.g., "git", "ripgrep")
    pub flake_attr: String,

    /// Binary name within the package (usually same as command name)
    pub bin: String,
}

impl CommandIndex {
    /// Create a new empty command index
    pub fn new(platform: String) -> Self {
        Self {
            metadata: IndexMetadata {
                generated_at: Utc::now(),
                platform: platform.clone(),
                count: 0,
                coverage: IndexCoverage {
                    system_baseline: 0,
                    nix_preferred: 0,
                    macos_essential: 0,
                    on_demand_host: 0,
                },
            },
            commands: HashMap::new(),
        }
    }

    /// Add a command entry to the index
    pub fn add_command(&mut self, entry: CommandEntry) {
        // Update coverage statistics
        match entry.category {
            CommandCategory::SystemBaseline => self.metadata.coverage.system_baseline += 1,
            CommandCategory::NixPreferred => self.metadata.coverage.nix_preferred += 1,
            CommandCategory::MacOSEssential => self.metadata.coverage.macos_essential += 1,
            CommandCategory::OnDemandHost => self.metadata.coverage.on_demand_host += 1,
        }

        self.commands.insert(entry.name.clone(), entry);
        self.metadata.count = self.commands.len();
    }

    /// Load command index from file
    pub fn load_from_file(path: &PathBuf) -> Result<Self> {
        let content = fs::read_to_string(path)
            .with_context(|| format!("Failed to read command index from {}", path.display()))?;

        let index: CommandIndex = serde_json::from_str(&content).with_context(|| {
            format!("Failed to parse command index JSON from {}", path.display())
        })?;

        Ok(index)
    }

    /// Alias for backward compatibility
    pub fn load(path: &PathBuf) -> Result<Self> {
        Self::load_from_file(path)
    }

    /// Save command index to file
    pub fn save_to_file(&self, path: &PathBuf) -> Result<()> {
        // Create parent directory if it doesn't exist
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)
                .with_context(|| format!("Failed to create directory {}", parent.display()))?;
        }

        let json = serde_json::to_string_pretty(self)
            .context("Failed to serialize command index to JSON")?;

        fs::write(path, json)
            .with_context(|| format!("Failed to write command index to {}", path.display()))?;

        Ok(())
    }

    /// Look up a command entry by name
    pub fn get_command(&self, name: &str) -> Option<&CommandEntry> {
        self.commands.get(name)
    }

    /// Get coverage percentage for each category
    pub fn get_coverage_percentages(&self) -> CoveragePercentages {
        let total = self.metadata.count as f64;
        if total == 0.0 {
            return CoveragePercentages::default();
        }

        CoveragePercentages {
            system_baseline: (self.metadata.coverage.system_baseline as f64 / total) * 100.0,
            nix_preferred: (self.metadata.coverage.nix_preferred as f64 / total) * 100.0,
            macos_essential: (self.metadata.coverage.macos_essential as f64 / total) * 100.0,
            on_demand_host: (self.metadata.coverage.on_demand_host as f64 / total) * 100.0,
        }
    }

    /// Generate a fast shim index optimized for dx-shim binary loading
    /// This is a simplified structure for maximum loading performance
    pub fn to_fast_shim_index(&self) -> FastShimIndex {
        let mut entries = HashMap::new();
        let mut macos_essential = std::collections::HashSet::new();

        for (name, entry) in &self.commands {
            match entry.category {
                CommandCategory::SystemBaseline | CommandCategory::OnDemandHost => {
                    // For these categories, use host path directly
                    entries.insert(name.clone(), entry.host_path.clone());
                }
                CommandCategory::MacOSEssential => {
                    // Track as essential and use host path
                    macos_essential.insert(name.clone());
                    entries.insert(name.clone(), entry.host_path.clone());
                }
                CommandCategory::NixPreferred => {
                    // For Nix-preferred tools, we'll need runtime resolution
                    // For now, fallback to host path
                    entries.insert(name.clone(), entry.host_path.clone());
                }
            }
        }

        FastShimIndex {
            entries,
            macos_essential,
        }
    }

    /// Save both JSON and bincode versions for compatibility
    pub fn save_with_bincode(&self, base_path: &Path) -> Result<(PathBuf, PathBuf)> {
        // Save JSON version
        let json_path = base_path.with_extension("json");
        self.save_to_file(&json_path)?;

        // Save bincode version for shim performance
        let bincode_path = base_path.with_extension("bin");
        let fast_index = self.to_fast_shim_index();

        // Create parent directory if it doesn't exist
        if let Some(parent) = bincode_path.parent() {
            fs::create_dir_all(parent)
                .with_context(|| format!("Failed to create directory {}", parent.display()))?;
        }

        let encoded =
            bincode::serialize(&fast_index).context("Failed to serialize fast index to bincode")?;

        fs::write(&bincode_path, encoded).with_context(|| {
            format!(
                "Failed to write bincode index to {}",
                bincode_path.display()
            )
        })?;

        Ok((json_path, bincode_path))
    }
}

/// Fast index structure optimized for dx-shim loading performance
/// This is the structure that dx-shim loads at startup for <1ms initialization
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FastShimIndex {
    /// Direct command name -> absolute path mapping for fastest lookup
    pub entries: HashMap<String, String>,

    /// Set of macOS essential commands that must use host paths
    pub macos_essential: std::collections::HashSet<String>,
}

impl FastShimIndex {
    /// Load from bincode file
    pub fn load_from_bincode(path: &PathBuf) -> Result<Self> {
        let bytes = fs::read(path)
            .with_context(|| format!("Failed to read bincode index from {}", path.display()))?;

        let index: FastShimIndex = bincode::deserialize(&bytes).with_context(|| {
            format!(
                "Failed to deserialize bincode index from {}",
                path.display()
            )
        })?;

        Ok(index)
    }

    /// Load from JSON file (fallback)
    pub fn load_from_json(path: &PathBuf) -> Result<Self> {
        let content = fs::read_to_string(path)
            .with_context(|| format!("Failed to read JSON index from {}", path.display()))?;

        let full_index: CommandIndex = serde_json::from_str(&content)
            .with_context(|| format!("Failed to parse JSON index from {}", path.display()))?;

        Ok(full_index.to_fast_shim_index())
    }
}

/// Coverage percentages for reporting
#[derive(Debug, Clone, Default)]
pub struct CoveragePercentages {
    pub system_baseline: f64,
    pub nix_preferred: f64,
    pub macos_essential: f64,
    pub on_demand_host: f64,
}

impl CommandEntry {
    /// Create a new command entry
    pub fn new(
        name: String,
        host_path: String,
        category: CommandCategory,
        platform: String,
        source: IndexSource,
    ) -> Self {
        Self {
            name,
            host_path,
            category,
            platform,
            source,
            curated_hint: None,
            last_verified_at: Utc::now(),
        }
    }

    /// Add a curated hint for Nix routing
    pub fn with_curated_hint(mut self, flake_attr: String, bin: String) -> Self {
        self.curated_hint = Some(CuratedHint { flake_attr, bin });
        self
    }

    /// Check if this command should emit warnings when routed to host
    pub fn should_warn(&self) -> bool {
        match self.category {
            CommandCategory::SystemBaseline => false, // No warnings for baseline
            CommandCategory::NixPreferred => true,    // Warn: prefer Nix version
            CommandCategory::MacOSEssential => true,  // Warn: using host system tool
            CommandCategory::OnDemandHost => true,    // Warn: using uncategorized host tool
        }
    }
}

/// Determine command category based on various factors
pub struct CommandCategorizer {
    /// macOS essential tools that must use host paths
    pub macos_essential_tools: Vec<String>,

    /// Tools that have curated Nix mappings available
    pub curated_tools: Vec<String>,
}

impl Default for CommandCategorizer {
    /// Create default categorizer with comprehensive tool lists from curated mappings
    fn default() -> Self {
        Self {
            macos_essential_tools: vec![
                "ssh".to_string(),
                "xcrun".to_string(),
                "codesign".to_string(),
                "security".to_string(),
                "open".to_string(),
                "rsync".to_string(),
            ],
            curated_tools: vec![
                // Version control
                "git".to_string(),
                "git-lfs".to_string(),
                "gh".to_string(),
                // Network tools
                "curl".to_string(),
                "wget".to_string(),
                // Data processing
                "jq".to_string(),
                "yq".to_string(),
                // Build tools
                "make".to_string(),
                "cmake".to_string(),
                "ninja".to_string(),
                "just".to_string(),
                "pkg-config".to_string(),
                // Compression/archiving
                "tar".to_string(),
                "unzip".to_string(),
                "zip".to_string(),
                "gzip".to_string(),
                "zstd".to_string(),
                // Security/crypto
                "gpg".to_string(),
                "openssl".to_string(),
                "age".to_string(),
                "sops".to_string(),
                // Development tools
                "cargo".to_string(),
                "rustc".to_string(),
                "rustfmt".to_string(),
                "clippy".to_string(),
                "rust-analyzer".to_string(),
                // Runtime environments
                "node".to_string(),
                "npm".to_string(),
                "npx".to_string(),
                "yarn".to_string(),
                "pnpm".to_string(),
                "bun".to_string(),
                "python".to_string(),
                "python3".to_string(),
                "pip".to_string(),
                "ruby".to_string(),
                "gem".to_string(),
                "go".to_string(),
                "deno".to_string(),
                // Container tools
                "docker".to_string(),
                "docker-compose".to_string(),
                // Kubernetes tools
                "kubectl".to_string(),
                "helm".to_string(),
                "kustomize".to_string(),
                // Infrastructure tools
                "terraform".to_string(),
                "terragrunt".to_string(),
                "awscli".to_string(),
                "aws".to_string(),
                // Text/search tools
                "bat".to_string(),
                "rg".to_string(),
                "ripgrep".to_string(),
                "fd".to_string(),
                "fzf".to_string(),
                "tree".to_string(),
                // GNU coreutils (prefer over BSD versions on macOS)
                "ls".to_string(),
                "find".to_string(),
                "sed".to_string(),
                "awk".to_string(),
                // Nix tools
                "nix".to_string(),
                "direnv".to_string(),
            ],
        }
    }
}

impl CommandCategorizer {
    /// Categorize a command based on its name and path
    pub fn categorize(&self, name: &str, path: &str) -> CommandCategory {
        // System baseline: anything in /bin or /sbin
        if path.starts_with("/bin/") || path.starts_with("/sbin/") {
            return CommandCategory::SystemBaseline;
        }

        // macOS essential tools
        if self.macos_essential_tools.contains(&name.to_string()) {
            return CommandCategory::MacOSEssential;
        }

        // Nix preferred: tools with curated mappings
        if self.curated_tools.contains(&name.to_string()) {
            return CommandCategory::NixPreferred;
        }

        // Everything else is on-demand host
        CommandCategory::OnDemandHost
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    #[test]
    fn test_command_index_creation() {
        let mut index = CommandIndex::new("aarch64-darwin".to_string());

        let entry = CommandEntry::new(
            "git".to_string(),
            "/usr/bin/git".to_string(),
            CommandCategory::NixPreferred,
            "aarch64-darwin".to_string(),
            IndexSource::Scan,
        );

        index.add_command(entry);

        assert_eq!(index.metadata.count, 1);
        assert_eq!(index.metadata.coverage.nix_preferred, 1);
        assert!(index.get_command("git").is_some());
    }

    #[test]
    fn test_command_categorization() {
        let categorizer = CommandCategorizer::default();

        // System baseline
        assert_eq!(
            categorizer.categorize("ls", "/bin/ls"),
            CommandCategory::SystemBaseline
        );

        // macOS essential
        assert_eq!(
            categorizer.categorize("ssh", "/usr/bin/ssh"),
            CommandCategory::MacOSEssential
        );

        // Nix preferred
        assert_eq!(
            categorizer.categorize("git", "/usr/bin/git"),
            CommandCategory::NixPreferred
        );

        // On-demand host
        assert_eq!(
            categorizer.categorize("obscure-tool", "/usr/bin/obscure-tool"),
            CommandCategory::OnDemandHost
        );
    }

    #[test]
    fn test_index_serialization() -> Result<()> {
        let temp_dir = TempDir::new()?;
        let index_path = temp_dir.path().join("command-index.json");

        let mut index = CommandIndex::new("aarch64-darwin".to_string());

        let entry = CommandEntry::new(
            "git".to_string(),
            "/usr/bin/git".to_string(),
            CommandCategory::NixPreferred,
            "aarch64-darwin".to_string(),
            IndexSource::ZshCommands,
        )
        .with_curated_hint("git".to_string(), "git".to_string());

        index.add_command(entry);

        // Save and reload
        index.save_to_file(&index_path)?;
        let loaded_index = CommandIndex::load_from_file(&index_path)?;

        assert_eq!(loaded_index.metadata.count, 1);
        assert_eq!(loaded_index.metadata.platform, "aarch64-darwin");

        let git_cmd = loaded_index.get_command("git").unwrap();
        assert_eq!(git_cmd.category, CommandCategory::NixPreferred);
        assert_eq!(git_cmd.source, IndexSource::ZshCommands);
        assert!(git_cmd.curated_hint.is_some());

        Ok(())
    }
}
