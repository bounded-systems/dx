{ lib, pkgs, fenix, rustPlatform, pkg-config, openssl, stdenv, frameworks }:

let
  toolchain = fenix.stable.withComponents [
    "cargo"
    "clippy"
    "rust-src"
    "rustc"
  ];
in rustPlatform.buildRustPackage rec {
  pname = "cursor-agent";
  version = "0.1.0";

  src = pkgs.fetchFromGitHub {
    owner = "cursor";
    repo = "cursor";
    rev = "main";
    sha256 = lib.fakeSha256;
  };

  cargoLock = {
    lockFile = builtins.fetchurl {
      url = "https://raw.githubusercontent.com/getcursor/cursor-agent/main/Cargo.lock";
      sha256 = lib.fakeSha256;
    };
  };

  nativeBuildInputs = [ pkg-config toolchain ];
  buildInputs = [ openssl ] ++ lib.optionals stdenv.isDarwin [
    # Darwin frameworks needed by the agent
    frameworks.ApplicationServices
    frameworks.CoreFoundation
    frameworks.Foundation
    frameworks.Security
    frameworks.SystemConfiguration
  ];

  # Enable strict warnings and errors
  RUSTFLAGS = "-D warnings";
  RUSTDOCFLAGS = "-D warnings";
  
  # Support pure builds
  CARGO_INCREMENTAL = "0";

  meta = with lib; {
    description = "Agent for Cursor editor's AI-assisted coding features";
    homepage = "https://github.com/cursor/cursor";
    license = licenses.mit;
    platforms = platforms.unix;
    maintainers = [];
  };
}
