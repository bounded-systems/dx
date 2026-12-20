#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::{Path, PathBuf};
    use std::process::Command;
    use tempfile::TempDir;

    // Helper to set up a test environment
    fn setup_test_env() -> (TempDir, PathBuf) {
        let temp_dir = TempDir::new().unwrap();
        let test_dir = temp_dir.path().to_path_buf();
        (temp_dir, test_dir)
    }

    #[test]
    fn test_flake_lock_generation() {
        let (temp_dir, test_dir) = setup_test_env();

        // Create test flake.nix
        let flake_content = r#"{
  description = "Test flake";
  inputs.nixpkgs.url = "github:NixOS/nixpkgs/nixos-unstable";
  outputs = { self, nixpkgs }: {
    devShells.x86_64-linux.default = nixpkgs.legacyPackages.x86_64-linux.mkShell {
      buildInputs = [ nixpkgs.legacyPackages.x86_64-linux.hello ];
    };
  };
}"#;
        fs::write(test_dir.join("flake.nix"), flake_content).unwrap();

        // Initialize git repo
        Command::new("git")
            .args(&["init"])
            .current_dir(&test_dir)
            .output()
            .unwrap();

        // Test lock generation
        assert!(dx::flake::FlakeManager::generate_lock(&test_dir).is_ok());
        assert!(test_dir.join("flake.lock").exists());
    }

    #[test]
    fn test_shell_entry_flags() {
        let (temp_dir, test_dir) = setup_test_env();

        // Create minimal flake
        let flake_content = r#"{
  description = "Test flake";
  inputs.nixpkgs.url = "github:NixOS/nixpkgs/nixos-unstable";
  outputs = { self, nixpkgs }: {
    devShells.x86_64-linux.default = nixpkgs.legacyPackages.x86_64-linux.mkShell {};
  };
}"#;
        fs::write(test_dir.join("flake.nix"), flake_content).unwrap();

        // Test shell entry with various flag combinations
        let shell_tests = vec![
            ("pure", vec!["--pure"]),
            ("impure", vec!["--impure"]),
            ("accept-flake-config", vec!["--accept-flake-config"]),
            ("no-write-lock-file", vec!["--no-write-lock-file"]),
        ];

        for (name, flags) in shell_tests {
            let result = Command::new("nix")
                .arg("develop")
                .args(&flags)
                .current_dir(&test_dir)
                .arg("--command")
                .arg("true")
                .status()
                .unwrap();
            assert!(result.success(), "Shell entry failed for {}", name);
        }
    }

    #[test]
    fn test_doctor_diagnostics() {
        let (temp_dir, test_dir) = setup_test_env();

        // Run doctor without any setup
        let diagnostics = dx::doctor_flakes::FlakeDoctor::diagnose(&test_dir, false).unwrap();
        assert!(!diagnostics.flake_status.has_flake_nix);
        assert!(!diagnostics.flake_status.has_flake_lock);

        // Create flake.nix
        fs::write(
            test_dir.join("flake.nix"),
            "{ description = \"Test\"; inputs = {}; outputs = {...}: {}; }",
        )
        .unwrap();

        // Check again
        let diagnostics = dx::doctor_flakes::FlakeDoctor::diagnose(&test_dir, false).unwrap();
        assert!(diagnostics.flake_status.has_flake_nix);
        assert!(!diagnostics.flake_status.has_flake_lock);
    }

    #[test]
    fn test_router_suggestions() {
        let suggest_nix = dx::suggest::SuggestProvider::suggest("nix").unwrap();
        assert!(suggest_nix
            .alternatives
            .iter()
            .any(|s| s.contains("dx run pod")));

        let suggest_git = dx::suggest::SuggestProvider::suggest("git").unwrap();
        assert!(suggest_git
            .alternatives
            .iter()
            .any(|s| s.contains("dx run pod")));
    }

    #[test]
    fn test_guardrails() {
        let (temp_dir, test_dir) = setup_test_env();

        // Create .envrc without flake.lock
        fs::write(test_dir.join(".envrc"), "use flake").unwrap();
        assert!(
            Command::new("direnv")
                .arg("allow")
                .current_dir(&test_dir)
                .status()
                .unwrap()
                .code()
                .unwrap()
                != 0
        );

        // Create flake.lock
        fs::write(test_dir.join("flake.lock"), "{}").unwrap();
        assert!(Command::new("direnv")
            .arg("allow")
            .current_dir(&test_dir)
            .status()
            .unwrap()
            .success());
    }

    #[test]
    fn test_error_handling() {
        let (temp_dir, test_dir) = setup_test_env();

        // Test missing flake.nix
        let result = dx::flake::FlakeManager::generate_lock(&test_dir);
        assert!(result.is_err());

        // Test invalid flake.nix
        fs::write(test_dir.join("flake.nix"), "invalid").unwrap();
        let result = dx::flake::FlakeManager::generate_lock(&test_dir);
        assert!(result.is_err());

        // Test missing git
        let result = dx::flake::FlakeManager::track_lock(&test_dir);
        assert!(result.is_err());
    }
}
