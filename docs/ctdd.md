# Continuous Test-Driven Development with dx

The dx CTDD (Continuous Test-Driven Development) system provides an integrated, zero-configuration test-driven development experience optimized for Rust projects in Nix environments.

## Quick Start

To begin a CTDD session:

```sh
dx check watch
```

This starts a continuous test feedback loop that:
1. Runs Clippy for static analysis
2. Verifies code formatting
3. Runs tests in fail-fast mode
4. Provides immediate feedback

Your tests will automatically re-run whenever files change in the watched directories.

## Configuration

CTDD behavior can be customized via `.dx/config/ctdd.toml`:

```toml
# Paths to watch for changes
watch_paths = [
  "src",
  "tests",
  "crates",
]

# Test command options 
test_options = [
  "--no-capture",  # Show test output even for passing tests
  "--fail-fast",   # Stop on first failure
]

# Clippy options
clippy_options = [
  "-D",           # Treat warnings as errors 
  "warnings",     # Enable all warnings
]

# Format checking options
format_options = [
  "--check",      # Check formatting without modifying files
]

# Quiet mode configuration
quiet = true      # Reduce output noise

# Advanced Options

# Additional commands to run in the watch loop
pre_watch_commands = [
  "dx check scope",      # Ensure we're in the right scope
]

post_watch_commands = [
  "dx check",          # Run full check suite after watch
]

# Integration settings
ci_parity_checks = {
  clippy = true,       # Ensure clippy settings match CI
  format = true,       # Ensure format settings match CI
  test = true,         # Ensure test runner options match CI
}

# Devshell settings
require_nix_shell = true  # Only allow running in devShell
strict_path = true        # Enforce PATH restrictions
```

## Command Line Interface

The CTDD subsystem provides the following commands:

```sh
# Start watching with default settings
dx check watch

# Watch specific paths
dx check watch -p src/models -p tests/models

# Run without quiet mode
dx check watch --no-quiet

# Get current configuration
dx check watch config -g watch_paths

# Set configuration value
dx check watch config -s "watch_paths=[\"src\",\"tests\"]"
```

## Integration with CI

The CTDD system maintains parity with CI settings by:

1. Validating Clippy configuration matches CI expectations
2. Ensuring consistent formatting rules
3. Verifying test runner options align with CI

This helps catch integration issues early in the development cycle.

## Troubleshooting

Common issues and solutions:

1. **Watch not starting**
   - Ensure you're in a Nix devshell (`dx run shell`)
   - Verify cargo-watch is available (`which cargo-watch`)
   - Check PATH restrictions in devshell

2. **Tests not re-running**
   - Verify file paths in `watch_paths` config
   - Check file permissions
   - Ensure files aren't ignored by .gitignore

3. **CI parity failures**
   - Compare .cargo/config.toml with CI settings
   - Verify rustfmt.toml matches CI config
   - Check for environment-specific test settings

## Contributing

The CTDD system is built as a dx task module. To contribute:

1. Check out the code in `.dx/src/tasks/ctdd.rs`
2. Add tests to `.dx/src/tasks/ctdd_test.rs`
3. Update configuration schema if adding features
4. Ensure CI parity checks cover new functionality
5. Update documentation with new features/options

## See Also

- [dx Task System](./tasks.md)
- [Nix Integration](./nix.md)
- [CI Configuration](./ci.md)
