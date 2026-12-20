use anyhow::Result;
use dx::config::{self, env, features, validate, Config};
use dx::xdg_paths::DxPaths;
use std::env as std_env;
use std::fs;
use std::path::Path;
use tempfile::TempDir;

// Helper to create test environment
struct TestEnv {
    temp_dir: TempDir,
    dx_paths: DxPaths,
    config_file: std::path::PathBuf,
}

impl TestEnv {
    fn new() -> Result<Self> {
        let temp_dir = TempDir::new()?;
        std::fs::create_dir_all(temp_dir.path().join(".config/dx"))?;
        std::fs::create_dir_all(temp_dir.path().join(".dx/bin"))?;

        let dx_paths = DxPaths::new()?;
        let config_file = temp_dir.path().join(".config/dx/startup.toml");

        Ok(Self {
            temp_dir,
            dx_paths,
            config_file,
        })
    }

    fn write_config(&self, content: &str) -> Result<()> {
        std::fs::write(&self.config_file, content)?;
        Ok(())
    }
}

#[test]
fn test_config_load_save() -> Result<()> {
    let test_env = TestEnv::new()?;

    // Test saving default config
    let config = Config::default();
    config.save_to_path(&test_env.config_file)?;

    // Test loading config
    let loaded = Config::load_from_path(&test_env.config_file)?;
    assert_eq!(loaded.devshell.auto_activate, config.devshell.auto_activate);
    assert_eq!(loaded.path.guard_enabled, config.path.guard_enabled);
    assert_eq!(loaded.warp.warpify_enabled, config.warp.warpify_enabled);

    Ok(())
}

#[test]
fn test_config_atomic_writes() -> Result<()> {
    let test_env = TestEnv::new()?;

    // Write initial config
    let mut config = Config::default();
    config.save_to_path(&test_env.config_file)?;

    // Modify and save atomically
    config.devshell.auto_activate = false;
    config.save_to_path(&test_env.config_file)?;

    // Verify temp file doesn't exist
    assert!(!test_env.config_file.with_extension("toml.tmp").exists());

    // Verify config was updated
    let loaded = Config::load_from_path(&test_env.config_file)?;
    assert!(!loaded.devshell.auto_activate);

    Ok(())
}

#[test]
fn test_config_env_precedence() -> Result<()> {
    let test_env = TestEnv::new()?;

    // Write config file with defaults
    let config = Config::default();
    config.save_to_path(&test_env.config_file)?;

    // Set environment override
    std_env::set_var("DX_DEVSHELL_AUTO", "0");
    std_env::set_var("DX_PATH_GUARD", "0");

    // Load config with environment
    let config = env::load_with_env()?;
    assert!(!config.devshell.auto_activate); // Should be overridden by env
    assert!(!config.path.guard_enabled); // Should be overridden by env

    // Clean up
    std_env::remove_var("DX_DEVSHELL_AUTO");
    std_env::remove_var("DX_PATH_GUARD");

    Ok(())
}

#[test]
fn test_feature_dependencies() -> Result<()> {
    let test_env = TestEnv::new()?;
    let mut config = Config::default();

    // Try to enable nesting without devshell
    config.devshell.auto_activate = false;
    assert!(features::enable_feature("nesting", &mut config).is_err());

    // Enable devshell first, then nesting
    features::enable_feature("devshell", &mut config)?;
    features::enable_feature("nesting", &mut config)?;
    assert!(config.devshell.nesting.allow);

    // Try to disable devshell with nesting enabled
    assert!(features::disable_feature("devshell", &mut config).is_err());

    Ok(())
}

#[test]
fn test_path_restrictions() -> Result<()> {
    let test_env = TestEnv::new()?;
    let original_path = std_env::var("PATH").unwrap_or_default();

    // Create test tool
    let bin_dir = test_env.temp_dir.path().join(".dx/bin");
    let tool_path = bin_dir.join("test-tool");
    fs::write(&tool_path, "")?;
    fs::set_permissions(&tool_path, fs::Permissions::from_mode(0o755))?;

    // Enable strict path mode
    let mut config = Config::default();
    config.path.guard_enabled = true;
    config.path.guard_ultra_strict = true;

    // Create path guard
    let guard = config::path::PathGuard::new(&config)?;
    guard.apply()?;

    // Check PATH modification
    let new_path = std_env::var("PATH").unwrap();
    assert!(new_path.contains(&bin_dir.to_string_lossy()));
    assert!(new_path.contains("/bin"));
    assert!(!new_path.contains("/usr/local/bin")); // Should be blocked

    // Tool discovery
    assert!(guard.find_tool("test-tool").is_some());
    assert!(guard.find_tool("nonexistent").is_none());

    // Restore original PATH
    std_env::set_var("PATH", original_path);
    Ok(())
}

#[test]
fn test_config_validation() -> Result<()> {
    let test_env = TestEnv::new()?;
    let mut validator = validate::Validator::new(test_env.dx_paths);

    // Test invalid configuration
    let mut config = Config::default();
    config.devshell.init.prompt = "invalid".into();
    config.path.guard_ultra_strict = true;
    config.path.guard_enabled = false;

    validator.validate(&config)?;
    let results = validator.results();

    // Should have schema validation errors
    assert!(!results.errors.is_empty());
    assert!(results
        .errors
        .iter()
        .any(|e| e.key == "devshell.init.prompt"));
    assert!(results
        .errors
        .iter()
        .any(|e| e.key == "path.guard.ultra_strict"));

    Ok(())
}

#[test]
fn test_permission_handling() -> Result<()> {
    let test_env = TestEnv::new()?;

    // Make config directory read-only
    let config_dir = test_env.temp_dir.path().join(".config/dx");
    fs::set_permissions(&config_dir, fs::Permissions::from_mode(0o444))?;

    // Try to save config
    let config = Config::default();
    assert!(config.save_to_path(&test_env.config_file).is_err());

    // Restore permissions and retry
    fs::set_permissions(&config_dir, fs::Permissions::from_mode(0o755))?;
    assert!(config.save_to_path(&test_env.config_file).is_ok());

    Ok(())
}

#[test]
fn test_migration_scenarios() -> Result<()> {
    let test_env = TestEnv::new()?;

    // Create old-style config first
    let old_config = r#"
    [startup]
    restrict_by_default = true
    baseline = ["/bin", "/usr/bin"]
    "#;
    test_env.write_config(old_config)?;

    // Load config (should use new defaults for missing fields)
    let config = Config::load_from_path(&test_env.config_file)?;
    assert!(config.devshell.auto_activate); // New default
    assert!(config.path.guard_enabled); // New default

    Ok(())
}

#[test]
fn test_error_cases() -> Result<()> {
    let test_env = TestEnv::new()?;
    let mut config = Config::default();

    // Test invalid key
    assert!(config
        .set("invalid.key", toml::Value::Boolean(true))
        .is_err());

    // Test invalid value type
    assert!(config
        .set(
            "devshell.auto_activate",
            toml::Value::String("not-a-bool".into())
        )
        .is_err());

    // Test missing config file
    let nonexistent = Path::new("/nonexistent/startup.toml");
    assert!(Config::load_from_path(nonexistent).is_ok()); // Should return defaults

    Ok(())
}

#[test]
fn test_environment_handling() -> Result<()> {
    let test_env = TestEnv::new()?;

    // Test boolean parsing
    std_env::set_var("DX_DEVSHELL_AUTO", "1");
    std_env::set_var("DX_PATH_GUARD", "yes");
    std_env::set_var("DX_WARPIFY", "true");

    let config = env::load_with_env()?;
    assert!(config.devshell.auto_activate);
    assert!(config.path.guard_enabled);
    assert!(config.warp.warpify_enabled);

    // Clean up
    std_env::remove_var("DX_DEVSHELL_AUTO");
    std_env::remove_var("DX_PATH_GUARD");
    std_env::remove_var("DX_WARPIFY");

    Ok(())
}
