#!/usr/bin/env bash
set -euo pipefail

# === dx Setup - Environment Hardening ===
# Purpose: Configure PATH guard system, ZDOTDIR, and lock down environment
# Expectations: Requires dx binary to be installed (run install.sh first)

DXBIN="$HOME/.dx/bin"

echo "🔒 dx setup - Environment hardening"
echo "   Configuring PATH guard system"
echo "   Setting up managed ZDOTDIR"

# === Verify Prerequisites ===
if [ ! -x "$DXBIN/dx" ]; then
    echo "❌ dx binary not found at ~/.dx/bin/dx" >&2
    echo "   Run ./install.sh first" >&2
    exit 1
fi

# === Set Ultra-Strict PATH ===
export PATH="$DXBIN:/bin"

# === Setup PATH Guard System ===
echo "📚 Installing PATH guard system..."

# Create required directories
mkdir -p "$HOME/.dx"/{lib,logs,zdotdir,forensics}
chmod 700 "$HOME/.dx/logs" "$HOME/.dx/forensics"

# Skip installing system command symlinks - using ultra-strict PATH
echo "📦 Ultra-strict PATH: only dx binary in ~/.dx/bin (no system symlinks)"

# Install PATH guard library
cat > "$HOME/.dx/lib/dx-path-guard.zsh" << 'ZSHLIB'
# PATH guard library - pure zsh enforcement and logging
setopt typeset_silent
zmodload -F zsh/datetime 2>/dev/null || true

: ${DX_EXPECTED_PATH:="$HOME/.dx/bin:/bin"}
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
  path=("$HOME/.dx/bin" "/bin")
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

# === Setup Managed ZDOTDIR ===
echo "🏠 Setting up managed ZDOTDIR..."

cat > "$HOME/.dx/zdotdir/.zshenv" << 'ZDOTENV'
# Managed by dx-path-guard
setopt typeset_silent
[ -r "$HOME/.dx/lib/dx-path-guard.zsh" ] && source "$HOME/.dx/lib/dx-path-guard.zsh"
dx_path_check_and_enforce "zdotdir.zshenv" 2>/dev/null || true
ZDOTENV

cat > "$HOME/.dx/zdotdir/.zprofile" << 'ZDOTPRO'
# Managed by dx-path-guard
setopt typeset_silent
[ -r "$HOME/.dx/lib/dx-path-guard.zsh" ] && source "$HOME/.dx/lib/dx-path-guard.zsh"
dx_path_check_and_enforce "zdotdir.zprofile" 2>/dev/null || true
ZDOTPRO

cat > "$HOME/.dx/zdotdir/.zshrc" << 'ZDOTRC'
# Managed by dx-path-guard - ultra-strict interactive shell
setopt typeset_silent
[ -r "$HOME/.dx/lib/dx-path-guard.zsh" ] && source "$HOME/.dx/lib/dx-path-guard.zsh"
dx_path_check_and_enforce "zdotdir.zshrc" 2>/dev/null || true

# Keep shell quiet
unsetopt beep 2>/dev/null || true

# Command not found handler - suggests dx routing
command_not_found_handler() {
  local cmd="$1"; shift
  printf 'dx: tool "%s" is not available on PATH (policy: ~/.dx/bin:/bin)\n' "$cmd" >&2
  # Suggest dx routing through Nix:
  printf 'hint: try -> dx run tool %s --refresh           # build/run via flake or pinned nixpkgs\n' "$cmd" >&2
  printf '      or  -> use ultra-strict PATH for maximum determinism\n' >&2
  return 127
}
ZDOTRC

cat > "$HOME/.dx/zdotdir/.zlogin" << 'ZDOTLOG'
# Managed by dx-path-guard
# Intentionally minimal
ZDOTLOG

cat > "$HOME/.dx/zdotdir/.zlogout" << 'ZDOTOUT'
# Managed by dx-path-guard
# Intentionally minimal
ZDOTOUT

# === Setup User Bootstrap ===
echo "🚀 Configuring user shell bootstrap..."

# Backup existing .zshenv if it exists
if [ -f "$HOME/.zshenv" ] && [ ! -f "$HOME/.zshenv.dx.bak.$(date +%Y%m%d%H%M%S)" ]; then
    echo "💾 Backing up existing .zshenv..."
    cp "$HOME/.zshenv" "$HOME/.zshenv.dx.bak.$(date +%Y%m%d%H%M%S)"
fi

# Create bootstrap .zshenv
cat > "$HOME/.zshenv" << 'ZSHENV'
# dx: bootstrap zshenv
setopt typeset_silent

# Optional disable switch: set DX_PATH_DISABLED=1 to disable PATH guard enforcement
# This keeps dx available but avoids clamping PATH. Logs still occur (DX_PATH_ENFORCE=0).
if [ -n "$DX_PATH_DISABLED" ]; then
  export ZDOTDIR="$HOME/.dx/zdotdir"
  # Ensure dx is in PATH but don't enforce anything else
  if ! echo "$PATH" | grep -q "$HOME/.dx/bin"; then
    export PATH="$HOME/.dx/bin:$PATH"
  fi
  export DX_EXPECTED_PATH="$PATH"  # Don't enforce any specific PATH
  export DX_PATH_ENFORCE=0
  : ${DX_PATH_STRICT_TTY_WARN:=0}
  [ -r "$HOME/.dx/lib/dx-path-guard.zsh" ] && source "$HOME/.dx/lib/dx-path-guard.zsh"
  dx_path_check_and_enforce "user.zshenv (disabled)" 2>/dev/null || true
else
  export ZDOTDIR="$HOME/.dx/zdotdir"
  # Early minimal PATH clamp in this stage itself
  typeset -gU path
  path=("$HOME/.dx/bin" "/bin")
  export PATH="${(j/:/)path}"
  export DX_EXPECTED_PATH="$HOME/.dx/bin:/bin"
  : ${DX_PATH_ENFORCE:=1}
  : ${DX_PATH_STRICT_TTY_WARN:=0}
  [ -r "$HOME/.dx/lib/dx-path-guard.zsh" ] && source "$HOME/.dx/lib/dx-path-guard.zsh"
  dx_path_check_and_enforce "user.zshenv" 2>/dev/null || true
fi
ZSHENV

# === Optional System Integration ===
echo "🕵️  Setting up system PATH snitch..."
if [ "$(id -u)" -eq 0 ] || sudo -n true 2>/dev/null; then
    echo "📍 Installing system-level PATH snitch..."
    sudo tee /etc/zshenv.dx-snitch >/dev/null << 'SNITCH'
# >>> DX PATH SNITCH BEGIN >>>
# Forensics-only PATH snitch. Pure zsh; safe and silent.
if [ -z "${DX_PATH_SNITCH_DISABLED}" ]; then
  setopt typeset_silent
  if [ -n "${HOME:-}" ] && [ -d "${HOME}/.dx/logs" ]; then
    DX_SNITCH_LOGFILE="${HOME}/.dx/logs/zsh-path.ndjson"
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
        sudo cp /etc/zshenv "/etc/zshenv.bak.$(date +%Y%m%d%H%M%S)" 2>/dev/null || true
        echo '# dx: include snitch' | sudo tee -a /etc/zshenv >/dev/null
        echo '[ -r /etc/zshenv.dx-snitch ] && . /etc/zshenv.dx-snitch' | sudo tee -a /etc/zshenv >/dev/null
    fi
    echo "✅ System PATH snitch installed"
else
    echo "ℹ️  Skipping system PATH snitch (no sudo access)"
    echo "   PATH guard will work without it"
fi

# === Validate Setup ===
echo "🔍 Validating environment setup..."

# Check PATH guard library
if [ -r "$HOME/.dx/lib/dx-path-guard.zsh" ]; then
    echo "✅ PATH guard library installed"
else
    echo "❌ PATH guard library missing" >&2
    exit 1
fi

# Check ZDOTDIR configuration
if [ -f "$HOME/.zshenv" ] && grep -q "ZDOTDIR.*\.dx/zdotdir" "$HOME/.zshenv"; then
    echo "✅ ZDOTDIR bootstrap configured"
else
    echo "❌ ZDOTDIR bootstrap not configured" >&2
    exit 1
fi

# === Success ===
echo ""
echo "✅ Environment hardening complete!"
echo ""
echo "🔒 PATH hardened to: ~/.dx/bin:/bin (ultra-strict)"
echo "📁 ZDOTDIR managed at: ~/.dx/zdotdir"
echo "📊 PATH logging: ~/.dx/logs/zsh-path.ndjson"
echo ""
echo "🎯 Next steps:"
echo "   exec zsh                       # Start new shell with hardened environment"
echo "   dx --version                   # Verify dx is working"
echo "   echo \$PATH                     # Should show strict PATH"
echo "   tail ~/.dx/logs/zsh-path.ndjson # View PATH activity"
echo ""
echo "🛡️  Environment is now deterministic and auditable!"
