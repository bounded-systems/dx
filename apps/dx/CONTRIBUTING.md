# Contributing to dx

dx is a development experience CLI that aims to provide deterministic development environments across host systems, shells, containers, and CI pipelines.

## Development Environment

dx uses a deterministic Nix development environment. To get started:

1. Install Nix
2. Clone the repository
3. Run `dx run shell` to enter the development shell

## Key Concepts

### Environment Scopes

dx organizes functionality into scopes:

- `host`: Host environment management (PATH, shims, router)
- `shell`: Development shell management (Nix shells, devShells) 
- `pod`: Development container management (Docker, Podman, DevPod)
- `tool`: Tool routing and execution

### Auto-switching

Both shell and pod scopes implement auto-switching to prevent nested environments:

```rust
// Check if nesting is allowed
if detect_nested_allowed() {
    // Allow nesting
} else if detect_active_pod() {
    // Handle switching
    if !detect_autoswitch_disabled() {
        exec_switch(attr)?; // Replace process
    }
}
```

Control via environment:
- `DX_ALLOW_NESTED=1`: Allow nesting
- `DX_DISABLE_AUTOSWITCH=1`: Disable auto-switch
- `DX_SWITCH=1`: Internal switching marker

### DevPod Integration

dx provides first-class DevPod support:

```rust
let builder = PodBuilder::new(".#pure", Mode::Pure);
builder.validate_flake()?;
builder.generate_devcontainer()?;
builder.build()?;
```

### Routing Preview

dx provides routing preview commands to help understand environment decisions:

```bash
dx check doctor shell-routing [--verbose]
dx check doctor pod-routing [--verbose]
```

Output format:
- Single-line action summary
- Optional verbose details with --verbose

## Testing

dx uses a comprehensive test suite:

- Unit tests within modules
- Integration tests in tests/
- Property tests for critical paths
- Manual test plans for UX validation

Run tests:
```bash
cargo test               # Run all tests
cargo test --doc        # Run doc tests
cargo test integration  # Run integration tests
```

## Code Style

- Follow Rust standard style guidelines
- Use descriptive variable names
- Comment complex logic
- Add tests for new features
- Keep functions focused and small
- Use Result for error handling
- Leverage the type system

## Pull Request Process

1. Fork the repository
2. Create a feature branch
3. Add tests for new functionality
4. Update documentation
5. Submit PR with description

## Release Process

1. Update version in Cargo.toml
2. Update CHANGELOG.md
3. Run test suite
4. Create git tag
5. Push to crates.io
