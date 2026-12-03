//! Differential test: random trees and random option sets, eka against GNU ls.
//!
//! The reference is `$EKA_TEST_LS` (or `/bin/ls`) and must be GNU. The test
//! does nothing unless `EKA_DIFF_CASES` says how many cases to run, so the
//! regular test run stays quick. The nightly workflow sets the count and a
//! new seed every night:
//!
//! ```text
//! EKA_DIFF_CASES=2000 EKA_DIFF_SEED=12345 cargo test --test differential
//! ```
//!
//! A failure prints the seed and the case number. The same two values build
//! the same tree and the same command lines again, and `EKA_DIFF_CASE=N` runs
//! just that case.
//!
//! The generator leaves out what is known to differ: the unsorted `-U` and
//! `-f` (directory order), colors (eka has its own palette), the column
//! layouts at a limited width (older GNU fits them differently), and the
//! access and change times, which change as the tree is built and read.

mod common;

use common::*;

struct Rng(u64);

impl Rng {
    fn new(seed: u64) -> Self {
        // xorshift must not start at zero
        Self(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1)
    }

    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }

    fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }

    fn chance(&mut self, percent: usize) -> bool {
        self.below(100) < percent
    }

    fn pick<'a, T>(&mut self, items: &'a [T]) -> &'a T {
        &items[self.below(items.len())]
    }
}

/// Names that exercise quoting, sorting and hiding. A name with a raw tab is
/// left out: GNU ls measures it differently in the columns (a known difference).
const NAMES: &[&str] = &[
    "a",
    "B",
    "b",
    "a b",
    "it's",
    "say \"hi\"",
    "-dash",
    ".hidden",
    "..two",
    "x.txt",
    "y.TXT",
    "z.rs",
    "file~",
    "#hash",
    "new\nline",
    "caf\u{e9}",
    "\u{65e5}\u{672c}",
    "dollar$",
    "back\\slash",
    "star*",
    "a1",
    "a10",
    "a2",
    "v1.2",
    "v1.10",
    "Makefile",
    "\u{f1}and\u{fa}",
    "semi;colon",
    "(paren)",
    "~tilde",
    "! bang",
];

/// Whether this GNU ls prints a newline in a name as it is with `-N` (9.4 to
/// 9.7 do; newer versions print `?`, which is what eka does). Eka follows the
/// newer ones, so the trees leave the name out when the reference does not.
fn gnu_prints_raw_newline() -> bool {
    let f = Fixture::new();
    f.file("a\nb", 1, day(1));
    text(&sys_ls(&f, &["-N"]).stdout).contains("a\nb")
}

fn random_name(rng: &mut Rng, newline: bool) -> String {
    loop {
        let name = random_name_any(rng);
        if newline || !name.contains('\n') {
            return name;
        }
    }
}

fn random_name_any(rng: &mut Rng) -> String {
    if rng.chance(30) {
        let len = 1 + rng.below(6);
        (0..len)
            .map(|_| *rng.pick(&['a', 'b', 'c', 'D', '1', '2', '.', '-', '_', ' ']))
            .collect()
    } else {
        (*rng.pick(NAMES)).to_string()
    }
}

/// Builds a random tree and returns the names at its top level
fn build_tree(f: &Fixture, rng: &mut Rng, newline: bool) -> Vec<String> {
    let mut top: Vec<String> = Vec::new();
    let mut dirs: Vec<String> = Vec::new();
    let count = 4 + rng.below(12);
    for _ in 0..count {
        let name = random_name(rng, newline);
        // macOS volumes ignore case, so `B` and `b` would be one file
        let clash = top.iter().any(|t| t.to_lowercase() == name.to_lowercase());
        if clash || name == "." || name == ".." {
            continue;
        }
        let mtime = day(rng.below(2000) as i64);
        match rng.below(10) {
            0 | 1 => {
                f.dir(&name);
                dirs.push(name.clone());
            }
            2 if !top.is_empty() => {
                // a link to something that exists, or to nothing
                let target = if rng.chance(70) {
                    rng.pick(&top).clone()
                } else {
                    "nowhere".to_string()
                };
                f.link(&target, &name);
            }
            _ => {
                let size = *rng.pick(&[0, 1, 7, 100, 1023, 1024, 4096, 5000, 123_456]);
                f.file_at(&name, size, day(rng.below(2000) as i64), mtime);
                if rng.chance(15) {
                    f.mode(&name, *rng.pick(&[0o755, 0o600, 0o444, 0o4755, 0o1777]));
                }
            }
        }
        top.push(name);
    }
    // Files inside the directories
    for dir in &dirs {
        for _ in 0..rng.below(5) {
            let name = random_name(rng, newline);
            let path = format!("{dir}/{name}");
            if name == "." || name == ".." || std::path::Path::new(&f.path(&path)).exists() {
                continue;
            }
            let size = *rng.pick(&[0, 3, 500, 2048]);
            f.file(&path, size, day(rng.below(2000) as i64));
        }
    }
    top
}

/// One random command line (the operands are added by the caller)
fn random_options(rng: &mut Rng, with_zero: bool, with_width: bool) -> Vec<String> {
    let mut args: Vec<String> = Vec::new();
    let add = |args: &mut Vec<String>, words: &[&str]| {
        args.extend(words.iter().map(|w| (*w).to_string()));
    };

    // The layout. The columns do not wrap, which keeps the comparison free of
    // the fitting rules that changed between coreutils versions
    match rng.below(7) {
        0 => add(&mut args, &["-1"]),
        1 | 2 => add(&mut args, &["-l"]),
        3 => add(&mut args, &["-C", "-w", "100000"]),
        4 => add(&mut args, &["-x", "-w", "100000"]),
        5 => add(&mut args, &["-m", "-w", "100000"]),
        _ => {}
    }

    // Sorting
    match rng.below(9) {
        0 => add(&mut args, &["-S"]),
        1 => add(&mut args, &["-t"]),
        2 => add(&mut args, &["-v"]),
        3 => add(&mut args, &["-X"]),
        4 => add(&mut args, &["--sort=size"]),
        5 => add(&mut args, &["--sort=time"]),
        6 if with_width => add(&mut args, &["--sort=width"]),
        _ => {}
    }
    if rng.chance(25) {
        add(&mut args, &["-r"]);
    }
    if rng.chance(20) {
        add(&mut args, &["--group-directories-first"]);
    }

    // What is listed
    match rng.below(6) {
        0 => add(&mut args, &["-a"]),
        1 => add(&mut args, &["-A"]),
        _ => {}
    }
    if rng.chance(12) {
        add(&mut args, &["-B"]);
    }
    if rng.chance(12) {
        add(&mut args, &["-I", "*.txt"]);
    }
    if rng.chance(10) {
        add(&mut args, &["--hide=a*"]);
    }
    if rng.chance(15) {
        add(&mut args, &["-d"]);
    }
    if rng.chance(20) {
        add(&mut args, &["-R"]);
    }

    // Decoration
    match rng.below(8) {
        0 => add(&mut args, &["-F"]),
        1 => add(&mut args, &["-p"]),
        2 => add(&mut args, &["--file-type"]),
        _ => {}
    }
    if rng.chance(15) {
        add(&mut args, &["-i"]);
    }
    if rng.chance(15) {
        add(&mut args, &["-s"]);
    }
    if rng.chance(10) {
        add(&mut args, &["-Z"]);
    }
    match rng.below(10) {
        0 => add(&mut args, &["-h"]),
        1 => add(&mut args, &["--si"]),
        2 => add(&mut args, &["-k"]),
        3 => add(&mut args, &["--block-size=1K"]),
        _ => {}
    }
    match rng.below(8) {
        0 => add(&mut args, &["-L"]),
        1 => add(&mut args, &["-H"]),
        _ => {}
    }

    // Names
    match rng.below(15) {
        0 => add(&mut args, &["-Q"]),
        1 => add(&mut args, &["-b"]),
        2 => add(&mut args, &["-q"]),
        3 => add(&mut args, &["-N"]),
        4 => add(&mut args, &["--quoting-style=shell"]),
        5 => add(&mut args, &["--quoting-style=shell-always"]),
        6 => add(&mut args, &["--quoting-style=shell-escape"]),
        7 => add(&mut args, &["--quoting-style=c"]),
        8 => add(&mut args, &["--quoting-style=locale"]),
        9 => add(&mut args, &["--quoting-style=clocale"]),
        11 => add(&mut args, &["--quoting-style=c-maybe"]),
        10 if with_zero => add(&mut args, &["--zero"]),
        _ => {}
    }

    // The long format
    match rng.below(10) {
        0 => add(&mut args, &["-n"]),
        1 => add(&mut args, &["-g"]),
        2 => add(&mut args, &["-o"]),
        3 => add(&mut args, &["-G"]),
        4 => add(&mut args, &["--author"]),
        _ => {}
    }
    match rng.below(10) {
        // No access time: reading a directory changes it, so the two runs
        // would see different values
        0 => add(&mut args, &["--full-time"]),
        1 => add(&mut args, &["--time-style=long-iso"]),
        2 => add(&mut args, &["--time-style=iso"]),
        3 => add(&mut args, &["--time-style=+%Y/%m/%d"]),
        4 => add(&mut args, &["--time-style=+%-d %^b %_H %j %Z %5U"]),
        _ => {}
    }
    if rng.chance(10) {
        add(&mut args, &["-T", "4"]);
    }
    // eka marks a file that has extended attributes with `@` in the long
    // format, which the test strips, but a row of `?` for a link that cannot be
    // followed is spaced differently there, so -L stays out of the long format
    let long = args
        .iter()
        .any(|a| matches!(a.as_str(), "-l" | "-o" | "-g" | "-n" | "--full-time"));
    if long {
        args.retain(|a| a != "-L" && a != "-H");
    }
    // A newline that --zero prints as it is has a width in GNU ls that eka does
    // not reproduce (like a raw tab), which shows when sorting by width
    if args.iter().any(|a| a == "--zero") {
        args.retain(|a| a != "--sort=width");
    }
    args
}

fn operands(rng: &mut Rng, top: &[String]) -> Vec<String> {
    let mut chosen: Vec<String> = Vec::new();
    match rng.below(4) {
        0 => {}
        1 => chosen.push(".".to_string()),
        _ => {
            for _ in 0..1 + rng.below(3) {
                let name = rng.pick(top).clone();
                if !chosen.contains(&name) {
                    chosen.push(name);
                }
            }
        }
    }
    chosen
}

fn number(name: &str, default: u64) -> u64 {
    std::env::var(name)
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(default)
}

#[test]
fn random_listings_match_gnu_ls() {
    if !has_system_ls() || !system_ls_is_gnu() {
        eprintln!("skipping: {} is not GNU ls", ls_path());
        return;
    }
    let cases = number("EKA_DIFF_CASES", 0);
    if cases == 0 {
        eprintln!("skipping: set EKA_DIFF_CASES to run the random listings");
        return;
    }
    let seed = number("EKA_DIFF_SEED", 1);
    let newline = !gnu_prints_raw_newline();
    let (with_zero, with_width) = (ls_accepts("--zero"), ls_accepts("--sort=width"));
    let mut failures: Vec<String> = Vec::new();

    // EKA_DIFF_CASE=N repeats one case of a failed run
    let only = std::env::var("EKA_DIFF_CASE")
        .ok()
        .and_then(|v| v.parse::<u64>().ok());
    for case in 0..cases {
        if only.is_some_and(|n| n != case) {
            continue;
        }
        let mut rng = Rng::new(seed.wrapping_add(case.wrapping_mul(0x1000_0001)));
        let f = Fixture::new();
        let top = build_tree(&f, &mut rng, newline);
        if top.is_empty() {
            continue;
        }
        let mut args = random_options(&mut rng, with_zero, with_width);
        let names = operands(&mut rng, &top);
        if !names.is_empty() {
            args.push("--".to_string());
            args.extend(names);
        }
        let refs: Vec<&str> = args.iter().map(String::as_str).collect();

        for locale in ["C", "C.UTF-8"] {
            let env = [("LC_ALL", locale)];
            let (mine, theirs) = (eka_env(&f, &refs, &env), sys_ls_env(&f, &refs, &env));
            if mine.stdout != theirs.stdout || mine.status.code() != theirs.status.code() {
                failures.push(format!(
                    "seed {seed} case {case} LC_ALL={locale}: {refs:?}\n  eka ({:?}): {:?}\n  ls  ({:?}): {:?}\n  tree: {top:?}",
                    mine.status.code(),
                    text(&mine.stdout),
                    theirs.status.code(),
                    text(&theirs.stdout),
                ));
            }
        }
        if failures.len() >= 5 {
            break;
        }
    }
    assert!(
        failures.is_empty(),
        "differences from {} (EKA_DIFF_SEED={seed}):\n{}",
        ls_path(),
        failures.join("\n")
    );
}
