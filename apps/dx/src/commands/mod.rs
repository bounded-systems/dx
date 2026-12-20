pub mod config;
pub use config::ConfigCmd;

#[derive(Debug, clap::Parser)]
pub struct DxCmd {
    #[command(subcommand)]
    pub cmd: DxSubcommand,
}

#[derive(Debug, clap::Subcommand)]
pub enum DxSubcommand {
    /// Configure dx settings
    Config(ConfigCmd),
    /// Batch operations
    Batch(BatchCmd),
}

#[derive(Debug, clap::Parser)]
pub struct BatchCmd {
    pub args: Vec<String>,
}

impl DxCmd {
    pub fn exec(self) -> anyhow::Result<crate::DxExit> {
        match self.cmd {
            DxSubcommand::Config(c) => c.exec().map_err(|e| e.into()),
            DxSubcommand::Batch(_) => {
                anyhow::bail!("batch mode not yet implemented")
            }
        }
    }
}
