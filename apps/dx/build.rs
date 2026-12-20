fn main() {
    // Embed DX_UNAME from Nix build environment at compile time (PATH-independent)
    let dx_uname = std::env::var("DX_UNAME").unwrap_or_else(|_| {
        match std::env::var("CARGO_CFG_TARGET_OS").as_deref() {
            Ok("macos") => "Darwin".to_string(),
            Ok("linux") => "Linux".to_string(),
            Ok("freebsd") => "FreeBSD".to_string(),
            Ok("netbsd") => "NetBSD".to_string(),
            Ok("openbsd") => "OpenBSD".to_string(),
            Ok("dragonfly") => "DragonFly".to_string(),
            Ok("windows") => "Windows_NT".to_string(),
            Ok(other) => other.to_string(),
            Err(_) => "Unknown".to_string(),
        }
    });

    println!("cargo:rustc-env=DX_UNAME={}", dx_uname);
    println!("cargo:rerun-if-env-changed=DX_UNAME");
    println!("cargo:rerun-if-env-changed=CARGO_CFG_TARGET_OS");

    // Allow explicit override to keep developer escape hatch
    if std::env::var("DX_ALLOW_FOREIGN_CARGO").ok().as_deref() == Some("1") {
        return;
    }

    #[cfg(unix)]
    {
        use std::{fs, path::PathBuf};

        fn which(name: &str) -> Option<PathBuf> {
            let path_env = std::env::var_os("PATH")?;
            let bin_name = name.to_string();

            for path_dir in std::env::split_paths(&path_env) {
                let candidate = path_dir.join(&bin_name);
                if candidate.is_file() {
                    return Some(candidate);
                }
            }
            None
        }

        fn canon(p: &std::path::Path) -> std::path::PathBuf {
            fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf())
        }

        fn is_nix_store(p: &std::path::Path) -> bool {
            p.to_string_lossy().starts_with("/nix/store/")
        }

        if let Some(cargo) = which("cargo") {
            let c = canon(&cargo);
            if !is_nix_store(&c) {
                // Build fails fast with an actionable message
                panic!(
                    "dx must be built with a Nix-pinned cargo.\n\
                     Detected cargo: {}\n\
                     Use:\n  - nix develop .# -c cargo build --locked --release --bin dx\n  - or: dx dev enter\n\
                     Override (not recommended): DX_ALLOW_FOREIGN_CARGO=1",
                    c.display()
                );
            }
        }
    }
}
