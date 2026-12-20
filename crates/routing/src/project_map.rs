use anyhow::{Context, Result};
use config::DevshellConfig;
use serde::{Deserialize, Serialize};
use std::{collections::HashMap, env, fs, path::PathBuf};

use crate::ResolvedPackage;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProjectMap {
    pub version: u32,
    pub tools: HashMap<String, ProjectTool>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProjectTool {
    pub package_attr: String,
    pub bin: String,
}

/// Resolver for project-specific command mappings
pub struct ProjectMapResolver {
    config: DevshellConfig,
    cached_maps: parking_lot::RwLock<HashMap<String, ProjectMap>>,
}

impl ProjectMapResolver {
    pub fn new(config: &DevshellConfig) -> Result<Self> {
        Ok(Self {
            config: config.clone(),
            cached_maps: parking_lot::RwLock::new(HashMap::new()),
        })
    }

    /// Resolve a tool using project-specific mappings
    pub fn resolve(&self, tool: &str, _platform: &str) -> Result<Option<ResolvedPackage>> {
        // Find project maps by walking up the directory tree
        let project_maps = self.find_project_maps()?;

        for map_path in project_maps {
            let project_map = self.load_project_map(&map_path)?;

            if let Some(project_tool) = project_map.tools.get(tool) {
                return Ok(Some(ResolvedPackage {
                    flake_attr: project_tool.package_attr.clone(),
                    bin: project_tool.bin.clone(),
                }));
            }
        }

        Ok(None)
    }

    fn find_project_maps(&self) -> Result<Vec<PathBuf>> {
        let mut maps = Vec::new();

        if let Ok(current_dir) = env::current_dir() {
            let mut dir = current_dir.as_path();

            // Walk up the directory tree looking for project map files
            loop {
                for map_file in &self.config.project_map_files {
                    let map_path = dir.join(map_file.trim_start_matches("./"));
                    if map_path.exists() {
                        maps.push(map_path);
                    }
                }

                // Stop at git repository root or filesystem root
                if dir.join(".git").exists() || dir.parent().is_none() {
                    break;
                }

                dir = dir.parent().unwrap();
            }
        }

        Ok(maps)
    }

    fn load_project_map(&self, path: &PathBuf) -> Result<ProjectMap> {
        let path_str = path.to_string_lossy().to_string();

        // Check cache first
        {
            let cached = self.cached_maps.read();
            if let Some(map) = cached.get(&path_str) {
                return Ok(map.clone());
            }
        }

        // Load from file
        let content = fs::read_to_string(path)
            .with_context(|| format!("Failed to read project map {}", path.display()))?;

        let project_map: ProjectMap = if path.extension().and_then(|s| s.to_str()) == Some("json") {
            serde_json::from_str(&content)
                .with_context(|| format!("Failed to parse JSON project map {}", path.display()))?
        } else {
            // Try TOML
            toml::from_str(&content)
                .with_context(|| format!("Failed to parse TOML project map {}", path.display()))?
        };

        // Cache for future use
        {
            let mut cached = self.cached_maps.write();
            cached.insert(path_str, project_map.clone());
        }

        Ok(project_map)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    #[test]
    fn test_project_map_resolver() -> Result<()> {
        let temp_dir = TempDir::new()?;

        // Create a test project map
        let map_path = temp_dir.path().join(".dx/router.map.json");
        fs::create_dir_all(map_path.parent().unwrap())?;

        let test_map = ProjectMap {
            version: 1,
            tools: {
                let mut tools = HashMap::new();
                tools.insert(
                    "rails".to_string(),
                    ProjectTool {
                        package_attr: "ruby_3_2".to_string(),
                        bin: "rails".to_string(),
                    },
                );
                tools
            },
        };

        let json = serde_json::to_string_pretty(&test_map)?;
        fs::write(&map_path, json)?;

        // Set up resolver config
        let config = DevshellConfig {
            project_map_files: vec!["./.dx/router.map.json".to_string()],
        };

        let resolver = ProjectMapResolver::new(&config)?;

        // Change to temp directory to test resolution
        let original_dir = env::current_dir()?;
        env::set_current_dir(temp_dir.path())?;

        // Test resolving rails
        let resolved = resolver.resolve("rails", "aarch64-darwin")?;
        assert!(resolved.is_some());

        let resolved = resolved.unwrap();
        assert_eq!(resolved.flake_attr, "ruby_3_2");
        assert_eq!(resolved.bin, "rails");

        // Test unknown tool
        let resolved = resolver.resolve("unknown", "aarch64-darwin")?;
        assert!(resolved.is_none());

        // Restore original directory
        env::set_current_dir(original_dir)?;

        Ok(())
    }
}
