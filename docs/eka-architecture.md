# Eka: architecture

Eka is a drop-in replacement for GNU `ls`. One rule decides most questions:
**when in doubt, do what GNU `ls` does.** The code is a single binary crate
(`eka-ls` on crates.io, the command is `eka`) with `#![forbid(unsafe_code)]`,
which shapes a few of the designs below.

## Layout of the source

```
src/
├── main.rs        entry point, classification of the operands, exit status
├── cli.rs         option parsing and the meaning of the options
├── types.rs       FileEntry: what is known about one file
├── directory.rs   reading, filtering, sorting and recursion
├── collate.rs     name order in the locales other than C
├── locale.rs      which locale the environment really selects
├── glob.rs        shell patterns for -I and --hide
├── quoting.rs     quoting and escaping of names
├── attrs.rs       the @ + . markers of -l, and the -Z context
├── layout.rs      column arithmetic for -C, -x and -m
├── formatter.rs   short and long output, sizes, dates, totals
├── colors.rs      palette, LS_COLORS and LSCOLORS, the color decision
└── hyperlink.rs   OSC 8 links (--hyperlink)
```

## Execution flow

```mermaid
flowchart TD
    A[main] --> B[cli: parse and resolve options]
    B --> C[classify the operands]
    C -->|files, and everything under -d| F[entries listed as themselves]
    C -->|directories| D[directory: read, filter, sort]
    D -->|-R| R[iterative walk with cycle detection]
    R --> D
    F --> O[formatter]
    D --> O
    O -->|-l -o -g -n| L[long rows]
    O -->|-1 -C -x -m| S[short cells + layout]
    L --> W[BufWriter on stdout]
    S --> W
```

`main` lists the operands that are not directories first (sorted like any
other entries), then each directory, with a `name:` heading when more than one
thing is listed. A directory operand also counts in the width of the size and
inode columns of the files listed beside it, as in GNU.

## Components

### Option resolution (`cli.rs`)

clap parses the line, then `resolve` applies the GNU rule that **the last
option wins** when options compete. It looks at the position of every
occurrence (`indices_of`) in a group, and the one given last decides:

- the layout (`-1 -C -x -m -l`, `--format`, `--zero`),
- the sort key (`-S -t -v -X -U --sort`),
- the time field (`-u -c --time`),
- the long-format columns (`-o -g -n -G`), and
- dereferencing (`-H -L -P`).

Environment variables are fallbacks that the command line overrides:
`QUOTING_STYLE`, `TIME_STYLE`, `COLUMNS`, `TABSIZE`, `LS_COLORS`, `LSCOLORS`,
`CLICOLOR`, `CLICOLOR_FORCE` and `NO_COLOR`. A command-line error prints the
GNU message and exits with status 2.

### Entries (`types.rs`)

`FileEntry` is built from `lstat`, or from `stat` under `-L`. The name is an
`OsString`: names are bytes and are never assumed to be UTF-8. When `-L`
cannot follow a link, the entry is `unreadable`: it is listed with `?` where
its data would go, and the exit status becomes 1.

### Directories (`directory.rs`)

- Names are filtered (`-a -A -B -I --hide`) **before** any system call.
- `needs_metadata` decides whether the output needs more than name, type and
  inode. When it does not (a plain `eka` on a pipe), the directory read is
  enough and nothing is stat'ed.
- When it does, the `stat` of every entry runs on up to 8 threads for a
  directory of 512 entries or more (`std::thread::scope`). The results come
  back in order, so the output and the order of the error messages do not
  change.
- `-R` is iterative. A directory that is an ancestor of itself (a link loop)
  is reported and skipped, as in GNU.
- Sorting is stable, ties fall back to the name, and the reverse flag is
  applied last. `--group-directories-first` is a stable partition.

### Collation and locale (`collate.rs`, `locale.rs`)

`locale.rs` mimics `setlocale(LC_ALL, "")`: `LC_ALL`, then the variable of the
category, then `LANG`. A locale that is not installed acts as `C`.

In `C` and `POSIX` names compare bytewise. Otherwise `collate.rs`
approximates `strcoll` with two models, because the C libraries differ: macOS
(punctuation before digits before letters) and glibc (punctuation ignored at
first). Eka cannot call `strcoll` without `unsafe`, so the approximation is
checked against GNU with random names; the README lists what still differs.
`-v` and `--sort=version` use the algorithm of gnulib's `filevercmp`, which
does not depend on the locale.

### Quoting (`quoting.rs`)

File names are attacker-controlled bytes. No style lets a control character,
a bidi override or a byte that is not UTF-8 reach a terminal when it escapes
or hides them. `Quoter` implements the GNU styles (`literal`, `shell`,
`shell-always`, `shell-escape`, `shell-escape-always`, `c`, `escape`,
`locale`, `clocale`); the default on a terminal is `shell-escape`. It also
knows:

- the **alignment space**: in the column and long layouts, names that need no
  quotes are padded to line up with quoted ones, and
- the indicator characters that must be escaped with `--file-type`, `-F`
  and `-p`.

Property tests in the module check that every style reads back as the name.

### Formatter and layout (`formatter.rs`, `layout.rs`)

The formatter turns entries into bytes. The only lookups it makes are those
of a column: the owner and group names (cached for the run), the `@ + .`
marker and the `-Z` context (`attrs.rs`, both read with `xattr`).

Short output is one cell per entry (inode, size, context, name, indicator).
`layout.rs` holds the pure arithmetic that picks the number of columns, so it
is unit-tested without a terminal. The width is `-w`, then `COLUMNS`, then the
terminal, then 80. A name is measured in display columns (`unicode-width`:
wide and combining characters count as the terminal shows them).

Dates use `chrono` for the local time zone only. The styles (`locale`, `iso`,
`long-iso`, `full-iso`, `+FORMAT`) follow GNU, including the six-month window.

### Colors (`colors.rs`, `hyperlink.rs`)

Color is on for a terminal; `--color`, `NO_COLOR` and the BSD `CLICOLOR`
variables decide. Without `LS_COLORS` or `LSCOLORS` eka uses **its own
palette**, on purpose; with them it follows them. `--hyperlink` wraps each
name in an OSC 8 link to `file://HOST/PATH`.

## Tests

| Suite | What it checks |
|-------|----------------|
| unit tests in `src/` | layout arithmetic, quoting, collation, option semantics |
| `tests/behavior.rs` | the binary on a fixture tree, without a reference `ls` |
| `tests/compat_ls.rs` | byte-for-byte output against the system GNU `ls` |
| `tests/differential.rs` | random trees and random option sets against GNU `ls`; runs only with `EKA_DIFF_CASES`, and nightly in CI |
| `tests/completions.rs` | the checked-in shell completions are up to date |

The reference is `$EKA_TEST_LS`, or `/bin/ls`, and must be GNU (`gls` on macOS
with Homebrew, `gnuls` on Ubuntu 26.04 where `/bin/ls` is uutils). The tests
that need it skip themselves otherwise.

## Releases

A `vX.Y.Z` tag runs `.github/workflows/release.yml`. It checks the tag against
`Cargo.toml` and the changelog, runs the tests, builds archives for macOS and
Linux (glibc and static musl, x86-64 and ARM64) and the `.deb` and `.rpm`
packages from the musl binaries, attests the build provenance, creates the
GitHub release, publishes the crate and updates the Homebrew tap. The AUR
package is filled from `packaging/aur/PKGBUILD.in` with
`scripts/update-pkgbuild.sh` once the crate is on crates.io, and pushed by hand.
