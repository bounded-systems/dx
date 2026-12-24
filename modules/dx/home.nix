{ config, lib, pkgs, dx ? null, ... }:

let
  homeDir = config.home.homeDirectory;
  dxBinDir = "${homeDir}/.dx/bin";
  
  # 1Password SSH agent socket (use the existing t/ path)
  sshAgentSock = "${homeDir}/Library/Group Containers/2BUA8C4S2C.com.1password/t/agent.sock";
  
  # GitHub SSH signing key from 1Password (SHA256:i0DbDAYzvnQW7yC9J43Wd/AJnCu0b8oeg4zGgUTiEp8)
  githubSigningKey = "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIFg8BuJEdvi25G0YsNSv7ixLTOhazoJ4M4sNB1YY7pBL github_signing_key";
in
{
  imports = [ ./packages.nix ];
  
  # PATH guard is now configurable - off by default
  options.dx.path.guard = {
    enable = lib.mkOption {
      type = lib.types.bool;
      default = false;
      description = "Enable strict PATH guard (limits PATH to ~/.dx/bin:/bin:/sbin)";
    };
  };

  config = {
    home = {
      # PATH guard configuration and SSH agent
      sessionVariables = lib.mkMerge [
        {
          SSH_AUTH_SOCK = sshAgentSock;
        }
        (lib.mkIf config.dx.path.guard.enable {
          PATH = lib.mkForce "${dxBinDir}:/bin:/sbin";
        })
      ];

      file = {
        # Ensure ~/.dx/bin directory exists
        ".dx/bin/.keep".text = "";

        # Install dx binary (if provided as input, otherwise comment notes it should be installed separately)
        ".dx/bin/dx" = lib.mkIf (dx != null) {
          source = "${dx}/bin/dx";
          executable = true;
        };

        # Optional: Install additional dx tools to ~/.dx/bin
        # Install nix binary (initially from nixpkgs, can be overridden later)
        ".dx/bin/nix" = {
          source = "${pkgs.nixVersions.stable}/bin/nix";
          executable = true;
        };

        # Install essential system tools that dx needs
        ".dx/bin/uname" = {
          source = "${pkgs.coreutils}/bin/uname";
          executable = true;
        };
        
        ".dx/bin/dirname" = {
          source = "${pkgs.coreutils}/bin/dirname";
          executable = true;
        };
        
        ".dx/bin/basename" = {
          source = "${pkgs.coreutils}/bin/basename";
          executable = true;
        };
        
        ".dx/bin/mkdir" = {
          source = "${pkgs.coreutils}/bin/mkdir";
          executable = true;
        };
        
        ".dx/bin/chmod" = {
          source = "${pkgs.coreutils}/bin/chmod";
          executable = true;
        };
        
        ".dx/bin/touch" = {
          source = "${pkgs.coreutils}/bin/touch";
          executable = true;
        };
        
        ".dx/bin/gh" = {
          text = ''
            #!/usr/bin/env bash
            exec ${pkgs.gh}/bin/gh "$@"
          '';
          executable = true;
        };

        # PATH guard: provide a deterministic shim for op-ssh-sign inside ~/.dx/bin
        ".dx/bin/op-ssh-sign" = {
          text = ''
            #!/bin/sh
            exec /Applications/1Password.app/Contents/MacOS/op-ssh-sign "$@"
          '';
          executable = true;
        };

        # Allowed signers file for local verification  
        ".ssh/allowed_signers" = {
          text = ''
            1240090+bdelanghe@users.noreply.github.com ${githubSigningKey}
          '';
        };

        # Create dx configuration directory
        ".dx/config/.keep".text = "";
        
        # Create dx cache directory  
        ".dx/cache/.keep".text = "";
        
        # Create dx backup directory
        ".dx/bak/.keep".text = "";

        # Determinism metadata
        ".dx/install-provenance.json" = {
          text = builtins.toJSON {
            installed_at = "1970-01-01T00:00:00Z";  # Reproducible timestamp
            method = "home-manager";
            path_policy = "${dxBinDir}:/bin:/sbin";
            dx_version = "0.1.0";
            nixpkgs_version = "24.05";
          };
        };
      };
    };

    programs = {
      # Provide GitHub CLI via Home Manager and a PATH-safe shim
      gh = {
        enable = true;
        settings = {
          git_protocol = "ssh";
        };
      };

      # Quiet shell configuration - minimal zsh setup
      zsh = {
        enable = true;
        enableCompletion = false;  # dx manages completions
        autosuggestion.enable = false;  # keep minimal
        syntaxHighlighting.enable = false;  # keep minimal
        
        # Minimal zsh configuration with PATH enforcement
        initContent = ''
          # Ensure 1Password SSH agent is available
          export SSH_AUTH_SOCK="${sshAgentSock}"
          
          # PATH guard - only enforce if enabled
          ${lib.optionalString config.dx.path.guard.enable ''export PATH="${dxBinDir}:/bin:/sbin"''}
          
          # Quiet environment
          export DIRENV_LOG_FORMAT=""
          export DIRENV_WARN_TIMEOUT="0"
          export DEVSHELL_NO_MOTD="1"
          export DEVSHELL_MOTD="0"
          
          # dx completions (if available)
          if command -v dx >/dev/null 2>&1; then
            eval "$(dx completions zsh 2>/dev/null || true)"
          fi
        '';
      };

      # Quiet direnv integration
      direnv = {
        enable = true;
        nix-direnv.enable = true;
        stdlib = ''
          export DIRENV_LOG_FORMAT=""
          export DIRENV_WARN_TIMEOUT="0"
          
          # Suppress all direnv output
          log_status() { return 0; }
          log_error() { return 0; }
        '';
      };

      # Git configuration with 1Password SSH signing
      git = {
        enable = true;
        userName = "Robert DeLanghe";
        userEmail = "1240090+bdelanghe@users.noreply.github.com";
        
        # SSH signing configuration
        signing = {
          key = githubSigningKey;
          signByDefault = true;
        };
        
        extraConfig = {
          init.defaultBranch = "main";
          push.autoSetupRemote = true;
          pull.rebase = true;
          rebase.autosquash = true;
          merge.ff = "only";
          merge.conflictStyle = "zdiff3";
          color.ui = "auto";
          core = {
            pager = "delta";
            editor = "cursor -w";
            untrackedCache = true;  # Enable for performance on macOS
          };
          url."ssh://git@github.com/".insteadOf = "https://github.com/";
          fetch.prune = true;
          # 1Password SSH signing configuration
          gpg = {
            format = "ssh";
            ssh.program = "op-ssh-sign";  # Use 1Password for SSH signing
            ssh.allowedSignersFile = "${homeDir}/.ssh/allowed_signers";
          };
          commit.gpgSign = true;
          tag.gpgSign = true;
          log.showSignature = true;
        };
        
        # Git aliases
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
        
        # Global gitignore (replaces ~/.gitignore_global)
        ignores = [
          # ===== Warp Terminal =====
          # Ignore Warp files except for specific project WARP.md files
          ".warp/**"
          ".warp/"
          ".warpindexingignore"
          # Note: WARP.md is NOT globally ignored - each repo can decide
          
          # ===== Universal Build Artifacts =====
          "target/"
          "node_modules/"
          "dist/"
          "coverage/"
          "spec/tmp/"
          "test/tmp/"
          "**/tmp/capybara/"
          ".yardoc/"
          "pkg/"
          
          # OS and Editor artifacts
          ".DS_Store"
          "*.swp"
          "*.swo"
          "*~"
          ".vscode/settings.json"
          
          # Common development artifacts
          "*.orig"
          "*.rej"
          ".ackrc"
          
          # Editor directories and config files
          ".cursor/"
          ".cursorignore"
          ".rgignore"
          ".gitattributes"
          
          # Ignore devtools directories
          "devtools/"
          ".devtools/"
          
          # Ignore justfiles (user preference)
          "devtools/justfile"
          "justfile"
          
          # Semgrep temporary files
          "semgrep-results.json"
          
          # ===== Nix and direnv (global ignore per user preference) =====
          "**/flake.nix"
          "**/flake.lock"
          "**/default.nix"
          "**/shell.nix"
          "**/nix/"
          "**/.nix/"
          "**/result"
          "**/result-*"
          ".direnv/"
          ".envrc.local"
          ".envrc.secrets"
          ".envrc.private"
          ".nix-channels"
          ".nix-profile"
          ".nix-defexpr/"
          ".nixos/"
          # devtools local Nix artifacts
          "devtools/flake.nix"
          "devtools/flake.lock"
          "devtools/result"
          "devtools/.direnv/"
          # Cursor and ripgrep (user preference)
          ".rgitignore"
          "rgitignore"
          ".zshrc.local"
          ".dx/comments/"
        ];
      };

      # SSH configuration for 1Password integration
      ssh = {
        enable = true;
        package = pkgs.openssh;
        enableDefaultConfig = false;  # Disable to remove warning

        # Configure hosts with proper blocks
        matchBlocks = {
          "github.com" = {
            user = "git";
            identitiesOnly = false;
          };
          
          "*" = {
            identityAgent = "\"${sshAgentSock}\"";
            forwardAgent = false;
            serverAliveInterval = 0;
            serverAliveCountMax = 3;
            compression = false;
            addKeysToAgent = "no";
            hashKnownHosts = false;
            userKnownHostsFile = "~/.ssh/known_hosts";
            controlMaster = "no";
            controlPath = "~/.ssh/master-%r@%n:%p";
            controlPersist = "no";
            extraOptions = {
              LogLevel = "QUIET";
            };
          };
        };
      };
    };
  };
}
