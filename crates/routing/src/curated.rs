use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

use crate::ResolvedPackage;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ToolMapping {
    pub name: String,
    pub aliases: Vec<String>,
    pub packages: Vec<Package>,
    pub platforms: Vec<String>,
    pub notes: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Package {
    pub flake_attr: String,
    pub bin: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct CuratedDatabase {
    pub version: u32,
    pub tools: Vec<ToolMapping>,
}

/// Resolver using embedded curated tool mapping
pub struct CuratedResolver {
    tool_map: HashMap<String, ToolMapping>,
}

impl CuratedResolver {
    pub fn new() -> Result<Self> {
        // Load embedded mapping data
        let data = include_bytes!(concat!(env!("OUT_DIR"), "/curated_mapping.bin"));
        let database: CuratedDatabase =
            bincode::deserialize(data).context("Failed to deserialize embedded curated mapping")?;

        // Build lookup map for fast access
        let mut tool_map = HashMap::new();

        for tool in database.tools {
            // Add primary name
            tool_map.insert(tool.name.clone(), tool.clone());

            // Add aliases
            for alias in &tool.aliases {
                tool_map.insert(alias.clone(), tool.clone());
            }
        }

        Ok(Self { tool_map })
    }

    /// Resolve a tool name to a package specification
    pub fn resolve(&self, tool: &str, platform: &str) -> Result<Option<ResolvedPackage>> {
        if let Some(mapping) = self.tool_map.get(tool) {
            // Check if this tool is supported on the target platform
            if !mapping.platforms.contains(&platform.to_string()) {
                return Ok(None);
            }

            // Find the package entry for this tool
            // For now, use the first package that matches the tool name or has the tool as a bin
            for package in &mapping.packages {
                if package.bin == tool || mapping.name == tool {
                    return Ok(Some(ResolvedPackage {
                        flake_attr: package.flake_attr.clone(),
                        bin: package.bin.clone(),
                    }));
                }
            }

            // If no exact match, try the first package
            if let Some(first_package) = mapping.packages.first() {
                return Ok(Some(ResolvedPackage {
                    flake_attr: first_package.flake_attr.clone(),
                    bin: first_package.bin.clone(),
                }));
            }
        }

        Ok(None)
    }

    /// List all tools supported by the curated resolver
    pub fn list_tools(&self) -> Vec<String> {
        self.tool_map.keys().cloned().collect()
    }

    /// Get mapping details for a tool
    pub fn get_mapping(&self, tool: &str) -> Option<&ToolMapping> {
        self.tool_map.get(tool)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_curated_resolver() -> Result<()> {
        let resolver = CuratedResolver::new()?;

        // Test resolving git
        let resolved = resolver.resolve("git", "aarch64-darwin")?;
        assert!(resolved.is_some());

        let resolved = resolved.unwrap();
        assert_eq!(resolved.flake_attr, "git");
        assert_eq!(resolved.bin, "git");

        // Test resolving an alias
        let resolved = resolver.resolve("rg", "aarch64-darwin")?;
        assert!(resolved.is_some());

        let resolved = resolved.unwrap();
        assert_eq!(resolved.flake_attr, "ripgrep");
        assert_eq!(resolved.bin, "rg");

        // Test unsupported tool
        let resolved = resolver.resolve("nonexistent-tool", "aarch64-darwin")?;
        assert!(resolved.is_none());

        Ok(())
    }
}
