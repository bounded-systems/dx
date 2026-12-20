pub mod command_index;
pub mod curated;
pub mod host_index;
pub mod index_generator;
pub mod project_map;
pub mod resolver;

use anyhow::{Context, Result};
use cache::{CacheEntry, CacheKey, EntrySource, LookupCache};
use config::DxConfig;
use std::{env, path::PathBuf, process::Command};

/// Routing mode for command execution
#[derive(Debug, Clone, Copy)]
pub enum RouteMode {
    /// Execute the command (replaces current process)
    Exec,
    /// Print the resolved store path and exit
    PrintPath,
    /// Explain the resolution process and exit
    Explain,
}

/// Resolution context for commands
#[derive(Debug, Clone)]
pub struct RouteContext {
    pub platform: String,
    pub project_id: String,
    pub flake_lock_digest: String,
    pub devshell_map_digest: String,
}

impl RouteContext {
    pub fn detect() -> Result<Self> {
        let platform = Self::detect_platform();
        let project_id = Self::detect_project_id()?;
        let flake_lock_digest = Self::compute_flake_lock_digest()?;
        let devshell_map_digest = Self::compute_devshell_map_digest()?;

        Ok(Self {
            platform,
            project_id,
            flake_lock_digest,
            devshell_map_digest,
        })
    }

    fn detect_platform() -> String {
        // Use target-lexicon for consistent platform detection
        let triple = target_lexicon::HOST;
        format!("{}-{}", triple.architecture, triple.operating_system)
    }

    fn detect_project_id() -> Result<String> {
        // Try to find git repository root and use it as project identifier
        if let Ok(current_dir) = env::current_dir() {
            let mut dir = current_dir.as_path();

            while let Some(parent) = dir.parent() {
                let git_dir = dir.join(".git");
                if git_dir.exists() {
                    // Use the directory name as project ID
                    return Ok(dir
                        .file_name()
                        .unwrap_or_default()
                        .to_string_lossy()
                        .to_string());
                }
                dir = parent;
            }
        }

        // Fallback to a generic identifier
        Ok("unknown".to_string())
    }

    fn compute_flake_lock_digest() -> Result<String> {
        // Look for flake.lock and compute its content hash
        if let Ok(current_dir) = env::current_dir() {
            let mut dir = current_dir.as_path();

            while let Some(parent) = dir.parent() {
                let flake_lock = dir.join("flake.lock");
                if flake_lock.exists() {
                    let content =
                        std::fs::read(&flake_lock).context("Failed to read flake.lock")?;

                    use std::collections::hash_map::DefaultHasher;
                    use std::hash::{Hash, Hasher};

                    let mut hasher = DefaultHasher::new();
                    content.hash(&mut hasher);
                    return Ok(format!("{:x}", hasher.finish()));
                }
                dir = parent;
            }
        }

        // No flake.lock found
        Ok("none".to_string())
    }

    fn compute_devshell_map_digest() -> Result<String> {
        // TODO: Look for project-specific command maps and hash them
        Ok("none".to_string())
    }
}

/// Main command router
pub struct CommandRouter<C: LookupCache> {
    cache: C,
    config: DxConfig,
    curated_resolver: curated::CuratedResolver,
    project_resolver: project_map::ProjectMapResolver,
}

impl<C: LookupCache> CommandRouter<C> {
    pub fn new(cache: C, config: DxConfig) -> Result<Self> {
        let curated_resolver = curated::CuratedResolver::new()?;
        let project_resolver = project_map::ProjectMapResolver::new(&config.devshell)?;

        Ok(Self {
            cache,
            config,
            curated_resolver,
            project_resolver,
        })
    }

    /// Route a command through the resolution pipeline
    pub fn route(&self, tool: &str, args: &[String], mode: RouteMode) -> Result<()> {
        let context = RouteContext::detect()?;

        match mode {
            RouteMode::Explain => {
                self.explain_resolution(tool, &context)?;
                return Ok(());
            }
            RouteMode::PrintPath => {
                if let Some(store_path) = self.resolve_tool(tool, &context)? {
                    println!("{}", store_path);
                    return Ok(());
                } else {
                    std::process::exit(127);
                }
            }
            RouteMode::Exec => {
                if let Some(store_path) = self.resolve_tool(tool, &context)? {
                    self.exec_tool(&store_path, args)?;
                } else {
                    std::process::exit(127);
                }
            }
        }

        Ok(())
    }

    fn resolve_tool(&self, tool: &str, context: &RouteContext) -> Result<Option<String>> {
        let cache_key = CacheKey {
            tool: tool.to_string(),
            platform: context.platform.clone(),
            project_id: context.project_id.clone(),
            flake_lock_digest: context.flake_lock_digest.clone(),
            devshell_map_digest: context.devshell_map_digest.clone(),
        };

        // 1. Try cache first (hot path)
        if let Some(entry) = self.cache.get(&cache_key)? {
            // Verify store path still exists
            if PathBuf::from(&entry.store_path).exists() {
                return Ok(Some(entry.store_path));
            } else {
                // Cache is stale, continue with resolution
            }
        }

        // 2. Try project-specific resolver
        if let Some(resolved) = self.project_resolver.resolve(tool, &context.platform)? {
            let store_path = self.realize_package(&resolved.flake_attr, &resolved.bin)?;
            if let Some(store_path) = store_path {
                let entry = CacheEntry {
                    tool: tool.to_string(),
                    store_path: store_path.clone(),
                    pkg_attr: Some(resolved.flake_attr),
                    version: None, // TODO: extract version
                    source: EntrySource::Project,
                    created_at: chrono::Utc::now(),
                    last_verified_at: Some(chrono::Utc::now()),
                };

                self.cache.put(cache_key, entry)?;
                return Ok(Some(store_path));
            }
        }

        // 3. Try curated resolver
        if let Some(resolved) = self.curated_resolver.resolve(tool, &context.platform)? {
            let store_path = self.realize_package(&resolved.flake_attr, &resolved.bin)?;
            if let Some(store_path) = store_path {
                let entry = CacheEntry {
                    tool: tool.to_string(),
                    store_path: store_path.clone(),
                    pkg_attr: Some(resolved.flake_attr),
                    version: None, // TODO: extract version
                    source: EntrySource::Curated,
                    created_at: chrono::Utc::now(),
                    last_verified_at: Some(chrono::Utc::now()),
                };

                self.cache.put(cache_key, entry)?;
                return Ok(Some(store_path));
            }
        }

        // 4. TODO: Try dynamic resolver (nix-index) if enabled

        Ok(None)
    }

    fn realize_package(&self, flake_attr: &str, bin: &str) -> Result<Option<String>> {
        // Use pinned nix binary if available, otherwise fall back to PATH
        let nix_cmd = self.config.pins.nix.as_deref().unwrap_or("nix");

        let output = Command::new(nix_cmd)
            .arg("build")
            .arg("--no-link")
            .arg("--print-out-paths")
            .arg(format!("nixpkgs#{}", flake_attr))
            .output()
            .with_context(|| format!("Failed to run nix build using {}", nix_cmd))?;

        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            eprintln!("nix build failed for {}: {}", flake_attr, stderr);
            return Ok(None);
        }

        let store_path = String::from_utf8_lossy(&output.stdout).trim().to_string();
        let bin_path = PathBuf::from(&store_path).join("bin").join(bin);

        if bin_path.exists() && bin_path.is_file() {
            Ok(Some(bin_path.to_string_lossy().to_string()))
        } else {
            Ok(None)
        }
    }

    fn exec_tool(&self, store_path: &str, args: &[String]) -> Result<()> {
        // On Unix, replace current process with execve
        #[cfg(unix)]
        {
            use std::os::unix::process::CommandExt;
            let err = Command::new(store_path).args(args).exec(); // This replaces the current process
            Err(anyhow::anyhow!("exec failed: {}", err))
        }

        // On non-Unix, run and exit with same code
        #[cfg(not(unix))]
        {
            let status = Command::new(store_path)
                .args(args)
                .status()
                .context("Failed to execute tool")?;

            std::process::exit(status.code().unwrap_or(1));
        }
    }

    fn explain_resolution(&self, tool: &str, context: &RouteContext) -> Result<()> {
        println!("dx router explanation for '{}':", tool);
        println!("  Platform: {}", context.platform);
        println!("  Project: {}", context.project_id);
        println!("  Flake lock: {}", context.flake_lock_digest);

        // Check each resolver in order
        println!("\\nResolution pipeline:");

        // 1. Project resolver
        println!("  1. Project map resolver:");
        match self.project_resolver.resolve(tool, &context.platform)? {
            Some(resolved) => {
                println!("     ✓ Found: {} -> {}", tool, resolved.flake_attr);
            }
            None => {
                println!("     - Not found in project maps");
            }
        }

        // 2. Curated resolver
        println!("  2. Curated resolver:");
        match self.curated_resolver.resolve(tool, &context.platform)? {
            Some(resolved) => {
                println!("     ✓ Found: {} -> {}", tool, resolved.flake_attr);
            }
            None => {
                println!("     - Not found in curated mapping");
            }
        }

        // 3. Cache status
        let cache_key = CacheKey {
            tool: tool.to_string(),
            platform: context.platform.clone(),
            project_id: context.project_id.clone(),
            flake_lock_digest: context.flake_lock_digest.clone(),
            devshell_map_digest: context.devshell_map_digest.clone(),
        };

        println!("\\nCache status:");
        match self.cache.get(&cache_key)? {
            Some(entry) => {
                println!(
                    "  ✓ Cached: {} (source: {:?})",
                    entry.store_path, entry.source
                );
                println!("    Created: {}", entry.created_at);
            }
            None => {
                println!("  - Not cached");
            }
        }

        Ok(())
    }
}

/// Resolved package information
#[derive(Debug, Clone)]
pub struct ResolvedPackage {
    pub flake_attr: String,
    pub bin: String,
}
