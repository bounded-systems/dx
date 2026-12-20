use crate::ResolvedPackage;
use anyhow::Result;

/// Trait for command resolvers in the routing pipeline
pub trait CommandResolver {
    /// Resolve a tool name to a package specification
    fn resolve(&self, tool: &str, platform: &str) -> Result<Option<ResolvedPackage>>;

    /// Get resolver name for debugging/explain output
    fn name(&self) -> &'static str;
}

/// Resolver priority order for the pipeline
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ResolverPriority {
    Project = 0, // Highest priority - project-specific mappings
    Curated = 1, // Medium priority - curated tool database
    Dynamic = 2, // Lowest priority - dynamic resolution (nix-index, etc.)
}

/// Resolution source for tracking where a command came from
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ResolutionSource {
    Project,
    Curated,
    Dynamic,
    Cache,
}
