# duh

Fixes your last command using any OpenAI-compatible API. For fish on Arch Linux.

## Install

```fish
sudo pacman -S --needed git rust base-devel   # skip "rust" if you use rustup
git clone https://github.com/bomzhik228cco/duh && cd duh
cargo install --path .
fish_add_path ~/.cargo/bin
mkdir -p ~/.config/fish/functions
duh init fish > ~/.config/fish/functions/duh.fish
```

Set your API key. Start the line with a **space** so fish keeps it out of history:

```fish
 set -Ux DUH_API_KEY sk-your-key-here
```

(`set -Ux` stores it in plain text in `~/.config/fish/fish_variables`.)

## Use

```fish
duh                  # fix the last command
duh -r               # run it again first, so the AI sees the real error
duh -a               # also analyse the directory, git state and project files
duh -a build this    # add a hint in plain words
duh -y               # skip the prompt (risky commands still ask)
```

Enter runs the fix, `n` or Ctrl+C cancels. Commands that look risky
(`sudo`, `rm`, redirects, force pushes and so on) default to **No**.
That check is a simple heuristic, so read the command before accepting it.

Inside tmux, `duh` reads the error from the screen, so `-r` isn't needed.

## Other providers

| Variable       | Default                     |
|----------------|-----------------------------|
| `DUH_BASE_URL` | `https://api.openai.com/v1` |
| `DUH_MODEL`    | `gpt-6-luna`                |
| `DUH_TIMEOUT`  | `90` (seconds) |
| `DUH_API_KEY`  | falls back to `OPENAI_API_KEY` on the default URL only |

Local Ollama, no key needed:

```fish
set -Ux DUH_BASE_URL http://localhost:11434/v1
set -Ux DUH_MODEL your-pulled-model
```

## What gets sent

- Always: OS name, current path, last command, exit status, your hint,
  similarly named programs if yours isn't installed.
- With `-r` or inside tmux: the command's error output.
- With `-a`: file names (two levels, plus the parent folder), git status,
  branches and remote names, and the start of files like `Cargo.toml`,
  `package.json`, `Makefile` and `PKGBUILD`. `.env` contents are never read.

## Uninstall

```fish
cargo uninstall duh
rm ~/.config/fish/functions/duh.fish
set -e DUH_API_KEY
```
