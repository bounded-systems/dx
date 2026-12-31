# dx - Development Experience CLI

A CLI tool for deterministic development environments across host, shell, containers & CI.

## Environment Variables

### Shell Control
- `DX_DEV_SHELL_ACTIVE=1` - Indicates active devshell (managed internally)
- `DX_SWITCH=1` - Internal marker for shell switching process  
- `DX_ALLOW_NESTED=1` - Enable explicit shell nesting (user opt-in)
- `DX_DISABLE_AUTOSWITCH=1` - Disable automatic shell switching (user opt-out)

### Warp Integration  
- `TERM_PROGRAM=WarpTerminal`, or `WARP_SESSION_ID` set - Auto-detected Warp terminal
- `DX_WARPIFY=1` - Enable Warp integration (dx also sets it inside the shell)
- `DX_WARPIFY_FORMAT=DCS` - Set by dx inside the shell; dx does not read it
- `DX_DISABLE_WARPIFY_AUTO` or `DX_NO_WARPIFY` - Disable automatic Warp detection and `DX_WARPIFY`
- `DX_FORCE_WARPIFY` - Force Warp integration regardless of terminal; wins over the disable variables
- `DX_WARPIFY_DEBUG` - Enable debug logging for Warp integration

The last three lines count as set with any value, even `0`. The order is: the `--warpify` flag,
then off when output is not a terminal, then force, disable, `DX_WARPIFY=1` and detection.

### Shell & Pod Behavior
An interactive `dx run shell` replaces the current shell when `IN_NIX_SHELL` is set. In another kind
of devshell it prints a hint and stops. Given a command, it runs the command and replaces nothing. With the DevPod backend, an interactive
`dx run pod` inside a pod switches to the new one.
This avoids accidentally deep nesting of environments.

`dx run shell` refuses to start while there are uncommitted or untracked changes, as the
[contract](../../docs/DX_CONTRACT_INVARIANT.md) asks. It lists them, leaves them as they are and
exits with an error. Commit them if the command needs them. With `--wip`, dx puts them into a stash
named `dx-auto-stash-<time>-<process>` and goes on without them. It prints the `git stash apply` line that
brings them back; dx does not run that line for you, and a copy stays in the stash list.
`dx run pod` also stashes only with `--wip`, and prints the same line.

`dx build dx --wip` stashes what is not staged, builds, and brings it back itself; a copy stays in
the stash list. It refuses a file that is staged and then changed again.

To control this behavior:
- Set `DX_DISABLE_AUTOSWITCH=1` to prevent auto-switching and get a warning instead
- Set `DX_ALLOW_NESTED=1` to explicitly allow nesting
- Use `dx run shell --switch` to explicitly request switching (`dx run pod` has no such flag)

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
dx run pod --pure --backend devpod

# Run command in pod
dx run pod -- cargo test

# Preview shell/pod routing
dx check doctor shell-routing [--verbose]
dx check doctor pod-routing [--verbose]
```

## Development Container Support

The pod scope supports both Docker/Podman containers and DevPod workspaces. For DevPod, install
DevPod and Docker yourself; `dx run pod` then writes `.devcontainer/devcontainer.json` if it is missing.

```bash
dx run pod              # interactive
dx run pod -- <cmd>    # run command
```

The pod implementation handles automatic container initialization and switching to prevent nested environments.
