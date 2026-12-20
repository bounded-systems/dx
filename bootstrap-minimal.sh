#!/usr/bin/env bash
set -euo pipefail

# === dx Bootstrap - Minimal Nix Setup ===
# Purpose: Fetch nix-portable, make it available, then defer to install.sh
# Expectations: Tiny, idempotent, minimal dependencies (curl + bash)

# === Pinned Configuration ===
NP_VERSION="v012"
NP_SHA256_X86_64="b409c55904c909ac3aeda3fb1253319f86a89ddd1ba31a5dec33d4a06414c72a"  # Verified 2026-07-04 by downloading and hashing the real v012 x86_64 release asset
NP_SHA256_AARCH64="af41d8defdb9fa17ee361220ee05a0c758d3e6231384a3f969a314f9133744ea"

# === Architecture Detection ===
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
    echo "❌ Unsupported architecture: $ARCH" >&2
    exit 1
    ;;
esac

# === Paths ===
DXBIN="$HOME/.dx/bin"
DX_CACHE="$HOME/.dx/cache"
NP_BIN="$DX_CACHE/nix-portable-$NP_VERSION-$NP_ARCH"
NP_LINK="$DXBIN/nix"
NP_URL="https://github.com/DavHau/nix-portable/releases/download/$NP_VERSION/nix-portable-$NP_ARCH"

echo "🚀 dx bootstrap - Minimal Nix setup"
echo "   Architecture: $NP_ARCH"
echo "   Target: ~/.dx/bin/nix"

# === Create Directories ===
mkdir -p "$DXBIN" "$DX_CACHE"

# === Download and Verify nix-portable ===
if [ ! -x "$NP_BIN" ]; then
    echo "📥 Downloading nix-portable..."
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
            echo "❌ Unsupported OS" >&2
            exit 1
            ;;
    esac
    
    if [ "$ACTUAL_SHA256" != "$NP_SHA256" ]; then
        echo "❌ Checksum mismatch" >&2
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

# === Symlink to PATH ===
ln -sf "$NP_BIN" "$NP_LINK"

# === Minimal PATH for next steps ===
export PATH="$DXBIN:/bin:/sbin"

# === Validate Nix is Working ===
if ! "$NP_LINK" --version >/dev/null 2>&1; then
    echo "❌ nix-portable failed to start" >&2
    exit 1
fi

echo "✅ Bootstrap complete - Nix available at ~/.dx/bin/nix"
echo ""
echo "Next: Run ./install.sh to install dx binary"
echo "      Run ./setup.sh to configure environment hardening"
