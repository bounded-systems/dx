//! Platform detection using compile-time constants (PATH-independent)
//!
//! This module provides platform detection without runtime subprocess calls.
//! The platform string is embedded at compile time via build.rs from either:
//! - DX_UNAME environment variable (from Nix builds)
//! - CARGO_CFG_TARGET_OS fallback (for non-Nix builds)

/// Compile-time platform string (e.g., "Darwin", "Linux")
pub const DX_UNAME: &str = env!("DX_UNAME");

/// Get the platform string (e.g., "Darwin", "Linux")
#[inline]
pub fn uname() -> &'static str {
    DX_UNAME
}

/// Check if running on Darwin/macOS
#[inline]
pub fn is_darwin() -> bool {
    DX_UNAME == "Darwin"
}

/// Check if running on Linux
#[inline]
pub fn is_linux() -> bool {
    DX_UNAME == "Linux"
}

/// Check if running on FreeBSD
#[inline]
pub fn is_freebsd() -> bool {
    DX_UNAME == "FreeBSD"
}

/// Check if running on Windows
#[inline]
pub fn is_windows() -> bool {
    DX_UNAME == "Windows_NT"
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn uname_is_non_empty() {
        assert!(!uname().is_empty());
        assert!(uname().len() > 0);
    }

    #[test]
    fn platform_helpers_are_consistent() {
        let platform = uname();

        // Only one platform should be true
        let platform_checks = [is_darwin(), is_linux(), is_freebsd(), is_windows()];

        // At least one should be true (unless we're on an unsupported platform)
        if ["Darwin", "Linux", "FreeBSD", "Windows_NT"].contains(&platform) {
            assert_eq!(platform_checks.iter().filter(|&&x| x).count(), 1);
        }
    }

    #[test]
    fn dx_uname_constant_matches_function() {
        assert_eq!(DX_UNAME, uname());
    }
}
