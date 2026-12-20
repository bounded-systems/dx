# DX Configuration Guide

DX provides a robust configuration system that allows you to customize its behavior through a combination of:
- Configuration files
- Environment variables
- Command-line flags
- Well-known feature toggles

## Configuration File

DX stores its configuration in `${XDG_CONFIG_HOME}/dx/startup.toml` (defaults to `~/.config/dx/startup.toml`). This file uses TOML format and can be edited directly or through the `dx config` command.

Example configuration:
```toml
[devshell]
auto_activate = true
prefer_direnv = true

[devshell.init]
prompt = "ask"  # "ask" | "always" | "never"

[devshell.mode]
default = "auto"  # "auto" | "pure" | "default"

[devshell.nesting]
allow = false

[path.guard]
enabled = true
ultra_strict = true

[warp]
warpify.enabled = true
```

## Configuration Keys

### Development Shell Settings

| Key | Type | Default | Description |
|-----|------|---------|-------------|
| `devshell.auto_activate` | bool | `true` | Automatically activate development shells when entering directories |
| `devshell.prefer_direnv` | bool | `true` | Use direnv for shell activation when available |
| `devshell.init.prompt` | string | `"ask"` | When to prompt for shell initialization (`"ask"`, `"always"`, `"never"`) |
| `devshell.mode.default` | string | `"auto"` | Default shell mode (`"auto"`, `"pure"`, `"default"`) |
| `devshell.nesting.allow` | bool | `false` | Allow nested development shells |

### Path Guard Settings

| Key | Type | Default | Description |
|-----|------|---------|-------------|
| `path.guard.enabled` | bool | `true` | Enable PATH validation and restrictions |
| `path.guard.ultra_strict` | bool | `true` | Enable ultra-strict mode (only `~/.dx/bin` and `/bin` allowed) |

### Warp Integration

| Key | Type | Default | Description |
|-----|------|---------|-------------|
| `warp.warpify.enabled` | bool | `true` | Enable Warp terminal integration features |

## Environment Variables

All configuration keys can be overridden by environment variables. The environment variables take precedence over values in the configuration file.

| Variable | Type | Default | Description |
|----------|------|---------|-------------|
| `DX_DEVSHELL_AUTO` | bool | `1` | Override `devshell.auto_activate` |
| `DX_PREFER_DIRENV` | bool | `1` | Override `devshell.prefer_direnv` |
| `DX_DEVSHELL_INIT_PROMPT` | string | `"ask"` | Override `devshell.init.prompt` |
| `DX_ENV_MODE` | string | `"auto"` | Override `devshell.mode.default` |
| `DX_ALLOW_NESTED` | bool | `0` | Override `devshell.nesting.allow` |
| `DX_PATH_GUARD` | bool | `1` | Override `path.guard.enabled` |
| `DX_ULTRA_STRICT` | bool | `1` | Override `path.guard.ultra_strict` |
| `DX_WARPIFY` | bool | `1` | Override `warp.warpify.enabled` |

Boolean variables accept: `1`/`0`, `true`/`false`, `yes`/`no`, `on`/`off`

## Features

DX provides high-level features that can be enabled/disabled with the `dx config enable` and `dx config disable` commands. These features map to one or more configuration settings.

### Available Features

| Feature | Description | Settings |
|---------|-------------|----------|
| `devshell` | Development shell auto-activation | `devshell.auto_activate=true`<br>`devshell.prefer_direnv=true` |
| `strict-path` | Strict PATH guarding | `path.guard.enabled=true`<br>`path.guard.ultra_strict=true` |
| `warpify` | Warp terminal integration | `warp.warpify.enabled=true` |
| `nesting` | Nested development shells | `devshell.nesting.allow=true` |

Example:
```bash
# Enable development shell auto-activation
dx config enable devshell

# Disable strict PATH mode
dx config disable strict-path
```

### Feature Dependencies

Some features have dependencies on other features:

- `nesting` requires `devshell` to be enabled
- `strict-path` may conflict with `warpify` in some cases

## Path Management

The PATH guard feature provides strong control over which directories can be included in your `PATH` environment variable.

### Ultra-Strict Mode

When `path.guard.ultra_strict` is enabled:

- Only `~/.dx/bin` and `/bin` are allowed in PATH
- Other directories are removed from PATH
- Tools must be either:
  - Installed in `~/.dx/bin`
  - Present in `/bin`
  - Run via `dx run tool`

This provides maximum determinism by ensuring all tools are explicitly managed by dx.

### Standard Mode

When `path.guard.enabled` is true but `ultra_strict` is false:

- Standard system paths are allowed (`/bin`, `/usr/bin`, `/usr/local/bin`)
- DX bin directory (`~/.dx/bin`) is always included
- Additional paths can be added via `DX_ALLOWED_PATHS`

### Running Blocked Tools

When a tool is blocked by path restrictions:

1. Use `dx run tool` to run it through dx routing:
   ```bash
   dx run tool cargo build
   ```

2. Add its directory to allowed paths:
   ```bash
   export DX_ALLOWED_PATHS="/usr/local/bin:$DX_ALLOWED_PATHS"
   ```

3. Install it via dx package management:
   ```bash
   dx install cargo
   ```

## Command Reference

### Reading Configuration

```bash
# Show current configuration
dx config show

# Show in different formats
dx config show --json
dx config show --toml

# Get specific value
dx config get devshell.auto_activate
```

### Modifying Configuration

```bash
# Set specific value
dx config set devshell.auto_activate true
dx config set devshell.init.prompt ask

# Unset value (restore default)
dx config unset devshell.auto_activate

# Enable/disable features
dx config enable devshell
dx config disable strict-path
```

### Validation

```bash
# Check configuration health
dx config doctor

# Shows:
# - Schema validation
# - Path permissions
# - Feature dependencies
# - Common misconfigurations
# - Suggested fixes
```

## Best Practices

1. **Start Conservative**:
   - Begin with `strict-path` disabled
   - Enable features gradually as needed
   - Use `dx config doctor` to validate changes

2. **Path Management**:
   - Prefer `dx run tool` over adding paths
   - Keep ultra-strict mode enabled when possible
   - Use dx package management for new tools

3. **Development Shells**:
   - Enable `devshell` for auto-activation
   - Use `pure` mode for maximum determinism
   - Avoid nesting unless specifically needed

4. **Environment Variables**:
   - Use for temporary overrides only
   - Document overrides in project README
   - Consider making overrides permanent in config

5. **Configuration Files**:
   - Keep in version control
   - Document any custom settings
   - Use comments to explain non-default values

## Migration Guide

### From Legacy Configuration

If you have an existing `~/.dx/config/startup.toml`:

1. It will be automatically migrated
2. New settings will use defaults
3. Old settings will be preserved
4. File will be moved to XDG location

### From Other Tools

If you're migrating from other development environment tools:

1. **From direnv**:
   ```bash
   dx config enable devshell
   dx config set devshell.prefer_direnv true
   ```

2. **From path managers**:
   ```bash
   dx config enable strict-path
   dx config set path.guard.ultra_strict false  # Initially
   ```

3. **From shell customizations**:
   ```bash
   dx config enable warpify  # If using Warp
   dx env init --takeover    # Migrate shell config
   ```

## Example Configurations

### Maximum Determinism
```toml
[devshell]
auto_activate = true
prefer_direnv = true
init.prompt = "never"
mode.default = "pure"
nesting.allow = false

[path.guard]
enabled = true
ultra_strict = true

[warp]
warpify.enabled = false
```

### Developer Friendly
```toml
[devshell]
auto_activate = true
prefer_direnv = true
init.prompt = "ask"
mode.default = "auto"
nesting.allow = true

[path.guard]
enabled = true
ultra_strict = false

[warp]
warpify.enabled = true
```

### CI Environment
```toml
[devshell]
auto_activate = false
prefer_direnv = false
init.prompt = "never"
mode.default = "pure"
nesting.allow = false

[path.guard]
enabled = true
ultra_strict = false

[warp]
warpify.enabled = false
```
