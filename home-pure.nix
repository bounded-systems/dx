{ lib, pkgs, ... }:

let
  # Pure environment variables (no unfree allowed)
  quietEnv = {
    DIRENV_LOG_FORMAT = "";         # Quiet direnv
    NIX_SHELL_PRESERVE_PROMPT = "1";
    DEVSHELL_NO_MOTD = "1";         # Quiet devshell
    DEVSHELL_MOTD = "0";
    # No NIXPKGS_ALLOW_UNFREE - pure mode
    CARGO_INCREMENTAL = "0";
  };
in
{
  home = {
    # Required basics
    username = "bobby";
    homeDirectory = "/Users/bobby";
    stateVersion = "24.05";
    
    # Disable nixpkgs version check
    enableNixpkgsReleaseCheck = false;

    # Global environment and quiet settings (pure)
    sessionVariables = quietEnv // {
      # Ensure PATH is set early for Warp compatibility, with ~/.local/bin first
      PATH = "$HOME/.local/bin:$HOME/.nix-profile/bin:/nix/var/nix/profiles/default/bin:/run/current-system/sw/bin:$PATH";
    };

    # Pure development toolchain (only free/open-source packages)
    # All CLI tools managed declaratively via nixpkgs for maximum determinism
    packages = with pkgs; [
      # Home Manager CLI
      home-manager
      
      # Core Unix utilities (ensure dirname and others are available early for Warp)
      coreutils         # dirname, ls, cat, etc.
      
      # AI tooling
      cursor-agent      # Cursor editor integration
      
      # Core CLI tools (free packages only)
      act               # GitHub Actions locally
      autoconf          # Configure script builder
      autossh           # SSH tunnel automation
      bat               # Better cat
      curl
      dasel             # JSON/YAML/TOML query tool
      delta             # Git diff viewer
      difftastic        # AST-aware diff tool
      direnv            # Environment loader
      entr              # File change watcher
      eza               # Better ls
      fd                # Better find
      file              # libmagic equivalent
      fzf               # Fuzzy finder
      gettext           # i18n library
      gh                # GitHub CLI
      git               # Version control
      git-extras        # Git utilities
      htop              # Process viewer
      jq                # JSON processor
      just              # Command runner
      libksba           # X.509 library
      postgresql        # PostgreSQL client library (free)
      libyaml           # YAML parser
      llvm              # Compiler infrastructure
      nix-direnv        # Nix + direnv integration
      nodejs_22         # Node.js LTS
      openjdk11         # Java 11 LTS (free)
      pandoc            # Document converter
      pkg-config        # Package config tool
      plantuml          # UML diagram generator
      protobuf          # Protocol buffers
      ripgrep           # Fast grep
      # Rust toolchain managed by fenix flake (deterministic)
      cargo-nextest     # Fast Rust testing
      cargo-edit        # Cargo edit commands
      sqlite            # Lightweight database
      starship          # Fast prompt
      tree              # Directory tree viewer
      watchman          # File watching service
      wget
      yq                # YAML/JSON processor
      zlib              # Compression library
      zoxide            # Smart directory jumper
      zstd              # Fast compression
      
      # Language toolchains (free)
      python311         # Python 3.11
      ruby_3_3          # Ruby 3.3
      go                # Go language
      
      # Modern shells (free)
      nushell           # Modern shell with structured data
    ];

    file = {
      # Create local bin directory
      ".local/bin/.keep".text = "";
      
      # Justfile helpers for pure environment management
      ".config/just/dx-pure.just" = {
        text = ''
          # Pure Home Manager management
          hm-pure-update:
              cd ~/dev/dotfiles && nix flake update && home-manager switch --flake .#bobby-pure

          # Pure environment reporting
          env-pure-report:
              @echo "== Pure Nix-managed tools =="
              @command -v git && git --version
              @command -v node && node --version 
              @command -v rustc && rustc --version
              @echo
              @echo "== Environment mode: PURE =="
              @echo "No unfree packages allowed"
              @echo "System integration minimized"
        '';
      };
    };
  };
  
  # Silence Home Manager news banner
  news.display = "silent";

  # Pure mode: no unfree packages
  nixpkgs.config.allowUnfree = false;

  # Cursor agent overlay
  nixpkgs.overlays = [
    (final: _prev: {
      cursor-agent = final.rustPlatform.buildRustPackage rec {
        pname = "cursor-agent";
        version = "0.1.0";

        src = final.fetchFromGitHub {
          owner = "getcursor";
          repo = "cursor-agent";
          rev = "main";
          sha256 = "sha256-AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA=";
        };

        cargoLock = {
          lockFile = final.fetchurl {
            url = "https://raw.githubusercontent.com/getcursor/cursor-agent/main/Cargo.lock";
            sha256 = "sha256-AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA=";
          };
        };

        buildInputs = with final; [
          openssl
          pkg-config
        ] ++ lib.optionals stdenv.isDarwin [
          darwin.apple_sdk.frameworks.Security
          darwin.apple_sdk.frameworks.SystemConfiguration
        ];

        meta = with final.lib; {
          description = "Cursor editor agent for AI-assisted coding";
          homepage = "https://github.com/getcursor/cursor-agent";
          license = licenses.mit;
          platforms = platforms.unix;
          mainProgram = "cursor-agent";
        };
      };
    })
  ];

  programs = {
    # Git configuration (managed by Home Manager)
    git = {
      enable = true;
      userName = "Robert DeLanghe";
      userEmail = "1240090+bdelanghe@users.noreply.github.com";

      aliases = {
        co = "checkout";
        cob = "checkout -b";
        br = "branch -vv";
        st = "status -sb";
        s = "status -sb";
        ci = "commit -v";
        amend = "commit --amend --no-edit";
        fixup = "commit --fixup";
        rbi = "rebase -i --autosquash";
        rs = "restore --staged";
        unstage = "restore --staged";
        last = "log -1 HEAD --stat";
        l = "log --oneline --graph --decorate --date=relative -n 30";
        lg = "log --color --graph --pretty=format:'%C(yellow)%h%Creset %Cgreen%ad%Creset %Cblue%an%Creset %C(auto)%d%Creset %s' --abbrev-commit --date=relative";
        pl = "pull --rebase --autostash";
        ps = "push -u";
        psf = "push --force-with-lease";
        tags = "tag -l";
      };

      extraConfig = {
        init.defaultBranch = "main";
        pull.rebase = true;
        rebase.autosquash = true;
        push.autoSetupRemote = true;
        merge.ff = "only";
        merge.conflictStyle = "zdiff3";
        color.ui = "auto";
        core.pager = "delta";
        core.editor = "code -w"; # Use VS Code as editor
        url."ssh://git@github.com/".insteadOf = "https://github.com/";
        fetch.prune = true;
      };

      # Global excludes: Nix artifacts and user's Cursor/rgitignore preferences
      ignores = [
        # Nix/direnv artifacts
        ".direnv"
        ".devenv"
        "result"
        "result-*"
        "nix-result"
        "nix-result-*"
        ".#*"
        # Cursor and rgitignore preferences
        ".cursor/"
        ".cursorignore"
        ".rgitignore"
      ];
    };

    gh = {
      enable = true;
      settings = {
        git_protocol = "ssh";
      };
    };

    # Quiet direnv with nix-direnv integration (no zsh integration)
    direnv = {
      enable = true;
      enableZshIntegration = false;  # dx manages integration
      nix-direnv.enable = true;
      stdlib = ''
        export DIRENV_LOG_FORMAT=
        export DIRENV_WARN_TIMEOUT=0
        
        # Custom log function that suppresses all output
        log_status() {
          return 0
        }
        log_error() {
          return 0
        }
      '';
    };
    
    # Single-boss: HM does not manage runtime zsh, dx-bootstrap module handles it
    zsh.enable = false;

    # Quality-of-life programs with enhanced configuration (no zsh integration)
    fzf = {
      enable = true;
      enableZshIntegration = false;  # dx manages integration
    };
    zoxide = {
      enable = true;
      enableZshIntegration = false;  # dx manages integration
    };
    
    # Bat with custom themes and better syntax highlighting
    bat = {
      enable = true;
      config = {
        theme = "TwoDark";
        italic-text = "always";
        decorations = "always";
        color = "always";
        pager = "less -FR";
        map-syntax = [
          "*.jenkinsfile:Groovy"
          "*.props:Java Properties"
          "flake.lock:JSON"
          "*.justfile:Makefile"
          "Justfile:Makefile"
        ];
      };
    };
    
    # VS Code with minimal configuration (free packages only)
    vscode = {
      enable = true;
      # Use system VS Code installation for pure mode to avoid unfree package issues
      package = null;
      
      # Use new profiles-based configuration
      profiles.default = {
        # Minimal extensions (only those available as free packages)
        extensions = with pkgs.vscode-extensions; [
          # Basic extensions that are definitely free
          editorconfig.editorconfig
          # Skip vscodevim.vim as it might not be available in all nixpkgs versions
        ];
        
        # VS Code settings (optional - can be managed declaratively too)
        userSettings = {
          "files.autoSave" = "onFocusChange";
          "editor.formatOnSave" = true;
          "editor.tabSize" = 2;
          "workbench.colorTheme" = "Default Dark+";
          "editor.fontFamily" = "'JetBrains Mono', 'Fira Code', Consolas, 'Courier New', monospace";
          "terminal.integrated.shell.osx" = "/bin/zsh";
          "git.enableSmartCommit" = true;
          "git.confirmSync" = false;
          "extensions.autoUpdate" = false;  # Managed by Nix
        };
      };
    };
    
    # Starship prompt (fast and minimal, no zsh integration)
    starship = {
      enable = true;
      enableZshIntegration = false;  # dx manages integration
      settings = {
        format = "$directory$git_branch$git_status$nix_shell$character";
        character = {
          success_symbol = "[➜](bold green)";
          error_symbol = "[➜](bold red)";
        };
        directory = {
          truncation_length = 3;
          style = "bold cyan";
        };
        git_branch = {
          style = "bold purple";
        };
        nix_shell = {
          symbol = "❄️ ";
          style = "bold blue";
        };
      };
    };
  };

  # Enable XDG Base Directory support
  xdg.enable = true;
  
  # Hard-disable KDE Connect (prevents plasma5Packages.kdeconnect-kde lookup on macOS)
  services.kdeconnect.enable = lib.mkForce false;
}
