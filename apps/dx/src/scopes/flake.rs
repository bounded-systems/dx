use crate::errors::Result;
use crate::flake::FlakeManager;
use crate::DxExit;
use clap::{Parser, Subcommand};

#[derive(Parser, Debug)]
pub struct FlakeCmd {
    #[command(subcommand)]
    pub command: FlakeCommands,
}

#[derive(Subcommand, Debug)]
pub enum FlakeCommands {
    /// Generate and track flake.lock
    Lock {
        /// Allow lock file writes
        #[arg(long)]
        commit_lock_file: bool,

        /// Force lock file refresh
        #[arg(long)]
        refresh: bool,
    },
}

impl FlakeCmd {
    pub fn exec(&self) -> Result<DxExit> {
        match &self.command {
            FlakeCommands::Lock {
                commit_lock_file,
                refresh,
            } => {
                if *commit_lock_file {
                    let current_dir = std::env::current_dir()?;
                    FlakeManager::generate_lock(&current_dir)?;
                    FlakeManager::track_lock(&current_dir)?;
                    Ok(DxExit::Ok)
                } else {
                    Err(crate::errors::DxError::lock_write_attempted())
                }
            }
        }
    }
}
