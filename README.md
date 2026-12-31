# dx

A development command line tool, written in Rust.

## Install

With flakes-enabled Nix:

```sh
nix profile install "github:bounded-systems/dx#dx"
dx --version
```

This installs the `dx` binary and nothing else.

## Commands

| Command | Other names | Example |
|---|---|---|
| `dx config` | | `dx config get devshell.auto_activate` |
| `dx check` | `chk`, `verify` | `dx check host --json` |
| `dx build` | | `dx build host --router-index` |
| `dx run` | `exec` | `dx run tool cargo test` |
| `dx devshell` | | `dx devshell --help` |
| `dx doctor` | | `dx doctor --help` |
| `dx flake` | | `dx flake --help` |

`dx <command> --help` lists the options.

`dx run shell` refuses to start while you have uncommitted or untracked changes. With `--wip` it stashes them first and prints the line that brings them back.

## Optional environment scripts

The repository also has scripts that change your shell setup. They are not needed for `dx`. `setup.sh` replaces `ZDOTDIR` and narrows `PATH`, so read [SETUP-GUIDE.md](SETUP-GUIDE.md) before you run any of them.

## Licence

[MIT](./LICENSE)
