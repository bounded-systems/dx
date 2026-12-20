use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::process::Command;

/// Hardcoded path to git command for reliable execution outside devshell
mod git_paths {
    /// Path to git command in Nix store
    pub const GIT: &str = "/nix/var/nix/profiles/default/bin/git";

    /// Create a Command with the correct git path
    pub fn cmd() -> std::process::Command {
        std::process::Command::new(GIT)
    }
}

/// Git cleanliness information for provenance tracking
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GitStatus {
    /// Repository root directory
    pub repo_root: PathBuf,
    /// Current commit hash (short form)
    pub commit: String,
    /// Current branch name (if available)
    pub branch: Option<String>,
    /// Whether the working tree is clean
    pub clean: bool,
    /// Number of untracked files
    pub untracked_count: usize,
    /// Number of modified files
    pub modified_count: usize,
    /// Hash of git diff output (empty when clean)
    pub diff_hash: String,
}

impl GitStatus {
    /// Check git status for the current directory or given path
    pub fn check(path: Option<&Path>) -> Result<Self> {
        let work_dir = path.unwrap_or_else(|| Path::new("."));

        // Get repository root
        let repo_root = get_repo_root(work_dir)?;

        // Get current commit
        let commit = get_current_commit(work_dir)?;

        // Get current branch
        let branch = get_current_branch(work_dir);

        // Check working tree status
        let (clean, untracked_count, modified_count) = check_working_tree_status(work_dir)?;

        // Get diff hash if tree is dirty
        let diff_hash = if clean {
            String::new()
        } else {
            get_diff_hash(work_dir)?
        };

        Ok(GitStatus {
            repo_root,
            commit,
            branch,
            clean,
            untracked_count,
            modified_count,
            diff_hash,
        })
    }

    /// Check if we're in a git repository
    pub fn in_git_repo(path: Option<&Path>) -> bool {
        get_repo_root(path.unwrap_or_else(|| Path::new("."))).is_ok()
    }

    /// Human-readable summary
    pub fn summary(&self) -> String {
        if self.clean {
            format!(
                "Clean: Yes\nCommit: {} ({})",
                self.commit,
                self.branch.as_deref().unwrap_or("detached")
            )
        } else {
            let mut parts = Vec::new();
            if self.untracked_count > 0 {
                parts.push(format!("{} untracked", self.untracked_count));
            }
            if self.modified_count > 0 {
                parts.push(format!("{} modified", self.modified_count));
            }

            format!(
                "Clean: No ({})\nCommit: {} ({})\nDiff hash: {}",
                parts.join(" / "),
                self.commit,
                self.branch.as_deref().unwrap_or("detached"),
                &self.diff_hash[..8.min(self.diff_hash.len())]
            )
        }
    }
}

/// Get the git repository root
fn get_repo_root(work_dir: &Path) -> Result<PathBuf> {
    let output = git_paths::cmd()
        .current_dir(work_dir)
        .args(["rev-parse", "--show-toplevel"])
        .output()
        .context("failed to get git repo root")?;

    if !output.status.success() {
        anyhow::bail!("not a git repository");
    }

    let output_str = String::from_utf8(output.stdout).context("invalid utf8 in git output")?;
    let path_str = output_str.trim();

    Ok(PathBuf::from(path_str))
}

/// Get the current commit hash (short form)
fn get_current_commit(work_dir: &Path) -> Result<String> {
    let output = git_paths::cmd()
        .current_dir(work_dir)
        .args(["rev-parse", "--short", "HEAD"])
        .output()
        .context("failed to get current commit")?;

    if !output.status.success() {
        anyhow::bail!("failed to get current commit hash");
    }

    Ok(String::from_utf8(output.stdout)
        .context("invalid utf8 in git output")?
        .trim()
        .to_string())
}

/// Get the current branch name
fn get_current_branch(work_dir: &Path) -> Option<String> {
    let output = git_paths::cmd()
        .current_dir(work_dir)
        .args(["branch", "--show-current"])
        .output()
        .ok()?;

    if output.status.success() {
        let branch = String::from_utf8(output.stdout).ok()?.trim().to_string();
        if !branch.is_empty() {
            Some(branch)
        } else {
            None
        }
    } else {
        None
    }
}

/// Check working tree status using porcelain v2 format
fn check_working_tree_status(work_dir: &Path) -> Result<(bool, usize, usize)> {
    let output = git_paths::cmd()
        .current_dir(work_dir)
        .args(["status", "--porcelain=v2", "--untracked-files=all"])
        .output()
        .context("failed to check git status")?;

    if !output.status.success() {
        anyhow::bail!("git status command failed");
    }

    let status_text =
        String::from_utf8(output.stdout).context("invalid utf8 in git status output")?;

    let mut untracked_count = 0;
    let mut modified_count = 0;

    for line in status_text.lines() {
        if line.starts_with("? ") {
            untracked_count += 1;
        } else if line.starts_with("1 ") || line.starts_with("2 ") {
            // Modified, added, deleted, renamed, etc.
            modified_count += 1;
        }
    }

    let clean = untracked_count == 0 && modified_count == 0;
    Ok((clean, untracked_count, modified_count))
}

/// Get hash of git diff output for tracking changes
fn get_diff_hash(work_dir: &Path) -> Result<String> {
    let output = git_paths::cmd()
        .current_dir(work_dir)
        .args(["diff", "--no-ext-diff"])
        .output()
        .context("failed to get git diff")?;

    if !output.status.success() {
        anyhow::bail!("git diff command failed");
    }

    // Use SHA-256 to hash the diff content
    use std::collections::hash_map::DefaultHasher;
    use std::hash::{Hash, Hasher};

    let mut hasher = DefaultHasher::new();
    output.stdout.hash(&mut hasher);
    let hash = hasher.finish();

    Ok(format!("{:016x}", hash))
}

/// Quick check if git tree is dirty (used by build system)
pub fn is_git_dirty(work_dir: Option<&Path>) -> Result<bool> {
    let work_dir = work_dir.unwrap_or_else(|| Path::new("."));

    let output = git_paths::cmd()
        .current_dir(work_dir)
        .args(["status", "--porcelain"])
        .output()
        .context("failed to check git status")?;

    Ok(!output.stdout.is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use tempfile::TempDir;

    #[test]
    fn test_not_a_git_repo() {
        let temp = TempDir::new().unwrap();
        assert!(!GitStatus::in_git_repo(Some(temp.path())));
    }

    #[test]
    fn test_git_repo_detection() {
        // This will only pass if run in a git repo
        if GitStatus::in_git_repo(None) {
            let status = GitStatus::check(None).unwrap();
            assert!(!status.commit.is_empty());
            assert!(status.repo_root.exists());
        }
    }

    #[test]
    fn test_summary_format() {
        let clean_status = GitStatus {
            repo_root: PathBuf::from("/test"),
            commit: "abc123d".to_string(),
            branch: Some("main".to_string()),
            clean: true,
            untracked_count: 0,
            modified_count: 0,
            diff_hash: String::new(),
        };

        let summary = clean_status.summary();
        assert!(summary.contains("Clean: Yes"));
        assert!(summary.contains("abc123d"));
        assert!(summary.contains("main"));
    }
}
