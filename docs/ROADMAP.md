# Eka roadmap: a complete `ls` replacement

Eka aims to be a drop-in replacement for GNU `ls` on macOS and Linux: the same
options, the same output, the same exit status. This file tracks what is done,
what is left, and the rules the project follows. The day-to-day record of
changes is [CHANGELOG.md](../CHANGELOG.md).

## Versioning

- Every commit that changes eka takes the next **odd** patch number
  (0.5.5, 0.5.7, 0.5.9, ...). Even numbers are not used.
- The commit also adds a `## [X.Y.Z] - YYYY-MM-DD` section to `CHANGELOG.md`
  and updates `Cargo.toml` and `Cargo.lock`. The release workflow stops when
  the tag does not match `Cargo.toml` or the version has no notes, so every
  commit stays releasable.
- `scripts/check-version.sh` enforces this in CI. A release is a tag `vX.Y.Z`
  on the commit that has that version.
- Until 1.0.0, minor versions may change behavior.

## Where eka stands

Done and checked against GNU coreutils 9.x and the BSD `ls`:

- Every common option: `-1 -a -A -B -b -C -c -d -F -f -G -g -H -h -I -i -k -L
  -l -m -N -n -o -P -p -Q -q -R -r -S -s -T -t -U -u -v -w -x -X`, and the long
  options `--block-size --color --completions --file-type --format
  --full-time --group-directories-first --hide --indicator-style
  --quoting-style --show-control-chars --si --sort --time --time-style`.
- The last option wins when options compete, as in GNU `ls`.
- Locale-aware name order (macOS model), device numbers, extended-attribute
  and ACL markers, `LS_COLORS`, `QUOTING_STYLE`, `TIME_STYLE`, safe output on a
  terminal, no `unsafe` code.
- Man page, shell completions (bash, zsh, fish), release archives with
  provenance attestations, a Homebrew formula template.

## Phase 0: stabilize (blocks the rest)

CI must be green on Linux and macOS before anything new lands.

- [x] Format, lock file and version fixes.
- [x] Name order on Linux: a glibc model reaches 99.3% agreement (6 of 900
      lines, all about the position of a space), so ICU4X is not needed. The
      difference is listed in the README.
- [x] `-U`/`-f` list `.` and `..` where `readdir` returns them; eka puts them
      first. Not fixable with Rust's `read_dir`: left out of the comparison
      tests and documented.
- [x] Linux-only paths: POSIX ACL `+`, device numbers and `--time=birth` have
      tests that run in CI.
- [x] CI compares against GNU `ls` on Ubuntu 26.04, where `/bin/ls` is uutils.
- [x] Version check in CI (`scripts/check-version.sh`).

## Phase 1: release 0.5.5

- [x] Release 0.5.5 on GitHub.
- [x] 0.5.9 publishes `eka-ls` to crates.io and the Homebrew tap
      (`alexlm78/homebrew-tap`).

## Phase 2: fidelity with GNU `ls`

In order of value:

1. ~~`LSCOLORS`, `CLICOLOR` and `CLICOLOR_FORCE` (macOS), and the color of a
   symbolic link's target in `-l`.~~ Done in 0.5.13. Without `LS_COLORS` and
   `LSCOLORS`, eka keeps its own palette on purpose.
2. ~~Quoting: double quotes for names with an apostrophe in the shell styles,
   and the `locale` and `clocale` styles.~~ Done in 0.5.15. The escaping of
   every byte above ASCII in the `C` locale was done in 0.5.25. Left: locales
   of other single-byte character sets, such as ISO-8859-1.
3. ~~Small options: `--author`, `--sort=width`, `--zero`, `--hyperlink`.~~ Done
   in 0.5.17.
4. ~~Display width of wide (CJK) and combining characters in the column
   layouts.~~ Done in 0.5.19.
5. ~~Timestamps: the six-month window, future dates, and the `locale` style in
   locales other than `C`.~~ The window and future dates already matched GNU
   and are now compared in the tests, in four time zones and every style.
   Left: month names of other locales, which need the `LC_TIME` data of libc
   (not reachable without `unsafe`); documented as a difference.

## Phase 3: platform parity

- [x] `-Z`, `--context` (SELinux context read with `xattr` on Linux, `?` where
      there is none). Done in 0.5.31. The `?` path is compared with GNU in the
      tests; a real context could not be tested on macOS.
- Out of scope unless requested: macOS ACL `+` (needs `unsafe` or a heavy
  dependency for one character), `--dired` and `-D` (Emacs only).

## Phase 4: robustness

- [x] A nightly differential job: random trees and random option sets against
      `gls` on macOS and coreutils on Ubuntu. Done in 0.5.29
      (`tests/differential.rs`, `.github/workflows/nightly.yml`).
- [x] Parity of error messages and exit status (permissions, `--`, loops,
      command-line errors). Done in 0.5.27.
- [x] Benchmarks against `ls` and `eza` (`scripts/bench.sh`); the per-entry
      `stat` and extended attribute calls run on threads for large
      directories. Done in 0.5.33. Left on purpose: dropping `chrono` (local
      time zones without `unsafe` would mean parsing the TZif files by hand;
      it is not a hot spot) and the memory of `-R`.
- [x] A locale that is set but not installed falls back to `C`, as in GNU.
      Done in 0.5.27.
- [x] Property tests on `quoting`: no raw control character reaches a terminal.
      Done in 0.5.29.

## Phase 5: distribution and documentation

- [x] Publish on crates.io (as `eka-ls`).
- [x] Static musl build, `.deb` and `.rpm` packages, an AUR `PKGBUILD`
      template. Done in 0.5.35. The AUR repository itself is pushed by hand
      after each release (`scripts/update-pkgbuild.sh`).
- [x] Refresh `docs/eka-architecture.md` and add a migration guide
      (`docs/migrating-from-ls.md`). Done in 0.5.35.

## Phase 6: known differences before 1.0.0

- [x] `--quoting-style=c-maybe`, the `shell` style with a control character,
      and every `--time-style=+FORMAT` that GNU accepts. Done in 0.5.37.

## Criteria for 1.0.0

- Every known difference from GNU `ls` is fixed or listed as intentional, a
  limit of the language or a rare case (done in 0.5.39: the README groups them).
- The nightly differential job has been clean for several weeks.
- CI is green on macOS and Linux, and the command line is stable.

## Known differences

Listed in the [README](../README.md#known-differences-from-gnu-ls); this file
only schedules the work.
