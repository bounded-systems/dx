use crate::errors::{DxError, Result};

#[derive(Debug)]
pub struct ToolSuggestion {
    pub command: String,
    pub message: String,
    pub alternatives: Vec<String>,
}

/// Suggestion provider for common tools
pub struct SuggestProvider;

impl SuggestProvider {
    /// Provide suggestions for a missing tool
    pub fn suggest(tool: &str) -> Result<ToolSuggestion> {
        match tool {
            "nix" => Ok(ToolSuggestion {
                command: tool.to_string(),
                message: "Nix package manager not found".to_string(),
                alternatives: vec![
                    "hint: use → dx run pod -- nix <args>".to_string(),
                    "  or → dx run shell -- nix <args>  # (requires flake.lock)".to_string(),
                ],
            }),
            "git" => Ok(ToolSuggestion {
                command: tool.to_string(),
                message: "Git version control not found".to_string(),
                alternatives: vec![
                    "hint: use → dx run pod -- git <args>".to_string(),
                    "  or → dx run shell -- git <args>  # (requires flake.lock)".to_string(),
                ],
            }),
            _ => {
                // For other tools, try index-based suggestion
                let index_suggestion = if crate::router::RouterManager::index_exists() {
                    "hint: run → dx router index refresh".to_string()
                } else {
                    "hint: configure dx router for tool suggestions".to_string()
                };

                Ok(ToolSuggestion {
                    command: tool.to_string(),
                    message: format!("Command '{}' not found", tool),
                    alternatives: vec![index_suggestion],
                })
            }
        }
    }

    /// Add helpful header to suggestions
    pub fn format_suggestion(suggestion: &ToolSuggestion) -> String {
        format!(
            "{}\n{}",
            suggestion.message,
            suggestion.alternatives.join("\n"),
        )
    }
}
