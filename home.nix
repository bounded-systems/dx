{ lib, pkgs, ... }:

let
  quietEnv = {
    DIRENV_LOG_FORMAT = "";         # Quiet direnv
    NIX_SHELL_PRESERVE_PROMPT = "1";
    DEVSHELL_NO_MOTD = "1";         # Quiet devshell
    DEVSHELL_MOTD = "0";
    NIXPKGS_ALLOW_UNFREE = "1";
    RUSTC_WRAPPER = "${pkgs.sccache}/bin/sccache";
    CARGO_INCREMENTAL = "0";
  };
in
{
  home = {
    # Required basics
    username = "bobby";
    homeDirectory = "/Users/bobby";
    stateVersion = "24.05";
    
    # Disable nixpkgs version check (needed for version mismatch)
    enableNixpkgsReleaseCheck = false;

    # Global environment and quiet settings - AGGRESSIVE PATH HARDENING
    sessionVariables = quietEnv // {
      # Ultra-strict PATH: Only ~/.dx/bin:/bin (maximum determinism and security)
      PATH = lib.mkForce "$HOME/.dx/bin:/bin";
    };

    # Development toolchain aligned with Rails/Rust/AI + existing flakes
    # All CLI tools managed declaratively via nixpkgs for maximum determinism
    packages = with pkgs; [
      # Home Manager CLI
      home-manager
      
      # Core Unix utilities (ensure dirname and others are available early for Warp)
      coreutils         # dirname, ls, cat, etc.
      
      # DX CLI from flake (modern Rust version)
      # Note: We'll reference this differently since we can't easily import the flake here
      
      # Core CLI tools (migrated from Brewfile + existing)
      act               # GitHub Actions locally
      autoconf          # Configure script builder
      autossh           # SSH tunnel automation
      awscli2           # AWS CLI (prefer v2)
      bat               # Better cat
      curl
      dasel             # JSON/YAML/TOML query tool
      delta             # Git diff viewer
      difftastic        # AST-aware diff tool
      direnv            # Environment loader
      docker            # Container runtime client
      docker-compose    # Multi-container Docker
      entr              # File change watcher
      eza               # Better ls
      fd                # Better find
      file              # libmagic equivalent
      fzf               # Fuzzy finder
      gettext           # i18n library
      gh                # GitHub CLI
      git               # Version control
      git-extras        # Git utilities
      git-town          # Git workflow tool
      go                # Go language
      htop              # Process viewer
      jq                # JSON processor
      just              # Command runner
      libksba           # X.509 library
      postgresql        # PostgreSQL client library
      libyaml           # YAML parser
      llvm              # Compiler infrastructure
      nix-direnv        # Nix + direnv integration
      nodejs_22         # Node.js LTS
      nodePackages.pnpm # Fast Node package manager
      openjdk11         # Java 11 LTS
      pandoc            # Document converter
      pkg-config        # Package config tool
      plantuml          # UML diagram generator
      protobuf          # Protocol buffers
      ripgrep           # Fast grep
      # Rust toolchain managed by fenix flake (deterministic)
      cargo-nextest     # Fast Rust testing
      cargo-edit        # Cargo edit commands
      sccache           # Shared compilation cache
      semgrep           # Static analysis
      snyk              # Security scanner
      sqlite            # Lightweight database
      starship          # Fast prompt
      tree              # Directory tree viewer
      watchman          # File watching service
      wget
      yq                # YAML/JSON processor
      zlib              # Compression library
      zoxide            # Smart directory jumper
      zstd              # Fast compression
      
      # Language toolchains
      python311         # Python 3.11
      ruby_3_3          # Ruby 3.3
      
      # Container and build tools
      colima            # Docker Desktop alternative
      
      # Modern shells
      nushell           # Modern shell with structured data
    ];

    file = {
      # Justfile helpers for environment management
      ".config/just/dx.just" = {
        text = ''
          # Home Manager management
          hm-update:
              cd ~/dev/dotfiles && nix flake update && home-manager switch --flake .#bobby
          
          # Environment reporting
          env-report:
              @echo "== Nix-managed tools =="
              @command -v git && git --version
              @command -v node && node --version 
              @command -v rustc && rustc --version
              @echo
              @echo "== Homebrew tools =="
              @if command -v brew >/dev/null; then brew list --versions | head -n 5; fi
          
          # Homebrew coexistence
          brew-freeze:
              brew bundle dump --describe --force --file ~/.Brewfile
          
          brew-apply:
              brew bundle --file ~/.Brewfile
        '';
      };

      # PATH guard: provide a deterministic shim for gh inside ~/.dx/bin
      ".dx/bin/gh" = {
        text = ''
          #!/usr/bin/env bash
          exec ${pkgs.gh}/bin/gh "$@"
        '';
        executable = true;
      };
    };
  };
  
  # Silence Home Manager news banner
  news.display = "silent";

  nixpkgs.config.allowUnfree = true;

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
        core.editor = "cursor -w"; # Uses Cursor as editor; change to "code -w" if preferred
        url."ssh://git@github.com/".insteadOf = "https://github.com/";
        fetch.prune = true;
      };

      # Global excludes: Nix artifacts and user's Cursor/rgitignore preferences (not Nix source files)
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
        prompt = "enabled";
        editor = "cursor -w";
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
    
    # VS Code with declarative extension management
    vscode = {
      enable = true;
      package = pkgs.vscode;
      
      # Use new profiles-based configuration
      profiles.default = {
        # Declarative extensions from nixpkgs (deterministic)
        extensions = with pkgs.vscode-extensions; [
          # Basic extensions that are definitely available
          editorconfig.editorconfig
          vscodevim.vim
        ];
        
        # VS Code settings (optional - can be managed declaratively too)
        userSettings = {
          "files.autoSave" = "onFocusChange";
          "editor.formatOnSave" = true;
          "editor.tabSize" = 2;
          "workbench.colorTheme" = "Vitesse Dark";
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

  # dx will be installed to ~/.dx/bin/dx via dedicated Home Manager module
}
