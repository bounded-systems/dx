//! SARIF error and activity reporting

use crate::{Result, UpdateError};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::path::Path;

/// SARIF report for dx-updater operations
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SarifReport {
    pub version: String,
    pub runs: Vec<SarifRun>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SarifRun {
    pub tool: SarifTool,
    pub invocations: Vec<SarifInvocation>,
    pub results: Vec<SarifResult>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SarifTool {
    pub driver: SarifDriver,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SarifDriver {
    pub name: String,
    pub version: String,
    pub information_uri: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SarifInvocation {
    pub start_time_utc: DateTime<Utc>,
    pub end_time_utc: Option<DateTime<Utc>>,
    pub exit_code: Option<i32>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SarifResult {
    pub rule_id: String,
    pub level: String,
    pub message: SarifMessage,
    pub properties: Option<serde_json::Value>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SarifMessage {
    pub text: String,
}

impl SarifReport {
    /// Create a new SARIF report for dx-updater
    pub fn new() -> Self {
        Self {
            version: "2.1.0".to_string(),
            runs: vec![SarifRun {
                tool: SarifTool {
                    driver: SarifDriver {
                        name: "dx-updater".to_string(),
                        version: "0.1.0".to_string(),
                        information_uri: "https://github.com/bdelanghe/dotfiles".to_string(),
                    },
                },
                invocations: vec![SarifInvocation {
                    start_time_utc: Utc::now(),
                    end_time_utc: None,
                    exit_code: None,
                }],
                results: vec![],
            }],
        }
    }

    /// Add an error to the report
    pub fn add_error(&mut self, error: &UpdateError, context: Option<serde_json::Value>) {
        self.runs[0].results.push(SarifResult {
            rule_id: error.sarif_code().to_string(),
            level: error.sarif_level().to_string(),
            message: SarifMessage {
                text: error.to_string(),
            },
            properties: context,
        });
    }

    /// Add a success result to the report
    pub fn add_success(&mut self, message: &str, context: Option<serde_json::Value>) {
        self.runs[0].results.push(SarifResult {
            rule_id: "DX_UPDATER_SUCCESS".to_string(),
            level: "note".to_string(),
            message: SarifMessage {
                text: message.to_string(),
            },
            properties: context,
        });
    }

    /// Set the end time and exit code
    pub fn finish(&mut self, exit_code: i32) {
        if let Some(invocation) = self.runs[0].invocations.get_mut(0) {
            invocation.end_time_utc = Some(Utc::now());
            invocation.exit_code = Some(exit_code);
        }
    }
}

impl Default for SarifReport {
    fn default() -> Self {
        Self::new()
    }
}

/// Write a SARIF report to a file
pub fn write_sarif(report: &SarifReport, path: &Path) -> Result<()> {
    // Ensure parent directory exists
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }

    let content = serde_json::to_string_pretty(report)?;
    std::fs::write(path, content)?;
    Ok(())
}

/// Generate a timestamped SARIF filename
pub fn generate_sarif_filename() -> String {
    let timestamp = Utc::now().format("%Y%m%dT%H%M%S");
    format!("dx-updater-{timestamp}.sarif.json")
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    #[test]
    fn test_sarif_report_creation() {
        let report = SarifReport::new();
        assert_eq!(report.version, "2.1.0");
        assert_eq!(report.runs.len(), 1);
        assert_eq!(report.runs[0].tool.driver.name, "dx-updater");
    }

    #[test]
    fn test_add_error() {
        let mut report = SarifReport::new();
        let error = UpdateError::HomeDir;
        report.add_error(&error, None);

        assert_eq!(report.runs[0].results.len(), 1);
        assert_eq!(report.runs[0].results[0].rule_id, "DX_UPDATER_HOME_DIR");
        assert_eq!(report.runs[0].results[0].level, "error");
    }

    #[test]
    fn test_write_sarif() {
        let temp_dir = TempDir::new().unwrap();
        let sarif_path = temp_dir.path().join("test.sarif.json");

        let report = SarifReport::new();
        write_sarif(&report, &sarif_path).unwrap();

        assert!(sarif_path.exists());

        let content = std::fs::read_to_string(&sarif_path).unwrap();
        let parsed: SarifReport = serde_json::from_str(&content).unwrap();
        assert_eq!(parsed.version, "2.1.0");
    }

    #[test]
    fn test_generate_filename() {
        let filename = generate_sarif_filename();
        assert!(filename.starts_with("dx-updater-"));
        assert!(filename.ends_with(".sarif.json"));
    }
}
