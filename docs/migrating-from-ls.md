# Migrating from `ls` to eka

Eka takes the same options as GNU `ls` and prints the same bytes, so most
people only need an alias. This page covers the alias, what you gain, the few
places where the output differs, and how to go back.

## 1. Try it first

```bash
eka -l
eka -lah --time-style=long-iso
```

Nothing is installed besides the `eka` command, so you can run it beside `ls`
for as long as you like.

## 2. Make it your `ls`

```bash
# bash or zsh: ~/.bashrc, ~/.zshrc
alias ls=eka

# fish: ~/.config/fish/config.fish
alias ls=eka
```

An alias only affects your interactive shell. Scripts keep calling the real
`ls`, which is what you want: do not put `eka` in `/usr/bin/ls` or earlier in
`PATH` for scripts unless you have run your own tests.

Keep the options you already use as aliases of `eka`:

```bash
alias ll='eka -l'
alias la='eka -la'
alias l='eka -CF'
```

## 3. What you can leave as it is

- Every option of `ls` that people use, with the same short and long forms,
  and the rule that **the last option wins** (`-1C` is columns, `-C1` is one
  per line).
- `LS_COLORS`, `LSCOLORS`, `CLICOLOR`, `CLICOLOR_FORCE`, `NO_COLOR`,
  `QUOTING_STYLE`, `TIME_STYLE`, `COLUMNS` and `TABSIZE`.
- The exit status (0, 1 for a minor problem, 2 for a serious one) and the
  messages on standard error.
- The output on a pipe: one name per line, no color, no quotes unless asked.

## 4. What is different

- **Color.** On a terminal eka colors names with its own palette when
  `LS_COLORS` and `LSCOLORS` are not set. To get the colors of your system
  `ls`, set `LS_COLORS` (or `LSCOLORS` on macOS), or use `--color=never`.
- **Sort order outside the `C` locale** is an approximation of the one that
  `strcoll` gives; it matches on Latin-script names, and other scripts sort
  by code point. `LC_ALL=C eka` sorts by bytes, like `LC_ALL=C ls`.
- **Month names** are always the English ones of the `C` locale.
- **macOS:** `-l` prints `@` for extended attributes as the system `ls` does,
  but not `+` for an ACL. `-Z` prints `?`, as GNU `ls` does without SELinux.
- **Not implemented:** `--dired` and `-D` (Emacs only), the `c-maybe` quoting
  style.

The whole list is in the README under
[Known differences from GNU `ls`](../README.md#known-differences-from-gnu-ls).

## 5. Check your own scripts

If a script calls `eka` instead of `ls`, compare the two on the real data:

```bash
diff <(LC_ALL=C ls -la --time-style=long-iso DIR) \
     <(LC_ALL=C eka -la --time-style=long-iso DIR)
```

and report any difference you did not expect at
<https://github.com/alexlm78/eka/issues>, with both outputs. A difference
from GNU `ls` is a bug unless the README lists it.

## 6. Going back

Delete the alias, or run the real command for one line with `\ls` or
`command ls`.
