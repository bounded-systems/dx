# dx - Development Experience CLI

A CLI tool for deterministic development environments across host, shell, containers & CI.

## Environment Variables

### Shell Control
- `DX_DEV_SHELL_ACTIVE=1` - Indicates active devshell (managed internally)
- `DX_SWITCH=1` - Internal marker for shell switching process  
- `DX_ALLOW_NESTED=1` - Enable explicit shell nesting (user opt-in)
- `DX_DISABLE_AUTOSWITCH=1` - Disable automatic shell switching (user opt-out)

### Warp Integration  
- `TERM_PROGRAM=WarpTerminal` - Auto-detected Warp terminal
- `DX_WARPIFY=1` - Enable Warp integration
- `DX_WARPIFY_FORMAT=DCS` - Use DCS control sequence format
- `DX_DISABLE_WARPIFY_AUTO=1` - Disable automatic Warp detection
- `DX_FORCE_WARPIFY=1` - Force Warp integration regardless of terminal
- `DX_WARPIFY_DEBUG=1` - Enable debug logging for Warp integration

### Shell & Pod Behavior
The default behavior is to auto-switch when entering an interactive shell/pod while already in a devshell/pod. 
This avoids accidentally deep nesting of environments.

To control this behavior:
- Set `DX_DISABLE_AUTOSWITCH=1` to prevent auto-switching and get a warning instead
- Set `DX_ALLOW_NESTED=1` to explicitly allow nesting
- Use `dx run shell/pod --switch` to explicitly request switching

## Usage

Basic commands:
```bash
# Enter pure development shell
dx run shell --pure

# Enter shell with specific profile  
dx run shell --profile dev

# Switch to new shell (replace current)
dx run shell --switch

# Run command in shell
dx run shell -- cargo test

# Enter development pod with DevPod backend
dx run pod --pure

# Switch to new pod (replace current)
dx run pod --switch

# Run command in pod
dx run pod -- cargo test

# Preview shell/pod routing
dx doctor shell-routing [--verbose]
dx doctor pod-routing [--verbose]

# Build dx from source and update symlinks
dx self build [--release] [--verbose]
```

## Development Container Support

The pod scope supports both Docker/Podman containers and DevPod workspaces. For DevPod support:

1. Install DevPod: 
```bash
ds run tool devpod
```

2. Generate devcontainer config:
```bash
dx-pod-build
```

3. Use pod commands:
```bash
dx run pod              # interactive
dx run pod -- <cmd>    # run command
```

The pod implementation handles automatic container initialization and switching to prevent nested environments.
