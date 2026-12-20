use crate::errors::{DxError, Result};
use crate::suggest::SuggestProvider;
use crate::xdg_paths::DxPaths;
use routing::command_index::CommandIndex;
use routing::index_generator::IndexGenerator;
use std::env;

/// Router functionality module for dx CLI
pub struct RouterManager;

impl RouterManager {
    /// Handle dx router index refresh command
    pub fn handle_index_refresh(use_stdin: bool, quiet: bool) -> Result<()> {
        let generator = IndexGenerator::new().map_err(|e| {
            DxError::new(
                crate::errors::DxErrorCode::DXE1001,
                format!("Failed to create index generator: {}", e),
            )
        })?;

        let (index, path) = generator.generate_and_save(use_stdin).map_err(|e| {
            DxError::new(
                crate::errors::DxErrorCode::DXE1001,
                format!("Failed to generate index: {}", e),
            )
        })?;

        // Print summary unless quiet
        if !quiet {
            routing::index_generator::print_index_summary(&index, quiet);
            eprintln!();
            eprintln!("Index saved to: {}", path.display());
        }

        Ok(())
    }

    /// Handle dx router index status command
    pub fn handle_index_status() -> Result<()> {
        let dx_paths = DxPaths::new().map_err(|_| {
            DxError::new(
                crate::errors::DxErrorCode::DXE1001,
                "Failed to initialize DX paths",
            )
        })?;

        let index_path = dx_paths
            .state_root
            .join("router")
            .join("command-index.json");

        if !index_path.exists() {
            println!("Index status: not found");
            println!("Expected location: {}", index_path.display());
            println!("Run 'dx router index refresh' to create it.");
            return Ok(());
        }

        // Load and display index metadata
        let index = CommandIndex::load(&index_path).map_err(|e| {
            DxError::new(
                crate::errors::DxErrorCode::DXE1001,
                format!("Failed to load index: {}", e),
            )
        })?;

        println!("Index status: found");
        println!("Location: {}", index_path.display());
        println!("Platform: {}", index.metadata.platform);
        println!(
            "Generated: {}",
            index.metadata.generated_at.format("%Y-%m-%d %H:%M:%S UTC")
        );
        println!();

        let total_commands = index.commands.len();
        let mut by_category = std::collections::HashMap::new();

        for entry in index.commands.values() {
            *by_category.entry(&entry.category).or_insert(0) += 1;
        }

        println!("Commands by category:");
        for (category, count) in by_category {
            println!("  {:20} {}", format!("{:?}:", category), count);
        }
        println!("  {:20} {}", "Total:", total_commands);

        Ok(())
    }

    /// Handle dx router explain command  
    pub fn handle_explain(tool: &str) -> Result<()> {
        // Check if tool is in our special suggestion list
        if tool == "nix" || tool == "git" {
            let suggestion = SuggestProvider::suggest(tool)?;
            println!("{}", SuggestProvider::format_suggestion(&suggestion));
            return Ok(());
        }

        use routing::host_index::HostIndexResolver;
        use std::io::{self, Write};

        println!("dx router explanation for '{}':", tool);
        println!();

        // Try host index resolver first (fast path)
        match HostIndexResolver::new() {
            Ok(resolver) => {
                let platform = {
                    let triple = target_lexicon::HOST;
                    format!("{}-{}", triple.architecture, triple.operating_system)
                };
                match resolver.resolve(tool, &platform) {
                    Ok(Some(route)) => {
                        println!("✓ Found in host index:");
                        println!("  Path: {}", route.abs_path);
                        println!("  Category: {:?}", route.category);
                        if route.warn {
                            println!("  Warning: {}", route.explanation.unwrap_or_default());
                        }
                        if let Some(hint) = route.metadata.curated_hint {
                            println!("  Nix alternative: nixpkgs#{}", hint.flake_attr);
                        }
                    }
                    Ok(None) => {
                        println!("- Not found in host index");
                    }
                    Err(e) => {
                        println!("⚠ Host index error: {}", e);
                    }
                }
            }
            Err(e) => {
                println!("⚠ Host resolver unavailable: {}", e);
            }
        }

        // TODO: Also try CommandRouter for Nix resolution once cache backend is wired
        println!();
        println!("Next: Try CommandRouter pipeline (requires cache backend)");

        Ok(())
    }

    /// Handle dx route command (execute via router)
    pub fn handle_route(tool: &str, args: &[String]) -> Result<()> {
        use routing::host_index::HostIndexResolver;

        // Try host index resolver for fast routing
        let resolver = HostIndexResolver::new().map_err(|e| {
            DxError::new(
                crate::errors::DxErrorCode::DXE1001,
                format!("Failed to load host resolver: {}", e),
            )
        })?;

        let platform = {
            let triple = target_lexicon::HOST;
            format!("{}-{}", triple.architecture, triple.operating_system)
        };
        match resolver.resolve(tool, &platform) {
            Ok(Some(route)) => {
                // For now, always execute via host path
                // TODO: Add Nix resolution for NixPreferred category
                use std::os::unix::process::CommandExt;
                let err = std::process::Command::new(&route.abs_path)
                    .args(args)
                    .exec(); // Replace current process
                Err(DxError::new(
                    crate::errors::DxErrorCode::DXE1001,
                    format!("exec failed: {}", err),
                ))
            }
            Ok(None) => Err(DxError::new(
                crate::errors::DxErrorCode::DXE1001,
                format!(
                    "Tool '{}' not found in routing index. Run 'dx router index refresh'",
                    tool
                ),
            )),
            Err(e) => Err(DxError::new(
                crate::errors::DxErrorCode::DXE1001,
                format!("Router resolution failed: {}", e),
            )),
        }
    }

    /// Handle dx which command (path resolution via router)
    pub fn handle_which(tool: &str) -> Result<()> {
        use routing::host_index::HostIndexResolver;

        let resolver = HostIndexResolver::new().map_err(|e| {
            DxError::new(
                crate::errors::DxErrorCode::DXE1001,
                format!("Failed to load host resolver: {}", e),
            )
        })?;

        let platform = {
            let triple = target_lexicon::HOST;
            format!("{}-{}", triple.architecture, triple.operating_system)
        };
        match resolver.resolve(tool, &platform) {
            Ok(Some(route)) => {
                println!("{}", route.abs_path);
                Ok(())
            }
            Ok(None) => Err(DxError::new(
                crate::errors::DxErrorCode::DXE1001,
                format!("Tool '{}' not found", tool),
            )),
            Err(e) => Err(DxError::new(
                crate::errors::DxErrorCode::DXE1001,
                format!("Resolution failed: {}", e),
            )),
        }
    }

    /// Check if router index exists
    pub fn index_exists() -> bool {
        if let Ok(index_path) = Self::get_index_path() {
            index_path.exists()
        } else {
            false
        }
    }

    /// Get index file path
    pub fn get_index_path() -> Result<std::path::PathBuf> {
        let state_dir = if let Some(xdg_state) = env::var_os("XDG_STATE_HOME") {
            std::path::PathBuf::from(xdg_state)
        } else if let Some(home) = env::var_os("HOME") {
            std::path::PathBuf::from(home).join(".local/state")
        } else {
            return Err(DxError::new(
                crate::errors::DxErrorCode::DXE1001,
                "Cannot determine state directory (no $XDG_STATE_HOME or $HOME)",
            ));
        };

        Ok(state_dir
            .join("dx")
            .join("router")
            .join("command-index.json"))
    }
}
