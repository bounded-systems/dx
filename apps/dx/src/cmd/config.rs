use crate::state;
use anyhow::Result;
use clap::Subcommand;

#[derive(Debug, Subcommand)]
pub enum ConfigCmd {
    /// Enable DX globally
    Enable,
    
    /// Disable DX globally
    Disable,
    
    /// Show current DX state
    Show,
    
    /// Validate DX state health
    Check,
}

impl ConfigCmd {
    pub fn execute(self) -> Result<()> {
        match self {
            ConfigCmd::Enable => {
                state::set_enabled(true)?;
                eprintln!("✓ DX enabled");
                eprintln!("note: changes will take effect in new shell sessions");
            }
            
            ConfigCmd::Disable => {
                state::set_enabled(false)?;
                eprintln!("✓ DX disabled");
                eprintln!("note: changes will take effect in new shell sessions");
            }
            
            ConfigCmd::Show => {
                let enabled = state::is_enabled()?;
                eprintln!("DX is currently {}", if enabled { "enabled" } else { "disabled" });
                
                // Show per-session override if present
                if let Ok(val) = std::env::var("DX_DISABLE") {
                    if val == "1" {
                        eprintln!("note: temporarily disabled via DX_DISABLE=1 for this session");
                    } else if val == "0" {
                        eprintln!("note: temporarily enabled via DX_DISABLE=0 for this session");
                    }
                }
            }
            
            ConfigCmd::Check => {
                let health = state::check_state()?;
                if health.is_healthy {
                    eprintln!("✓ DX state is healthy");
                } else {
                    eprintln!("! DX state is inconsistent:");
                    if health.stamp_exists {
                        eprintln!("  • Disabled stamp file exists at: {}", state::disabled_stamp().display());
                    }
                    eprintln!("  • Config enabled = {}", health.config_enabled);
                    eprintln!("\nTo fix, run: dx config enable  (or disable)");
                }
            }
        }
        Ok(())
    }
}
