use anyhow::{Context, Result};
use std::fs;
use std::io::Write;
use std::path::Path;
use std::process;

/// Write content to a file atomically with optional parent directory creation
pub fn atomic_write<P: AsRef<Path>>(path: P, content: &str, create_dirs: bool) -> Result<()> {
    let path = path.as_ref();

    // Create parent directories if requested
    if create_dirs {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).with_context(|| {
                format!("Failed to create parent directories for {}", path.display())
            })?;
        }
    }

    // Create temporary file with process ID to avoid conflicts
    let temp_path = path.with_extension(format!("tmp.{}", process::id()));

    // Write content to temporary file
    {
        let mut temp_file = fs::File::create(&temp_path)
            .with_context(|| format!("Failed to create temporary file {}", temp_path.display()))?;

        temp_file.write_all(content.as_bytes()).with_context(|| {
            format!("Failed to write to temporary file {}", temp_path.display())
        })?;

        // Ensure data is written to disk (fsync equivalent)
        temp_file
            .sync_all()
            .with_context(|| format!("Failed to sync temporary file {}", temp_path.display()))?;
    }

    // Atomic move from temp to final location
    fs::rename(&temp_path, path).with_context(|| {
        format!(
            "Failed to move {} to {}",
            temp_path.display(),
            path.display()
        )
    })?;

    Ok(())
}

/// Write managed content with backup, ensuring backup is created only once
pub fn write_managed_with_backup<P: AsRef<Path>>(
    path: P,
    content: &str,
    backup_ext: &str,
) -> Result<()> {
    let path = path.as_ref();
    let backup_path = path.with_extension(format!(
        "{}{}",
        path.extension().and_then(|s| s.to_str()).unwrap_or(""),
        backup_ext
    ));

    // Create backup if the original file exists and no backup exists yet
    if path.exists() && !backup_path.exists() {
        fs::copy(path, &backup_path).with_context(|| {
            format!(
                "Failed to create backup {} from {}",
                backup_path.display(),
                path.display()
            )
        })?;
    }

    // Write the content atomically
    atomic_write(path, content, true)?;

    Ok(())
}

/// Remove duplicate blocks between start and end markers, keeping only one instance
pub fn dedupe_block(content: &str, start_marker: &str, end_marker: &str) -> String {
    let lines: Vec<&str> = content.lines().collect();
    let mut result = Vec::new();
    let mut inside_block = false;
    let mut collecting_first_block = false;
    let mut block_content = Vec::new();

    for line in lines {
        if line.trim() == start_marker.trim() {
            if block_content.is_empty() {
                // First occurrence - start collecting the block
                collecting_first_block = true;
                inside_block = true;
                block_content.push(line);
            } else {
                // Subsequent occurrences - just mark that we're inside a block to skip
                collecting_first_block = false;
                inside_block = true;
            }
        } else if line.trim() == end_marker.trim() && inside_block {
            if collecting_first_block {
                // Complete the first block
                block_content.push(line);
            }
            // End of any block (first or subsequent)
            inside_block = false;
            collecting_first_block = false;
        } else if inside_block && collecting_first_block {
            // Collect content of the first block only
            block_content.push(line);
        } else if !inside_block {
            // Normal content outside any block
            result.push(line);
        }
        // Skip content of subsequent blocks (inside_block == true but collecting_first_block == false)
    }

    // Insert the single deduplicated block at the end
    if !block_content.is_empty() {
        if !result.is_empty() {
            result.push(""); // Add blank line before block
        }
        result.extend(block_content);
    }

    // Join and ensure single trailing newline
    let mut output = result.join("\n");
    if !output.is_empty() && !output.ends_with('\n') {
        output.push('\n');
    }

    output
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use tempfile::TempDir;

    #[test]
    fn test_atomic_write() {
        let temp_dir = TempDir::new().unwrap();
        let test_file = temp_dir.path().join("test.txt");
        let content = "Hello, world!";

        atomic_write(&test_file, content, false).unwrap();

        let read_content = fs::read_to_string(&test_file).unwrap();
        assert_eq!(read_content, content);
    }

    #[test]
    fn test_atomic_write_with_dirs() {
        let temp_dir = TempDir::new().unwrap();
        let nested_file = temp_dir.path().join("subdir").join("test.txt");
        let content = "Nested file content";

        atomic_write(&nested_file, content, true).unwrap();

        let read_content = fs::read_to_string(&nested_file).unwrap();
        assert_eq!(read_content, content);
    }

    #[test]
    fn test_write_managed_with_backup() {
        let temp_dir = TempDir::new().unwrap();
        let test_file = temp_dir.path().join("managed.txt");
        let backup_file = test_file.with_extension("txt.dx.bak");

        // Create initial file
        fs::write(&test_file, "original content").unwrap();

        // Write managed content with backup
        write_managed_with_backup(&test_file, "new content", ".dx.bak").unwrap();

        // Check backup was created
        assert!(backup_file.exists());
        let backup_content = fs::read_to_string(&backup_file).unwrap();
        assert_eq!(backup_content, "original content");

        // Check new content
        let new_content = fs::read_to_string(&test_file).unwrap();
        assert_eq!(new_content, "new content");

        // Second write should not overwrite backup
        write_managed_with_backup(&test_file, "newer content", ".dx.bak").unwrap();
        let backup_content_unchanged = fs::read_to_string(&backup_file).unwrap();
        assert_eq!(backup_content_unchanged, "original content");
    }

    #[test]
    fn test_dedupe_block_simple() {
        let content = r#"line1
# >>> marker >>>
block content
# <<< marker <<<
line2
# >>> marker >>>
duplicate block
# <<< marker <<<
line3"#;

        let result = dedupe_block(content, "# >>> marker >>>", "# <<< marker <<<");
        let expected = r#"line1
line2
line3

# >>> marker >>>
block content
# <<< marker <<<"#;

        assert_eq!(result.trim(), expected);
    }

    #[test]
    fn test_dedupe_block_no_duplicates() {
        let content = r#"line1
# >>> marker >>>
block content
# <<< marker <<<
line2"#;

        let result = dedupe_block(content, "# >>> marker >>>", "# <<< marker <<<");
        let expected = r#"line1
line2

# >>> marker >>>
block content
# <<< marker <<<"#;

        assert_eq!(result.trim(), expected);
    }
}
