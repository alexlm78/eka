# Eka - Modern `ls` Replacement

Eka is a drop-in replacement for the GNU/POSIX `ls` command, written in Rust. It aims to match `ls` in flags and output while improving memory use, speed and safety, and it adds color by default on terminals.

> **Status:** before 1.0. The options and the output follow GNU `ls`; what differs is listed, in three groups, under [Known differences](#known-differences-from-gnu-ls). Names outside the `C` locale sort by an approximation of GNU collation. See the [CHANGELOG](CHANGELOG.md).

## Features

- **GNU-compatible flags and output**: `-1 -C -x -m -w -a -A -B -d -F -p -h -i -s -k -l -n -g -o -G -L -H -P -R -r -S -t -u -c -v -X -U -I --hide --group-directories-first --sort --time --time-style --full-time --block-size --color --hyperlink --author -Z --zero -N -b -Q -q --show-control-chars --quoting-style`
- **Columns**: multi-column output on terminals (`-C`, `-x`, `-m`, `-w`), one entry per line when piped
- **Real owner and group names**, cached per run, with numeric fallback
- **Correct long format**: no header row, columns sized to fit, `total` in 1 KiB blocks, `Mon DD HH:MM` for recent files and `Mon DD  YYYY` for older ones
- **Faithful file model**: symlinks are not followed unless asked (`-L`, `-H`), broken links are listed, and fifo, socket and device files show the right type and setuid/setgid/sticky bits
- **Safe output**: on a terminal, names are quoted so that control characters, escape sequences and bidirectional overrides cannot alter what you see; names that are not valid UTF-8 are preserved (see [Safe output](#safe-output))
- **Color**: automatic on terminals, honors `NO_COLOR`, `CLICOLOR_FORCE`, `LS_COLORS` and `LSCOLORS`
- **Buffered output**: one locked, buffered write path; a closed pipe (`eka | head`) exits quietly
- **Unix only**: macOS and Linux

## Installation

### Homebrew

```bash
brew tap alexlm78/tap
brew install eka-ls
```

The formula installs the `eka` command, its man page and the completions for bash, zsh and fish.

### Cargo

```bash
cargo install eka-ls
```

The crate is called `eka-ls` because `eka` is taken on crates.io; the command it installs is `eka`.

### Linux packages

Each release carries a static (musl) build and `.deb` and `.rpm` packages for x86-64 and ARM64. They install the `eka` command, the man page and the completions:

```bash
sudo dpkg -i eka-ls_VERSION-1_amd64.deb      # Debian, Ubuntu
sudo rpm -i eka-ls-VERSION-1.x86_64.rpm      # Fedora, RHEL, openSUSE
```

On Arch Linux, build the `eka-ls` package from the AUR (`paru -S eka-ls`, or clone `https://aur.archlinux.org/eka-ls.git` and run `makepkg -si`).

### From a release

Download the archive for your system from the [releases page](https://github.com/alexlm78/eka/releases) (macOS and Linux, x86-64 and ARM64; the `-musl` archives are static), check it against `SHA256SUMS`, and unpack it. Each archive holds the `eka` binary, the man page, the shell completions (`completions/`), the README, the license and the changelog:

```bash
tar -xzf eka-0.3.0-aarch64-apple-darwin.tar.gz
install -m 755 eka-0.3.0-aarch64-apple-darwin/eka /usr/local/bin/eka
install -m 644 eka-0.3.0-aarch64-apple-darwin/eka.1 /usr/local/share/man/man1/eka.1
```

The completions come with releases after 0.3.0; see [Shell completions](#shell-completions) to install them.

Release archives carry a build-provenance attestation; verify one with `gh attestation verify FILE --repo alexlm78/eka`.

### From Source

```bash
git clone https://github.com/alexlm78/eka.git
cd eka

# Build
cargo build --release

# Install the binary (optional)
cargo install --path .

# Or install straight from GitHub, without cloning
cargo install --git https://github.com/alexlm78/eka   # installs eka-ls

# Install the man page (optional)
./install-manpage.sh
```

### Shell completions

`eka --completions SHELL` prints the completion script for `bash`, `zsh`, `fish`, `elvish` or `powershell`. The scripts for the first three are also in `completions/`.

```bash
# bash (add to ~/.bashrc, or copy to a bash-completion directory)
source <(eka --completions bash)

# zsh: put the script in a directory of $fpath, then run compinit
eka --completions zsh > "${fpath[1]}/_eka"

# fish
eka --completions fish > ~/.config/fish/completions/eka.fish
```

After changing the command-line options, run `scripts/gen-completions.sh` to refresh `completions/`; `cargo test` fails when they are out of date.

## Usage

```bash
eka                  # list the current directory
eka -l               # long format
eka -lh              # long format, human-readable sizes
eka -la              # include hidden files, plus . and ..
eka -lA              # include hidden files, without . and ..
eka -lSr             # smallest files first
eka -lt              # newest first
eka -R src/          # recurse into subdirectories
eka -d */            # list the directories themselves
eka -F               # append / * @ | = indicators
eka --color=always | less -R
```

When several paths are given, files are listed first, then each directory under its own `path:` heading, as `ls` does.

### Options

| Flag | Description |
|------|-------------|
| `-1` | One entry per line (default when output is not a terminal) |
| `-C` | List entries in columns, sorted down (default on a terminal) |
| `-x` | List entries in rows instead of columns |
| `-m` | Comma separated list, wrapped to the width |
| `-T`, `--tabsize=COLS` | Pad columns with tabs at every `COLS` (default 8); `0` pads with spaces only. No tabs are used with `-w 0` |
| `-w`, `--width=COLS` | Set the output width; `0` means no limit. Default: `$COLUMNS`, then the terminal, then 80 |
| `-l` | Long listing format |
| `-n`, `--numeric-uid-gid` | Like `-l`, with numeric user and group IDs |
| `-g` | Like `-l`, without the owner |
| `-o` | Like `-l`, without the group |
| `-G`, `--no-group` | With `-l`, do not print the group |
| `-f` | Do not sort and list all entries (same as `-aU`) |
| `--format=WORD` | `across` or `horizontal` (`-x`), `commas` (`-m`), `long` or `verbose` (`-l`), `single-column` (`-1`), `vertical` (`-C`). |
| `-a`, `--all` | Do not ignore entries starting with `.`; also show `.` and `..` |
| `-A`, `--almost-all` | Like `-a`, without `.` and `..` |
| `-d`, `--directory` | List directories themselves, not their contents |
| `-h`, `--human-readable` | With `-l`, print sizes as `1.5K`, `234M`, `2.0G` (rounded up) |
| `--si` | Like `-h`, but with powers of 1000 (`1.5k`, `234M`) |
| `-F`, `--classify[=WHEN]` | Append an indicator (`/` directory, `*` executable, `@` symlink, `\|` fifo, `=` socket) |
| `--file-type` | Like `-F`, without `*` |
| `-i`, `--inode` | Print the inode number of each entry |
| `-s`, `--size` | Print the allocated size of each entry in blocks (1 KiB by default); also prints `total` |
| `-k`, `--kibibytes` | Use 1024-byte blocks (the default) |
| `--block-size=SIZE` | Scale sizes by `SIZE`: `K M G T P E` and `KiB MiB ...` are powers of 1024, `KB MB GB ...` powers of 1000. A bare unit (`K`) means one of it and sizes then print with its suffix (`16K`); with a number in front (`1K`, `2K`, `1024`) they do not. `-h` overrides it |
| `-p`, `--indicator-style=STYLE` | `none`, `slash` (`-p`: append `/` to directories), `file-type` or `classify` (`-F`) |
| `-R`, `--recursive` | List subdirectories recursively (symlinked directories are not followed) |
| `-S` | Sort by size, largest first |
| `-t` | Sort by time, newest first |
| `-u` | Use access time. With `-lt` sort by it and show it; with `-l` show it and sort by name; otherwise sort by it |
| `-c` | Use status-change (ctime) time. Same rules as `-u` |
| `-v` | Natural sort of version numbers (`file2` before `file10`) |
| `-X` | Sort by extension, then name |
| `-U` | Do not sort; list in directory order |
| `-r`, `--reverse` | Reverse the sort order |
| `--sort=WORD` | `name` (default), `none`, `size`, `time`, `version`, `extension`, `width` (the printed width of the name, with its quotes, narrowest first) |
| `--group-directories-first` | List directories (and symlinks to directories) before other entries, whatever the sort or `-r` |
| `-I`, `--ignore=PATTERN` | Do not list entries matching the shell `PATTERN`; repeatable, applies even with `-a` |
| `--hide=PATTERN` | Like `-I`, but `-a` and `-A` override it |
| `-B`, `--ignore-backups` | Do not list entries ending with `~` |
| `-L`, `--dereference` | Show information for the file a symlink points to. A link that cannot be followed is reported, exit status 1 (2 for an operand, which is not listed), and stays in the listing with `?` in the long format |
| `-H`, `--dereference-command-line` | Follow symlinks named on the command line |
| `--dereference-command-line-symlink-to-dir` | Follow a symlink named on the command line only when it points to a directory, even with `-l`, `-d` or `-F` |
| `-P` | Never follow symlinks (default); overrides `-H` and `-L` |
| `--time=WORD` | Show and sort by `atime` (`access`, `use`), `ctime` (`status`) `mtime` (`modification`) or `birth` (`creation`; prints `?` when the filesystem does not record it) |
| `--time-style=STYLE` | `full-iso`, `long-iso`, `iso`, `locale` or `+FORMAT` (a `strftime` format; if it contains a newline, the part before it is used for older files and the part after it for recent ones). `$TIME_STYLE` is the default |
| `--full-time` | Like `-l --time-style=full-iso` |
| `-N`, `--literal` | Print names as they are |
| `-b`, `--escape` | Print C-style backslash escapes for unusual characters |
| `-Q`, `--quote-name` | Enclose names in double quotes, with C escapes |
| `-q`, `--hide-control-chars` | Print `?` instead of unprintable characters |
| `--show-control-chars` | Print unprintable characters as they are (the default when output is not a terminal) |
| `--quoting-style=WORD` | `literal`, `shell`, `shell-always`, `shell-escape`, `shell-escape-always`, `c`, `c-maybe`, `escape`, `locale` or `clocale` |
| `--color[=WHEN]` | `always`, `auto` (default) or `never`; plain `--color` means `always` |
| `--hyperlink[=WHEN]` | Make each name an OSC 8 hyperlink to its file (`file://HOST/PATH`, symlinks resolved). `WHEN` is `always` (`yes`, `force`), `auto` (`tty`, `if-tty`) or `never` (`no`, `none`); plain `--hyperlink` means `always` |
| `-Z`, `--context` | Print the security context of each file before its name (before the size in `-l`); on Linux it is the SELinux context, otherwise `?` |
| `--author` | With `-l`, print the author of each file after the group (on Linux and macOS it is the owner) |
| `--zero` | End each line with a NUL instead of a newline, list one name per line, print names as they are and show control characters (`-N`, `--show-control-chars`); a later format or quoting option wins |
| `--help` | Print help |
| `--completions=SHELL` | Print the completion script for `bash`, `zsh`, `fish`, `elvish` or `powershell` and exit |
| `-V`, `--version` | Print the version |

Names are sorted bytewise in the `C` locale (`LC_ALL=C`). In any other locale (`LC_ALL`, `LC_COLLATE` or `LANG`, in that order) they sort ignoring case and accents, with punctuation before digits before letters, as GNU `ls` does in a UTF-8 locale. Ties in size and time fall back to the name, and directories are not grouped first unless `--group-directories-first` is given. When options compete for the same setting the last one wins, as in GNU `ls` (`-S -t` sorts by time, `-t -S` by size; `-F -p` appends only `/`). This holds for the sort options, the format options (`-1 -C -x -m -l --format`, except that `-1` does not undo `-l`), `-F -p --file-type --indicator-style`, `-a -A -f`, `-L -H -P`, `-h --si --block-size`, `-c -u --time`, and the quoting options. Repeating an option is allowed.

Patterns for `-I` and `--hide` support `*`, `?`, `[abc]`, `[a-z]`, `[!abc]` and `\` escapes, are matched against the whole name (a leading dot is not special) and never apply to paths named on the command line.

### Extensions

Eka has three things that GNU `ls` does not. They are part of the interface and will stay.

| Option | Meaning |
|--------|---------|
| `-P` | Never follow symbolic links (the default; overrides `-H`, `-L` and `--dereference-command-line-symlink-to-dir`). It comes from the BSD `ls` |
| `--completions SHELL` | Print the completion script for `bash`, `zsh`, `fish`, `elvish` or `powershell` |
| `-V` | The same as `--version` |

Long options may be shortened to any prefix that fits one option, as in GNU `ls`; a prefix that fits several is refused with the list of them.

### Exit status

| Code | Meaning |
|------|---------|
| 0 | Success |
| 1 | Minor problem, such as an unreadable entry inside a listed directory |
| 2 | Serious problem, such as a path on the command line that cannot be accessed, or an option that does not exist or lacks its argument |

A bad word for an option with a list of choices (`--sort=bad`) exits with 1 after listing the valid words, as GNU `ls` does. The messages of the command line match GNU's.

## Safe output

File names are arbitrary bytes, and a name such as `evil\x1b[2J` or `report\u202etxt.exe` can clear the screen, change the window title or disguise a file type when it is printed raw. Eka follows GNU `ls` here:

- **On a terminal** the default quoting style is `shell-escape`: a name that the shell would need quoted is wrapped in single quotes, and unprintable characters appear as `$'\033'`-style escapes, so every name can be copied back into a shell. Unquoted names get one leading space when others are quoted, so the names line up.
- **When output is not a terminal** (a pipe or a file) names are written as they are, because the output is data for another program. Use `-b`, `-Q`, `-q` or `--quoting-style` to escape them anyway, or set `QUOTING_STYLE` in the environment.
- A newline in a name is always shown as `?` when names are printed as they are (`-N`, `literal`, `shell`), so one entry cannot span two lines.
- **Unprintable** means control characters (C0, DEL, C1), the bidirectional overrides and isolates (U+202A-202E, U+2066-2069, U+200E, U+200F, U+061C), the line and paragraph separators, and bytes that are not valid UTF-8.
- Link targets and the `path:` headings of `-R` and multi-path listings are quoted the same way.
- **Error messages** always quote the paths they mention, even when standard error is not a terminal.
- `-R` cannot loop: a directory that is its own ancestor (possible with `-L`) is reported as `not listing already-listed directory` and skipped.
- The program contains no `unsafe` code (`#![forbid(unsafe_code)]`), and unrepresentable timestamps print as `?` instead of aborting the listing.

## Color

Colors are used only when standard output is a terminal, unless `--color` says otherwise. With `--color=auto`, `NO_COLOR` (set and not empty) and `TERM=dumb` turn color off, and `CLICOLOR_FORCE` (set, not empty and not `0`) turns it on even when the output is a pipe; `NO_COLOR` wins over `CLICOLOR_FORCE`. `--color=always` ignores all of them, and `--color=never` beats them. `CLICOLOR` is accepted and has no effect: eka already colors terminals by default.

If `LS_COLORS` is set, Eka uses it (keys `di ln ex or mi pi so bd cd fi` and `*.ext` patterns) on top of the GNU defaults. With `ln=target` a link takes the color of what it points to, and `mi` colors a missing link target. In `-l`, the target of a link is colored by its own type. Otherwise, if the macOS/BSD `LSCOLORS` is set (eleven foreground/background letter pairs such as `ExGxFxDxCxDxDxxxxxxxxx`), Eka reads its directory, link, socket, pipe, executable, block and character classes; a broken link uses the link color and an invalid string is ignored. With neither variable it uses its own scheme, which is intentionally different from the GNU defaults:

| File Type | Color |
|-----------|-------|
| Directory | Cyan |
| Executable | Green |
| Symlink | Yellow |
| Broken symlink | Bold red |
| Fifo | Yellow |
| Socket | Magenta |
| Block / character device | Bold yellow |
| Image | Magenta |
| Video | Red |
| Audio | Orange |
| Archive | Blue |
| Regular file | Default |

## Performance

Eka reads a directory with a single pass and calls `stat` only for the information the output needs: names alone (`eka`, `eka -1R`, `-i`, `-U`) never touch the files, as with `ls -f`, while `-l`, `-s`, `-F`, color, and sorting by size or time do.

Measured with `scripts/bench.sh` (hyperfine, 15 runs) on an Apple M-series Mac with 10 cores, APFS, macOS and Homebrew GNU coreutils; one fixture with 20,000 files in one directory and one with 20,000 files in 2,200 directories:

| Case | eka | GNU ls | BSD ls | eza |
|------|-----|--------|--------|-----|
| `-1`, 20,000 files | **26 ms**, 20 MB | 64 ms, 8 MB | 82 ms, 4 MB | 131 ms, 46 MB |
| `-l`, 20,000 files | **88 ms**, 28 MB | 137 ms, 8 MB | 218 ms, 10 MB | 466 ms, 98 MB |
| `-R`, 2,200 directories | 69 ms, 16 MB | **62 ms**, 2 MB | 185 ms, 1 MB | 187 ms, 8 MB |
| start-up, 30 files | 4.5 ms, 6 MB | 3.2 ms, 2 MB | 2.3 ms, 1 MB | 8.7 ms, 7 MB |

Eka is faster than the others on large flat listings and ties GNU ls on recursion, but it **uses more memory** (it keeps every entry of a directory before sorting, where `ls` streams the unsorted case) and **starts slower** than the C implementations (a Rust program that does nothing starts in about 2.6 ms on this machine; the remaining ~2 ms is eka's option parsing and set-up). Results depend on the file system and on the cache; run `scripts/bench.sh` to measure your own.

## Known differences from GNU `ls`

Every difference is listed here, in one of three groups. A difference that is not listed is a bug: please [report it](https://github.com/alexlm78/eka/issues).

### Intentional

Eka does this on purpose and will keep doing it.

- **Newlines in names:** with `--quoting-style=literal` or `shell` (and `-N`), eka prints a newline inside a name as `?`. GNU coreutils 9.4 prints it raw; newer versions print `?`, and eka follows the newer ones. The escaping styles (`-b`, `-Q`, `shell-escape`, `c`, `escape`) are identical.
- **Column fit:** eka lets the columns fill the width exactly (`total <= width`), as recent coreutils do. Older ones, such as Ubuntu's 9.4, need `total < width`, so at exact-fit widths they use one column fewer. They also count at least 3 cells for the last column, so a row of very short or zero-width names (a lone byte above ASCII in the `C` locale) may split earlier than in eka.
- **Bidirectional overrides** (such as U+202E) are always treated as unprintable. GNU decides by locale, and in a UTF-8 locale it prints them as they are. Printing them raw lets a file name reorder the text around it.
- **Colors:** without `LS_COLORS` or `LSCOLORS`, eka uses its own palette (see [Color](#color)). With them it follows them.
- **`--dired` and `-D`** are not implemented: they exist only for Emacs.
- **`total`** counts 1 KiB blocks, as GNU does; the BSD/macOS `ls` counts 512-byte blocks.

### Limits of the language

Eka forbids `unsafe` code, so it cannot call the C library for these. They are approximated, or not done, and are checked against GNU in the tests.

- **Sort order:** in the `C` locale names compare bytewise, like GNU `ls`. In other locales eka approximates the GNU order: case and accents are ignored first, then accents and case (lowercase first) break ties. It matches GNU `ls` on Latin-script names, ASCII punctuation, digits and accented Latin-1 letters (checked against 300 random names). On Linux the order follows glibc (checked against 900 names with random symbols: 3 pairs that differ only in punctuation and accents or case sort differently). Other scripts and language-specific rules (such as Spanish `ch` or German `ß`) sort by code point. With `--sort=width` in `en_US.UTF-8`, names of equal width may tie in another order.
- **Month names:** with the default `locale` time style, GNU takes the month names from the `LC_TIME` data of the C library (`März`, `déc.`, `3月`) and the date layout from its translations. Eka always prints the English abbreviations of the `C` locale, which is what GNU prints in `C` and `en_*`. The `iso`, `long-iso` and `full-iso` styles and `+FORMAT` do not depend on the locale.
- **Attribute markers:** on macOS `-l` prints `@` after the mode of a file with extended attributes, like the system `ls`; the `+` for an ACL is not printed, because reading ACLs needs unsafe code. On Linux it prints `+` (POSIX ACL) and `.` (SELinux context), like GNU `ls`. The marker column is added only when some file in the listing has a marker, and the other files are padded.
- **`-Z`:** on Linux it reads the SELinux context from the extended attribute `security.selinux`; on macOS, and for a file without a context, it prints `?`, as GNU does without SELinux. The alignment of real contexts follows GNU but has not been compared on an SELinux system.
- **`-U` and `-f`:** GNU lists `.` and `..` at the position where `readdir` returns them. Rust's `read_dir` hides that position, so eka prints them first. The comparison tests leave `-Sf` out for this reason.

### Rare cases, not planned

They need an unusual locale or an unusual name, and fixing them would cost more than they are worth.

- **Quoting outside UTF-8:** in the `C` and `POSIX` locales (also when no locale is set) eka, like GNU, treats every byte above ASCII as unprintable: `-b`, `-Q` and the shell-escape styles write it in octal (`"caf\303\251"`), `-q` shows one `?` per byte, and it takes no column. In another locale whose character set is not UTF-8 (such as `en_US.ISO-8859-1`) GNU decides by the character set; eka treats the name as UTF-8 there. A locale that is set but not installed acts as `C`, in the character classes and in the sort order, as it does in libc.
- **Raw tabs and `-w 0`:** a tab in a name takes the columns of a tab stop in GNU `ls` and is measured differently in the column layouts, and a newline that `--zero` prints as it is has a width there that `--sort=width` does not reproduce. With `-w 0` and a column or comma format GNU prints a newline in a name as it is, where eka prints `?` (also in the other widths and in `-1` and `-l`, as GNU does).
- **`--time-style=+FORMAT`:** every conversion, flag and width of GNU is accepted. Two oddities of GNU are not copied: `%_s` of a time before 1970 prints garbage there, and `%5%` pads the literal.

Coming from `ls`? See the [migration guide](docs/migrating-from-ls.md).

## Project Structure

```
eka/
├── Cargo.toml
├── README.md
├── LICENSE
├── install-manpage.sh
├── docs/
│   ├── ROADMAP.md
│   ├── eka-architecture.md
│   ├── migrating-from-ls.md
│   └── eka.1             # man page
└── src/
    ├── main.rs           # Entry point, argument classification, exit status
    ├── cli.rs            # Option parsing (clap) and sort/time/deref semantics
    ├── directory.rs      # Directory reading, filtering, sorting, recursion
    ├── formatter.rs      # Short and long output, sizes, dates, totals, owner names
    ├── layout.rs         # Column layout arithmetic (-C, -x, -m)
    ├── collate.rs        # Name order outside the C locale
    ├── attrs.rs          # @ + . markers of -l and the -Z context
    ├── locale.rs         # Which locale the environment selects (not installed: C)
    ├── glob.rs           # Shell pattern matcher for -I and --hide
    ├── quoting.rs        # Name quoting and escaping (-b -Q -q --quoting-style)
    ├── colors.rs         # Palette, LS_COLORS parsing, color decision
    ├── hyperlink.rs      # OSC 8 hyperlinks (--hyperlink)
    └── types.rs          # FileEntry (lstat based) and file type model
```

## Development

The test suite has three layers: unit tests next to the code, end-to-end tests of the binary with hand-written expected output (`tests/behavior.rs`), and comparisons with the system `ls` (`tests/compat_ls.rs`).

```bash
cargo build
cargo test
cargo clippy --all-targets
```

The comparison tests run against `/bin/ls`. The BSD `ls` of macOS lacks many GNU options, so those comparisons run only when the reference is GNU coreutils. Point `EKA_TEST_LS` at another `ls` to check against it, for example GNU `ls` installed by Homebrew:

```bash
EKA_TEST_LS=/opt/homebrew/bin/gls cargo test --test compat_ls
```

A differential test compares eka with GNU `ls` on random trees and random option sets. It runs only when you say how many cases to try, and a failure prints the seed and the case:

```bash
EKA_TEST_LS=/opt/homebrew/bin/gls EKA_DIFF_CASES=1000 EKA_DIFF_SEED=7 cargo test --release --test differential
EKA_DIFF_CASE=123 ...   # the same command, for one case of a failed run
```

CI runs the suite on Linux (GNU `ls`) and macOS, plus a dependency audit and a minimum-Rust-version build. A nightly workflow runs the differential test with a new seed on both systems.

Requires Rust 1.88 or later (edition 2024 with let-chains) on macOS or Linux. The minimum is checked in CI (`rust-version` in `Cargo.toml`).

## License

MIT License - see [LICENSE](LICENSE) for details.

## Contributing

Contributions are welcome! Read [CONTRIBUTING.md](CONTRIBUTING.md) for the setup, the tests and the project rules, then feel free to submit a Pull Request.
