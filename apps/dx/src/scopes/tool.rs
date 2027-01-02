use crate::errors::Result;
use crate::router_index::RouterIndex;
use clap::Args;

/// Tool scope: individual tool execution via dx routing
/// Covers tool routing, execution, and explanation
#[derive(Args, Debug)]
pub struct Run {
    /// Tool name to route and execute
    pub name: String,

    /// Arguments to pass to the tool
    #[arg(trailing_var_arg = true, allow_hyphen_values = true)]
    pub args: Vec<String>,

    /// Show routing explanation before execution
    #[arg(long)]
    pub explain: bool,

    /// Don't execute, just show what would be run
    #[arg(long)]
    pub dry_run: bool,

    /// Force router index refresh before execution
    #[arg(long)]
    pub refresh: bool,

    /// Verbose output
    #[arg(long)]
    pub verbose: bool,
}

impl Run {
    pub fn exec(self) -> Result<()> {
        // A shim stands in for the tool in every folder, so the flake there has no say.
        if crate::shim::called_by_shim(&self.name) {
            return crate::shim::run_shimmed(&self.name, &self.args);
        }

        // Check if router index needs refresh or if forced
        let mut router_index = RouterIndex::new();

        if self.refresh || router_index.needs_refresh()? {
            if self.verbose {
                eprintln!("dx: Refreshing router index...");
            }
            router_index.refresh()?;
        }

        if self.explain {
            eprintln!("🔍 Routing explanation for '{}':", self.name);

            // Try router index first
            if let Some(resolved) = router_index.resolve_tool(&self.name)? {
                eprintln!("  Found in router index: {}", resolved.route_type());
                match resolved {
                    crate::router_index::ResolvedTool::App { name, .. } => {
                        eprintln!("    Type: Flake app");
                        eprintln!("    Command: nix run .#{}", name);
                    }
                    crate::router_index::ResolvedTool::Package { name, .. } => {
                        eprintln!("    Type: Flake package");
                        eprintln!("    Command: nix run .#{}", name);
                    }
                }
            } else {
                eprintln!("  Not found in router index, will check legacy router and PATH");
                crate::router::RouterManager::handle_explain(&self.name)?;
            }
            eprintln!();
        }

        if self.dry_run {
            eprintln!("🔍 Would execute: {} {:?}", self.name, self.args);
            return Ok(());
        }

        // Try to resolve tool via router index first
        if let Some(resolved) = router_index.resolve_tool(&self.name)? {
            if self.verbose {
                eprintln!(
                    "🚀 Running '{}' via dx router index ({})",
                    self.name,
                    resolved.route_type()
                );
            }
            return resolved.execute(&self.args);
        }

        // Fallback to existing shim system for legacy router and PATH-based resolution
        if self.verbose {
            eprintln!("🚀 Running '{}' via dx legacy routing/PATH...", self.name);
        } else {
            eprintln!("🚀 Running '{}' via dx routing...", self.name);
        }
        crate::shim::run_command(&self.name, &self.args)
    }
}
