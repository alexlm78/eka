# Changelog

All notable changes to eka are documented here. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and versions follow
[Semantic Versioning](https://semver.org/). Before 1.0.0, minor versions may
change behavior.

## [0.5.45] - 2026-12-03

First run of the nightly differential job, which found these.

### Fixed

- With `-n`, and for an owner or group that has no name, the ids are now
  right-aligned and the names left-aligned, as GNU does (`23   0  0` beside
  `3 501 20`). Eka padded the numbers on the right.

### Changed

- The tests of the `@` marker column (`strip_attribute_marker`) take the
  marker out of the whole run of rows of a listing, so a listing where only
  some files have extended attributes (a GitHub runner has them on `..` and
  not on the files) compares as it should.
- The differential test leaves the names with a newline out when the GNU ls
  it compares with prints them as they are (coreutils up to 9.7, such as
  Ubuntu's); eka follows the newer ones, which print `?`.

## [0.5.43] - 2026-12-03

### Removed

- `-V`, the short form of `--version`. GNU `ls` rejects it (`invalid option --
  'V'`), and before 1.0.0 is the time to drop an option that only eka has.
  `--version` stays.

## [0.5.41] - 2026-12-02

Review of the command line against GNU `ls`: every option of GNU `ls` 9.x is
accepted, but `--dired` and `-D`, and the three extensions are listed.

### Added

- `-F` and `--classify` take `WHEN` (`--classify=always|auto|never`, with the
  same abbreviations as `--color`). Like GNU, `never` does not undo an earlier
  `-F`, `-p` or `--file-type`.
- `--dereference-command-line-symlink-to-dir`: follow a symbolic link named on
  the command line only when it points to a directory, even with `-l`, `-d`
  or `-F`. It competes with `-H`, `-L` and `-P`, the last one winning.
- A long option that is the prefix of several is refused as GNU does:
  `option '--al' is ambiguous; possibilities: '--all' '--almost-all'` (the
  list follows the order of the GNU table), where eka printed `unrecognized
  option`. `--dir` is ambiguous too, because of `--dired`.
- README: a section on the three options that GNU `ls` does not have (`-P`,
  `--completions` and `-V`).

### Fixed

- A shortened long option that lacks its argument is named in full in the
  message (`--fo` gives `option '--format' requires an argument`).

## [0.5.39] - 2026-12-02

### Changed

- The README lists the known differences from GNU `ls` in three groups:
  intentional ones, limits of the language (no `unsafe` code), and rare cases
  that are not planned. The status line no longer says 0.3.0.

## [0.5.37] - 2026-12-02

### Added

- `--quoting-style=c-maybe`: the `c` style, with the quotes only on a name that
  needs them (a double quote, an unprintable character or, with `-F` and
  `--file-type`, an indicator character).
- `--time-style=+FORMAT` takes every format GNU does. The new `src/timefmt.rs`
  adds what chrono lacks: the flags `_ - 0 ^ #`, a field width, `%N` and its
  width, `%s`, `%:z`, `%::z`, `%:::z`, `%P`, `%k` and `%l`, the `E` and `O`
  modifiers, and a sequence that is not a conversion is printed as it is. `%Z`
  is now the name of the zone (`CST`, `IST`), read from the time zone file
  (`TZ`, else `/etc/localtime`), where it was the numeric offset.

### Fixed

- `--quoting-style=shell` quoted a name whose only special character is an
  unprintable one (such as U+0001); GNU leaves it bare, and with `-q` shows
  `?`. The escaping styles still quote it.

### Changed

- `--quoting-style` lists `c-maybe` in its error message, as GNU does, and
  `--time-style=+FORMAT` no longer fails on a format chrono could not print.
- The compat tests compare 400 time formats (flags, widths, four time zones),
  and the differential test draws `c-maybe` and a format with flags.

## [0.5.35] - 2026-12-02

### Added

- Releases now carry static builds (`x86_64-unknown-linux-musl` and
  `aarch64-unknown-linux-musl`) and `.deb` and `.rpm` packages made from them
  (`cargo-deb` and `cargo-generate-rpm`, configured in `Cargo.toml`). They
  install the `eka` command, the man page and the bash, zsh and fish
  completions, and are listed in `SHA256SUMS` and in the build attestation.
  CI builds the static binary and the packages on every push.
- An AUR package template (`packaging/aur/PKGBUILD.in`) and
  `scripts/update-pkgbuild.sh`, which fills it from the crate on crates.io.
- `docs/migrating-from-ls.md`, a guide for replacing `ls` with an alias.

### Changed

- `docs/eka-architecture.md` is rewritten for the code as it is: modules,
  option resolution, collation and locale, quoting, tests and releases.

## [0.5.33] - 2026-12-01

### Changed

- The long format of a large directory is about 40% faster (20,000 files:
  155 ms to 88 ms on macOS). The `stat` of each entry and, on macOS, the
  extended attribute lookup behind the `@` marker now run on up to 8 threads
  when a directory has 512 entries or more; the output and the order of the
  error messages do not change. Small directories stay on one thread.
- `chrono` is built without its default features (only `clock` and `std`),
  which drops its optional dependencies.

## [0.5.31] - 2026-12-01

### Added

- `-Z` and `--context` print the security context of each file: before the
  name in the short formats (after the inode and the size) and before the size
  in the long format, padded to the widest one except with `-m`. On Linux it
  is the SELinux context (`security.selinux`, read with `xattr`, no `unsafe`);
  a file without one, and every file on macOS, shows `?`, as in GNU. With `-L`
  a link that cannot be followed is reported and the exit status is 1.

## [0.5.29] - 2026-12-01

### Added

- A differential test (`tests/differential.rs`) that builds random trees and
  random option sets and compares eka with GNU `ls`, in the `C` and `C.UTF-8`
  locales. It runs only when `EKA_DIFF_CASES` is set; a failure prints the
  seed and case number, and `EKA_DIFF_CASE` repeats one case. A nightly
  workflow (`.github/workflows/nightly.yml`) runs 3000 cases with a new seed
  on Ubuntu and macOS, and can be started by hand with a seed.
- Property tests of the quoting: no style lets a control character, a bidi
  override or a byte that is not UTF-8 reach a terminal when it escapes or
  hides them, and every shell, C and `escape` quoting reads back as the name.

### Fixed

- `-q --quoting-style=shell` in the `C` locale left the bytes above ASCII
  bare; they now become `?`, as in GNU (found by the property tests).
- `-v` and `--sort=version` follow GNU's `filevercmp`: `~` sorts first, letters
  before other characters (`a` before `-D_`), a leading dot first, and a file
  suffix such as `.tar.gz` counts only when the rest ties.
- `--zero` asks for one entry per line, unless a format option (`-C`, `-x`,
  `-m`) comes after it, as in GNU.
- In the escaping styles (`c`, `escape`, `locale`, `clocale`) the characters
  that `-F` appends (`@ | = >`) and `--file-type` appends (`* @ | = >`) get a
  backslash, and the shell styles quote a name with `@`. Directory headings
  are left alone.
- `--sort=width` counts the room GNU gives an unquoted name to line it up with
  the quoted ones (in the long, `-C` and `-x` formats). A name written as `''`
  by the shell-escape styles counts as quoted for that alignment.
- With files and directories named on the command line, the files line up
  with the quoted names of the directory operands too.
- `-m` no longer pads the inode and size numbers.
- `-p` marks the target of a link in `-l` only with `--group-directories-first`.
- `-F` lists a link to a directory named on the command line as itself, as
  `-l` does (`--file-type` and `-p` still follow it).
- `-iL` shows the inode of what a link points to, and reports a link that
  cannot be followed.
- An entry of `.` that cannot be accessed is named without the `./` in the
  message (`cannot access 'broken'`), as in GNU.

## [0.5.27] - 2026-11-30

### Fixed

- A command line that `ls` refuses now gets GNU's message and exit status.
  `--bogus` prints `unrecognized option '--bogus'`, `-z` `invalid option --
  'z'`, a missing argument `option requires an argument -- 'I'`, each with the
  `Try 'eka --help' for more information.` line (status 2). A bad word for an
  option with a list of choices (`--sort`, `--format`, `--color`, `--time`,
  `--indicator-style`, `--hyperlink`, `--quoting-style`) prints `invalid
  argument 'x' for '--sort'` and the list of valid arguments, or `ambiguous
  argument` when it matches several (status 1). `-w` and `-T` say `invalid
  line width` and `invalid tab size`, and a number too big means no limit;
  `--block-size` says `invalid suffix in` or `invalid --block-size argument`;
  `--time-style` lists its styles. The quotes are curly in a UTF-8 locale.
  Before, clap's own messages came out, always with status 2.
- `--time-style` is checked only for a long listing, as in GNU, accepts any
  unambiguous prefix (`--time-style=loc`) and the `posix-` forms.
- `--color` and `--hyperlink` accept `yes`, `force`, `no`, `none`, `tty` and
  `if-tty`; `--color` had no such words.
- `-w`, `-T` and `--time-style` take a value that starts with a dash.
- A locale that is set but not installed (`LC_ALL=xx_XX.UTF-8`) now acts as
  the `C` locale, as libc does: names above ASCII are escaped and names sort
  bytewise. Before, eka assumed the name was installed.

## [0.5.25] - 2026-11-29

### Fixed

- In the `C` and `POSIX` locales (and with no locale set) a byte above ASCII
  is now unprintable, as in GNU `ls`. `-b`, `-Q`, `--quoting-style=escape`,
  `c`, `locale`, `clocale` and the shell-escape styles write it in octal
  (`caf\303\251`), `-q` shows one `?` per byte, and the byte has no width, so
  columns and `--sort=width` count only the ASCII part of a name. The shell
  styles still leave such a name bare, and use `'\''` for an apostrophe in it.
  Error messages follow the same rule. Before, eka printed these names as
  they were. A UTF-8 locale is unchanged.
- `--quoting-style=shell-escape` (and `-always`) now opens with `''` when a
  name starts with an unprintable character (`''$'\n'`), and writes an
  apostrophe after such a part as `\'`, as GNU does.
- A column in `-C` and `-x` that is not the last takes at least 3 cells with
  its gap, as in GNU, which matters for names with no width.

## [0.5.23] - 2026-11-29

### Fixed

- With files and directories named on the command line, the files listed
  first are now aligned with the widths of the directory operands too, as GNU
  `ls` does: the link count, size, inode and block columns are as wide as the
  widest of the files and of the directories named beside them. `ls -l small
  dir` printed the file row narrower than GNU when `dir` had a bigger size or
  more links. Inside each directory the widths are its own.

## [0.5.21] - 2026-11-29

### Fixed

- `-L` on a link it cannot follow (broken, or a loop) now behaves as GNU `ls`.
  An entry in a directory is reported with `cannot access`, the exit status is
  1, and it stays in the listing: `-l` prints `l?????????` and `?` for the link
  count, owner, group, size and time (the time right-aligned in the width of a
  date), `-i` and `-s` print `?`, and `-F` still marks it with `@`. A
  command-line operand is reported with exit status 2 and not listed. Before,
  it was shown as the link itself with exit status 0.
- A plain `-L` no longer stats the files, so it reports nothing, as GNU does.
  It looks when `-F`, `-p`, `-R`, color or a sort needs the file.
- An unknown time (`--time=birth` where the filesystem has none) is now
  right-aligned in the width of a date, as GNU does.

## [0.5.19] - 2026-11-29

### Fixed

- Column layouts, the owner and group columns of `-l`, and `--sort=width` now
  measure names by their display width: wide characters (CJK, Hangul,
  full-width forms, emoji) take two columns and combining marks none. Before,
  every code point counted as one, so columns with such names did not line up
  and did not match GNU `ls`.

### Changed

- The comparison tests check the six-month window, future and pre-1970
  dates against GNU `ls` in four time zones and every time style. They found
  no difference.
- Documented that the `locale` time style prints English month names in every
  locale, where GNU takes them from the C library.

### Added

- The `unicode-width` crate, with no dependencies of its own, for the widths.

## [0.5.17] - 2026-11-28

### Added

- `--author` prints the author in the long format, after the group. It is the
  owner, as on Linux and macOS.
- `--sort=width` sorts by the printed width of the name, with its quotes,
  narrowest first; ties go by name.
- `--zero` ends every line with a NUL. It also lists one name per line on a
  terminal, prints names as they are and shows control characters (a newline
  too); a later format, quoting or `-q` option wins. The `total` line ends
  with a NUL as well, and headings and the blank line between directories keep
  their newlines.
- `--hyperlink[=WHEN]` makes each name an OSC 8 `file://HOST/PATH` link, with
  symlinks resolved. The target of a link in `-l` and the headings of `-R` are
  links too. `WHEN` is `always`, `auto` or `never`, with the GNU aliases.
- eka depends on the `gethostname` crate for the host name in the links
  (the program itself still has no `unsafe` code).

### Fixed

- With `-lF`, the target of a link is classified like GNU does
  (`link -> dir/`).

## [0.5.15] - 2026-11-28

### Added

- `--quoting-style=locale` and `clocale`, also from `QUOTING_STYLE`. In a
  UTF-8 locale (`LC_ALL`, `LC_CTYPE` or `LANG`) they quote with `‘…’`; in
  other locales `locale` uses `'…'` and `clocale` uses `"…"`, like `c`.

### Fixed

- The shell styles quote a name with an apostrophe in double quotes
  (`"it's"`) when nothing inside is special there, as GNU does, instead of
  `'it'\''s'`. Names that also have `"`, `$`, `` ` ``, `\` or an unprintable
  character keep the single quotes.
- Error messages use the same quoting, so `"it's"` replaces `'it'\''s'`.

## [0.5.13] - 2026-11-28

### Added

- `LSCOLORS` (macOS/BSD) is read when `LS_COLORS` is not set: the directory,
  link, socket, pipe, executable, block and character classes. An invalid
  value is ignored.
- `CLICOLOR_FORCE` (set, not empty, not `0`) colors the output even when it is
  not a terminal. `NO_COLOR` and `--color=never` win over it. `CLICOLOR` is
  accepted and has no effect.
- `LS_COLORS` keys `mi` (missing link target) and `ln=target` (a link takes
  the color of its target).

### Fixed

- In `-l`, the target of a symbolic link is colored by its own type, as GNU
  does, instead of being left plain. `ln=target` used to print a broken escape
  sequence.

### Documented

- Without `LS_COLORS` and `LSCOLORS`, eka's own palette differs from the GNU
  defaults on purpose.

## [0.5.11] - 2026-11-28

### Changed

- The comparison tests treat only GNU coreutils as GNU. Ubuntu 26.04 ships
  uutils as `/bin/ls`, which differs from GNU in column tabs, `--block-size`
  and time ties; CI now compares against `/usr/bin/gnuls` there.

### Added

- A comparison test for `--time=birth` and `--time=creation` against GNU `ls`.

### Documented

- `-U` and `-f` print `.` and `..` first, where GNU prints them where
  `readdir` returns them.

## [0.5.9] - 2026-10-26

### Added

- eka is published as the `eka-ls` crate (`cargo install eka-ls`) and in a
  Homebrew tap (`brew tap alexlm78/tap && brew install eka-ls`). Both install the
  `eka` command. The release workflow publishes them after the GitHub release.

### Changed

- The package is named `eka-ls` because `eka` is taken on crates.io. The
  command is still `eka`.
- The Homebrew formula installs the release binaries instead of building from
  source; `scripts/update-formula.sh` now fills a template from `SHA256SUMS`.

## [0.5.7] - 2026-10-26

### Fixed

- On Linux, names with `$` now sort as glibc does: `$` is not ignored like the
  other punctuation, it weighs less than the digits.
- On Linux, `æ`, `œ` and `ß` sort as `ae`, `oe` and `ss`, after the accented
  forms of the same letters.

### Changed

- Known difference: when two names have the same letters and digits and differ
  only in punctuation and accents or case, glibc may order them differently
  (3 pairs in a 900-name test with random symbols).

## [0.5.5] - 2026-10-24

The first release after 0.3.0; the version numbers in between were skipped
(the 0.5.3 tag never produced a release). From here on every commit that
changes eka takes the next odd patch number and its own section in this file.

### Added

- `--completions SHELL` prints the completion script for bash, zsh, fish,
  elvish or PowerShell, with the values of the options that take a word. The
  scripts for bash, zsh and fish are checked in under `completions/`, included
  in the release archives, and a test fails when they are out of date
  (`scripts/gen-completions.sh` refreshes them).
- A Homebrew formula in `packaging/homebrew/eka.rb` and
  `scripts/update-formula.sh` to point it at a release tag.
- `--help` and the completions list the possible values of `--sort`, `--time`,
  `--quoting-style`, `--color`, `--format` and `--indicator-style` again.
- `-l` prints `@` after the mode of a file with extended attributes on macOS,
  and `+` (POSIX ACL) or `.` (SELinux context) on Linux, as the system `ls`
  does. The marker column appears only when some file in the listing has a
  marker. Reading attributes costs one more system call per file in the long
  format (about 3 ms per 1,000 files). macOS ACLs (`+`) are not reported.
- `-f`, `--format`, `--file-type`, `--si`, `--indicator-style=none|file-type|classify`
  and `--time=birth` (`creation`).

### Changed

- In a collating locale (`LC_ALL`, `LC_COLLATE` or `LANG` other than `C`,
  `POSIX` or `C.*`) names sort ignoring case and accents, with punctuation
  before digits before letters, as the system ls does on macOS. On Linux the
  order follows glibc: punctuation is ignored first and only breaks ties.
  The `C` locale keeps the bytewise order. Rare symbols and letters such as
  `ß`, `æ` and `ø` may still sort differently from glibc.
- `-X` compares from the last dot of the name, dot included, as GNU ls does,
  so ".bashrc" has the extension ".bashrc".

### Fixed

- When options compete for the same setting the last one on the command line
  wins, as in GNU ls: sort keys, format options (`-1` does not undo `-l`),
  indicators, `-a`/`-A`/`-f`, `-L`/`-H`/`-P`, `-h`/`--si`/`--block-size`,
  `-c`/`-u`/`--time` and the quoting options. Before, a fixed precedence
  applied.
- Repeating an option (`-aa`, `--sort=size --sort=time`) is no longer an
  error.
- `--time=atime` and `--time=ctime` without `-l` sort by that time, like
  `-u` and `-c`.
- `-l` shows `major, minor` for character and block devices instead of `0`.
- Long options can be abbreviated when unambiguous (`--recurs`), and so can
  the values of `--sort`, `--time`, `--quoting-style` and `--color`
  (`--sort=t`), as in GNU ls.

## [0.3.0] - 2026-10-24

First public release. Eka is now a close GNU `ls` replacement for macOS and
Linux, verified against both the BSD `ls` and GNU coreutils.

### Added

- GNU-compatible options: `-1 -a -A -B -b -C -c -d -F -G -g -H -h -I -i -k -L
  -l -m -N -n -o -P -p -Q -q -R -r -S -s -T -t -U -u -v -w -X -x`, plus
  `--block-size`, `--color`, `--full-time`, `--group-directories-first`,
  `--hide`, `--quoting-style`, `--show-control-chars`, `--sort`, `--time` and
  `--time-style`.
- Multi-column output (`-C`, `-x`, `-m`, `-w`, `-T`) that uses the terminal
  width, and one name per line when output is not a terminal.
- Real owner and group names, resolved once per run.
- `LS_COLORS`, `NO_COLOR`, `QUOTING_STYLE`, `TIME_STYLE` and `COLUMNS` support.
- A man page (`docs/eka.1`).
- End-to-end tests of the binary, and comparison tests against the system `ls`
  (`EKA_TEST_LS` selects the reference).
- CI on Linux and macOS, a minimum-Rust-version build, a dependency audit and
  a release workflow.

### Changed

- **Breaking:** `-h` prints human-readable sizes and `-H` follows symbolic
  links on the command line, as in GNU ls. The `--sort_size`, `--sort_time`,
  `--sort_access` and `--directories` options are gone in favor of the GNU
  names.
- **Breaking:** the long format has no header row, sizes the columns to their
  content, and `total` counts allocated 1 KiB blocks. Directories are no longer
  listed first unless `--group-directories-first` is given.
- **Breaking:** on a terminal, names that need quoting are shown in single
  quotes or with `$'...'` escapes. Use `-N` for the old output.
- **Breaking:** color is used only when standard output is a terminal, unless
  `--color` says otherwise.
- `-d` lists directories themselves, `-a` shows `.` and `..`, and a file named
  on the command line is listed instead of rejected.
- Exit status is 2 for an argument that cannot be accessed and 1 for a problem
  found while listing a directory.
- Listing no longer calls `stat` for every entry when the output only needs
  names, so `eka -1` on a directory with 20,000 files takes 22 ms instead of
  70 ms, and `eka -R` on 2,200 directories takes 74 ms instead of 123 ms.
- The release binary is built with link-time optimization and stripped.

### Fixed

- Symbolic links are no longer followed by default, and broken links are
  listed instead of dropped.
- File types, permission bits (setuid, setgid, sticky), status-change time and
  link counts are read correctly; file kinds are detected from the extension,
  not the whole name.
- Names that are not valid UTF-8 are written byte for byte.
- A closed pipe (`eka | head`) exits quietly.
- `-R` cannot loop on a directory that is its own ancestor.
- Invalid `--time-style` formats and out-of-range timestamps no longer abort
  the program.

### Security

- Names are escaped on a terminal, so control characters, escape sequences and
  bidirectional overrides cannot rewrite what the user sees. Paths in error
  messages are always escaped.
- The program contains no `unsafe` code.

### Known differences from GNU ls

- Names are sorted bytewise, as in the `C` locale. GNU ls in a UTF-8 locale
  sorts case-insensitively and by collation rules, so listings can differ.
- Not implemented: `--author`, `--si`, `-D`, `-Z`, the `locale` and `clocale`
  quoting styles, and the extended-attribute and ACL markers in `-l`.
- Shell quoting always uses single quotes; GNU ls uses double quotes for a name
  with an apostrophe.
- Windows is not supported.

[0.3.0]: https://github.com/alexlm78/eka/releases/tag/v0.3.0
