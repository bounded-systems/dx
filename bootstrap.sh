#!/usr/bin/env bash
set -euo pipefail

# === Pinned Configuration (Update deliberately) ===
NP_VERSION="v012"
NP_SHA256_X86_64="e9e7d83c9a26e60cc3d50fc39a7b21a5ad8ca1c8b4d57b8b41b6b6d4c4b4b4b4"  # Placeholder - needs real checksum
NP_SHA256_AARCH64="af41d8defdb9fa17ee361220ee05a0c758d3e6231384a3f969a314f9133744ea"
FLAKE_PATH="${1:-$PWD}"

# === Detect Architecture ===
ARCH="$(uname -m)"
case "$ARCH" in
  x86_64|amd64)
    NP_ARCH="x86_64"
    NP_SHA256="$NP_SHA256_X86_64"
    ;;
  aarch64|arm64)
    NP_ARCH="aarch64" 
    NP_SHA256="$NP_SHA256_AARCH64"
    ;;
  *)
    echo "Unsupported architecture: $ARCH" >&2
    exit 1
    ;;
esac

# === Paths (follows your preference for ~/.dx/bin and isolated state) ===
DXBIN="$HOME/.dx/bin"
DX_STATE="$HOME/.dx/nix"
NP_CACHE="$HOME/.dx/cache"
NP_BIN="$NP_CACHE/nix-portable-$NP_VERSION-$NP_ARCH"
NP_LINK="$DXBIN/nix"
NP_URL="https://github.com/DavHau/nix-portable/releases/download/$NP_VERSION/nix-portable-$NP_ARCH"

echo "🚀 dx bootstrap - Installing deterministic development environment"
echo "   Architecture: $NP_ARCH"
echo "   nix-portable: $NP_VERSION"
echo "   Target: ~/.dx/bin/dx"

# === Create Directories ===
mkdir -p "$DXBIN" "$DX_STATE" "$NP_CACHE"

# === Download and Verify nix-portable ===
if [ ! -x "$NP_BIN" ]; then
    echo "📥 Downloading pinned nix-portable..."
    tmp="$(mktemp)"
    curl -fsSL "$NP_URL" -o "$tmp"
    
    # Verify checksum
    case "$(uname -s)" in
        Darwin)
            ACTUAL_SHA256="$(shasum -a 256 "$tmp" | awk '{print $1}')"
            ;;
        Linux)
            ACTUAL_SHA256="$(sha256sum "$tmp" | awk '{print $1}')"
            ;;
        *)
            echo "Unsupported OS for checksum verification" >&2
            exit 1
            ;;
    esac
    
    if [ "$ACTUAL_SHA256" != "$NP_SHA256" ]; then
        echo "❌ Checksum mismatch for nix-portable" >&2
        echo "   Expected: $NP_SHA256" >&2
        echo "   Actual:   $ACTUAL_SHA256" >&2
        exit 1
    fi
    
    install -m 0755 "$tmp" "$NP_BIN"
    rm -f "$tmp"
    echo "✅ Downloaded and verified nix-portable"
else
    echo "♻️  Using cached nix-portable"
fi

# === Symlink nix-portable to PATH (for bootstrap, HM will manage later) ===
ln -sf "$NP_BIN" "$NP_LINK"

# === Set minimal PATH for bootstrap ===
export PATH="$DXBIN:/usr/bin:/bin:/sbin"

# === Configure nix-portable with isolated state ===
export NIX_CONF_DIR="$DX_STATE/etc"
mkdir -p "$NIX_CONF_DIR"

# === Determine User and Home Manager Configuration ===
USER="${USER:-$(whoami)}"
HM_CONFIG_ATTR="homeManagerConfigurations.$USER"

echo "🏗️  Building Home Manager configuration..."

# === Build Home Manager activation package ===
NIX_CONFIG="experimental-features = nix-command flakes" \
"$NP_LINK" build \
  --extra-experimental-features "nix-command flakes" \
  --no-link \
  --print-out-paths \
  "$FLAKE_PATH#$HM_CONFIG_ATTR.activationPackage" \
  > "$DX_STATE/activation-path.txt"

ACTIVATION_PATH="$(cat "$DX_STATE/activation-path.txt")"
echo "📦 Built activation package: $ACTIVATION_PATH"

# === Activate Home Manager Configuration ===
echo "⚙️  Activating Home Manager configuration..."
"$ACTIVATION_PATH/activate"

# === Setup PATH Guard System ===
echo "🔒 Setting up PATH guard system..."

# Create required directories for PATH guard
mkdir -p "$HOME/.dx"/{lib,logs,zdotdir,forensics}
chmod 700 "$HOME/.dx/logs" "$HOME/.dx/forensics"

# Install essential system command symlinks to ~/.dx/bin
echo "📦 Installing essential system commands..."
for cmd in find head tail env awk base64 basename curl cut dirname grep install mktemp od readlink shasum sort tr uname uniq whoami; do
    if [ -x "/usr/bin/$cmd" ] && [ ! -L "$DXBIN/$cmd" ]; then
        ln -sf "/usr/bin/$cmd" "$DXBIN/$cmd"
    fi
done

# Handle commands that might be in /bin instead of /usr/bin
for cmd in cat; do
    if [ -x "/bin/$cmd" ] && [ ! -L "$DXBIN/$cmd" ]; then
        ln -sf "/bin/$cmd" "$DXBIN/$cmd"
    elif [ -x "/usr/bin/$cmd" ] && [ ! -L "$DXBIN/$cmd" ]; then
        ln -sf "/usr/bin/$cmd" "$DXBIN/$cmd"
    fi
done

# Install dx-path-guard library
echo "📚 Installing PATH guard library..."
cat > "$HOME/.dx/lib/dx-path-guard.zsh" << 'ZSHLIB'
# Shared library: snitch, expected PATH, detection, enforcement. Pure zsh.
setopt typeset_silent
zmodload -F zsh/datetime 2>/dev/null || true

: ${DX_EXPECTED_PATH:="$HOME/.dx/bin:/usr/bin:/bin:/sbin"}
: ${DX_SNITCH_LOGFILE:="$HOME/.dx/logs/zsh-path.ndjson"}
: ${DX_PATH_ENFORCE:=1}         # 1=enforce, 0=only detect
: ${DX_PATH_STRICT_TTY_WARN:=0} # 1=warn user on TTY when mismatches occur
: ${DX_PATH_TRACE:=0}           # 1=extra tracing

dx__ts() {
  if typeset -f EPOCHREALTIME >/dev/null 2>&1 || true; then
    print -r -- "${EPOCHREALTIME}"
  else
    print -r -- "$(date +%s 2>/dev/null || print -r -- 0)"
  fi
}

dx__append_json() {
  # $1 = stage, $2 = event, $3 = before_path, $4 = after_path
  # Minimize quoting complexity; we don't embed quotes in PATH segments.
  local ts pid ppid shlvl intf
  ts="$(dx__ts)"
  pid="$$"
  ppid="${PPID:--1}"
  shlvl="${SHLVL:-0}"
  intf="$([[ -o interactive ]] && print -r -- true || print -r -- false)"
  {
    print -r -- "{\"ts\":\"$ts\",\"stage\":\"$1\",\"event\":\"$2\",\"pid\":$pid,\"ppid\":$ppid,\"shlvl\":$shlvl,\"interactive\":$intf,\"expected\":\"${DX_EXPECTED_PATH}\",\"before\":\"${3:-}\",\"after\":\"${4:-$PATH}\",\"zdotdir\":\"${ZDOTDIR:-}\",\"home\":\"${HOME:-}\"}"
  } >>| "$DX_SNITCH_LOGFILE" 2>/dev/null || true
}

dx_path_expected() {
  print -nr -- "$DX_EXPECTED_PATH"
}

dx_path_equal_expected() {
  [[ "$PATH" == "$DX_EXPECTED_PATH" ]]
}

dx_path_enforce() {
  local before="$PATH"
  typeset -gU path
  path=("$HOME/.dx/bin" "/usr/bin" "/bin" "/sbin")
  export PATH="${(j/:/)path}"
  dx__append_json "${1:-enforce}" "enforce" "$before" "$PATH"
}

dx_path_check_and_enforce() {
  local stage="${1:-unknown}"
  local before="$PATH"
  if dx_path_equal_expected; then
    [[ "$DX_PATH_TRACE" = 1 ]] && dx__append_json "$stage" "ok" "$before" "$PATH"
    return 0
  fi
  dx__append_json "$stage" "mismatch" "$before" "$PATH"
  if [[ "$DX_PATH_ENFORCE" = 1 ]]; then
    dx_path_enforce "$stage"
    if [[ -t 2 && "$DX_PATH_STRICT_TTY_WARN" = 1 ]]; then
      print -ru2 -- "[dx-path-guard] PATH clamped at $stage"
    fi
    return 0
  else
    if [[ -t 2 && "$DX_PATH_STRICT_TTY_WARN" = 1 ]]; then
      print -ru2 -- "[dx-path-guard] PATH mismatch at $stage (not enforcing)"
    fi
    return 1
  fi
}
ZSHLIB

# Create ZDOTDIR managed files
echo "🏠 Setting up ZDOTDIR configuration..."
cat > "$HOME/.dx/zdotdir/.zshenv" << 'ZDOTENV'
# Managed by dx-path-guard
setopt typeset_silent
# Ensure library is available
[ -r "$HOME/.dx/lib/dx-path-guard.zsh" ] && source "$HOME/.dx/lib/dx-path-guard.zsh"
# Early check and clamp for any shells that load after this point
dx_path_check_and_enforce "zdotdir.zshenv" 2>/dev/null || true
ZDOTENV

cat > "$HOME/.dx/zdotdir/.zprofile" << 'ZDOTPRO'
# Managed by dx-path-guard
setopt typeset_silent
[ -r "$HOME/.dx/lib/dx-path-guard.zsh" ] && source "$HOME/.dx/lib/dx-path-guard.zsh"
dx_path_check_and_enforce "zdotdir.zprofile" 2>/dev/null || true
ZDOTPRO

cat > "$HOME/.dx/zdotdir/.zshrc" << 'ZDOTRC'
# Managed by dx-path-guard
setopt typeset_silent
[ -r "$HOME/.dx/lib/dx-path-guard.zsh" ] && source "$HOME/.dx/lib/dx-path-guard.zsh"
dx_path_check_and_enforce "zdotdir.zshrc" 2>/dev/null || true
# Optional: keep shell quiet
unsetopt beep 2>/dev/null || true
ZDOTRC

cat > "$HOME/.dx/zdotdir/.zlogin" << 'ZDOTLOG'
# Managed by dx-path-guard
# Intentionally minimal
ZDOTLOG

cat > "$HOME/.dx/zdotdir/.zlogout" << 'ZDOTOUT'
# Managed by dx-path-guard
# Intentionally minimal
ZDOTOUT

# Backup existing .zshenv if it exists
if [ -f "$HOME/.zshenv" ] && [ ! -f "$HOME/.zshenv.dx.bak.$(date +%Y%m%d%H%M%S)" ]; then
    echo "💾 Backing up existing .zshenv..."
    cp "$HOME/.zshenv" "$HOME/.zshenv.dx.bak.$(date +%Y%m%d%H%M%S)"
fi

# Create bootstrap .zshenv
echo "🚀 Creating ZDOTDIR bootstrap in ~/.zshenv..."
cat > "$HOME/.zshenv" << 'ZSHENV'
# dx: bootstrap zshenv
setopt typeset_silent
export ZDOTDIR="$HOME/.dx/zdotdir"
# Early minimal PATH clamp in this stage itself
typeset -gU path
path=("$HOME/.dx/bin" "/usr/bin" "/bin" "/sbin")
export PATH="${(j/:/)path}"
export DX_EXPECTED_PATH="$HOME/.dx/bin:/usr/bin:/bin:/sbin"
: ${DX_PATH_ENFORCE:=1}
: ${DX_PATH_STRICT_TTY_WARN:=0}
[ -r "$HOME/.dx/lib/dx-path-guard.zsh" ] && source "$HOME/.dx/lib/dx-path-guard.zsh"
dx_path_check_and_enforce "user.zshenv" 2>/dev/null || true
ZSHENV

# Install system-level PATH snitch (optional, requires sudo)
if [ "$(id -u)" -eq 0 ] || sudo -n true 2>/dev/null; then
    echo "🕵️ Installing system-level PATH snitch..."
    sudo tee /etc/zshenv.dx-snitch >/dev/null << 'SNITCH'
# >>> DX PATH SNITCH BEGIN >>>
# Forensics-only PATH snitch. Pure zsh; safe and silent. Controlled by DX_PATH_SNITCH_DISABLED=1 to disable.
if [ -z "${DX_PATH_SNITCH_DISABLED}" ]; then
  setopt typeset_silent
  # Only log if a per-user log directory exists, to avoid creating files as root.
  if [ -n "${HOME:-}" ] && [ -d "${HOME}/.dx/logs" ]; then
    DX_SNITCH_LOGFILE="${HOME}/.dx/logs/zsh-path.ndjson"
    # Inline minimal appender (no external commands)
    # ts
    zmodload -F zsh/datetime 2>/dev/null || true
    if typeset -f EPOCHREALTIME >/dev/null 2>&1 || true; then
      _dx_ts="${EPOCHREALTIME}"
    else
      _dx_ts="0"
    fi
    _dx_pid="$$"
    _dx_ppid="${PPID:--1}"
    _dx_shlvl="${SHLVL:-0}"
    if [[ -o interactive ]]; then _dx_intf="true"; else _dx_intf="false"; fi
    {
      print -r -- "{\"ts\":\"${_dx_ts}\",\"stage\":\"/etc/zshenv\",\"event\":\"enter\",\"pid\":${_dx_pid},\"ppid\":${_dx_ppid},\"shlvl\":${_dx_shlvl},\"interactive\":${_dx_intf},\"before\":\"${PATH:-}\",\"home\":\"${HOME:-}\",\"zdotdir\":\"${ZDOTDIR:-}\"}"
    } >>| "${DX_SNITCH_LOGFILE}" 2>/dev/null || true
    unset _dx_ts _dx_pid _dx_ppid _dx_shlvl _dx_intf
  fi
fi
# <<< DX PATH SNITCH END <<<
SNITCH

    # Add snitch include to /etc/zshenv if not present
    if ! sudo grep -qF 'zshenv.dx-snitch' /etc/zshenv 2>/dev/null; then
        sudo cp /etc/zshenv /etc/zshenv.bak.$(date +%Y%m%d%H%M%S) 2>/dev/null || true
        echo '# dx: include snitch' | sudo tee -a /etc/zshenv >/dev/null
        echo '[ -r /etc/zshenv.dx-snitch ] && . /etc/zshenv.dx-snitch' | sudo tee -a /etc/zshenv >/dev/null
    fi
else
    echo "ℹ️  Skipping system-level PATH snitch (no sudo access)"
fi

echo "✅ PATH guard system configured!"

# === Validate Installation ===
echo "🔍 Validating installation..."

if [ ! -x "$HOME/.dx/bin/dx" ]; then
    echo "❌ dx binary not found at ~/.dx/bin/dx" >&2
    exit 1
fi

# Test dx binary
if ! "$HOME/.dx/bin/dx" --version >/dev/null 2>&1; then
    echo "❌ dx --version failed" >&2
    exit 1
fi

# Test PATH guard system
echo "🔒 Testing PATH guard system..."
if [ -r "$HOME/.dx/lib/dx-path-guard.zsh" ]; then
    echo "✅ PATH guard library installed"
else
    echo "❌ PATH guard library missing" >&2
fi

if [ -f "$HOME/.zshenv" ] && grep -q "ZDOTDIR.*\.dx/zdotdir" "$HOME/.zshenv"; then
    echo "✅ ZDOTDIR bootstrap configured"
else
    echo "❌ ZDOTDIR bootstrap not configured" >&2
fi

# === Success ===
echo "✅ Bootstrap complete!"
echo ""
echo "🎯 dx installed to: ~/.dx/bin/dx"
echo "🛤️  PATH hardened to: ~/.dx/bin:/usr/bin:/bin:/sbin"
echo "🔒 PATH guard system: Active with NDJSON logging"
echo "📁 ZDOTDIR managed at: ~/.dx/zdotdir"
echo "📍 Restart your shell or run: exec zsh"
echo ""
echo "Next steps:"
echo "  dx --version                    # Verify installation"
echo "  dx check host                   # Check environment determinism"
echo "  tail ~/.dx/logs/zsh-path.ndjson # View PATH guard logs"
echo "  echo \$ZDOTDIR                   # Should show ~/.dx/zdotdir"
echo ""

# === Optional: Show current state ===
echo "Current PATH: $PATH"
echo "nix binary: $(command -v nix)"
echo "dx binary: $(command -v dx)"
