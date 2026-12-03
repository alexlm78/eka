//! Compares eka with the system `ls` on the same fixture trees.
//!
//! The reference is `/bin/ls`, or `$EKA_TEST_LS` (for example a GNU `gls` on
//! macOS). The BSD and GNU programs differ in places, so the flags that only
//! GNU has are checked only when the reference is GNU, and the long format is
//! compared exactly with GNU and after normalizing whitespace and the BSD
//! extras (`@`/`+` after the mode, 512-byte `total`) with BSD.

mod common;

use common::*;

/// GNU ls before 9.8 ends an OSC 8 hyperlink with BEL and newer ones with the
/// standard ST (`ESC \`), which is what eka writes. Turns the old form into
/// the new one so both can be compared. Names here never hold a raw BEL.
fn st_terminated(out: &[u8]) -> Vec<u8> {
    let mut fixed = Vec::with_capacity(out.len());
    for &byte in out {
        if byte == 0x07 {
            fixed.extend_from_slice(b"\x1b\\");
        } else {
            fixed.push(byte);
        }
    }
    fixed
}

/// Runs both programs on every argument list and reports every difference
fn assert_same(f: &Fixture, cases: &[&[&str]]) {
    let mut diffs = Vec::new();
    for args in cases {
        let (mine, theirs) = (eka(f, args), sys_ls(f, args));
        let theirs_out = if args.iter().any(|a| a.starts_with("--hyperlink")) {
            st_terminated(&theirs.stdout)
        } else {
            theirs.stdout.clone()
        };
        if mine.stdout != theirs_out {
            diffs.push(format!(
                "{args:?}\n  eka: {:?}\n  ls:  {:?}",
                text(&mine.stdout),
                text(&theirs_out)
            ));
        }
        if mine.status.success() != theirs.status.success() {
            diffs.push(format!(
                "{args:?}: exit eka {:?} vs ls {:?}",
                mine.status.code(),
                theirs.status.code()
            ));
        }
    }
    assert!(
        diffs.is_empty(),
        "differences from {}:\n{}",
        ls_path(),
        diffs.join("\n")
    );
}

/// Like `assert_same` for the column layouts. Older GNU coreutils (Ubuntu's)
/// need the columns to fit strictly inside the width (`total < width`), newer
/// ones accept an exact fit (`total <= width`), and eka follows the newer
/// rule. So the reference at width N may equal eka at width N or at N - 1.
/// Nothing else is allowed to differ.
fn assert_same_columns(f: &Fixture, cases: &[&[&str]]) {
    assert_same_columns_env(f, cases, &[]);
}

/// `assert_same_columns` with extra environment variables for both programs
fn assert_same_columns_env(f: &Fixture, cases: &[&[&str]], env: &[(&str, &str)]) {
    let mut diffs = Vec::new();
    for args in cases {
        let theirs = sys_ls_env(f, args, env);
        let theirs_out = if args.iter().any(|a| a.starts_with("--hyperlink")) {
            st_terminated(&theirs.stdout)
        } else {
            theirs.stdout.clone()
        };
        if eka_env(f, args, env).stdout == theirs_out {
            continue;
        }
        let mut narrower: Vec<String> = args.iter().map(|a| (*a).to_owned()).collect();
        if let Some(i) = narrower.iter().position(|a| a == "-w")
            && let Some(width) = narrower.get(i + 1).and_then(|w| w.parse::<usize>().ok())
            && width > 1
        {
            narrower[i + 1] = (width - 1).to_string();
        }
        let refs: Vec<&str> = narrower.iter().map(String::as_str).collect();
        if eka_env(f, &refs, env).stdout == theirs_out {
            continue;
        }
        diffs.push(format!(
            "{args:?}\n  eka: {:?}\n  ls:  {:?}",
            text(&eka_env(f, args, env).stdout),
            text(&theirs_out)
        ));
    }
    assert!(
        diffs.is_empty(),
        "differences from {}:\n{}",
        ls_path(),
        diffs.join("\n")
    );
}

macro_rules! need_ls {
    () => {
        if !has_system_ls() {
            eprintln!("skipping: {} not found", ls_path());
            return;
        }
    };
}

macro_rules! need_gnu {
    () => {
        need_ls!();
        if !system_ls_is_gnu() {
            eprintln!("skipping: {} is not GNU ls", ls_path());
            return;
        }
    };
}

/// Skips the test when the reference ls is too old to know the option
macro_rules! need_option {
    ($option:expr) => {
        if !ls_accepts($option) {
            eprintln!("skipping: {} has no {}", ls_path(), $option);
            return;
        }
    };
}

#[test]
fn short_formats_match() {
    need_ls!();
    assert_same(
        &standard_tree(),
        &[
            &["-1"],
            &["-1a"],
            &["-1A"],
            &["-1F"],
            &["-1p"],
            &["-1r"],
            &["-1aF"],
            &["-1Ar"],
            &["-1i"],
            &["-1d"],
            &["-1d", "sub", "link-dir", "a.txt"],
            &["-1", "a.txt"],
            &["-1", "sub"],
            &["-1", "empty-dir"],
            &["-1", "link-dir"],
            &["-1d", "link-dir"],
            &["-1", "sub", "a.txt"],
            &["-1", "a.txt", "sub", "empty-dir"],
        ],
    );
}

#[test]
fn recursive_listings_match() {
    need_ls!();
    let f = standard_tree();
    // several operands: both print every heading
    assert_same(
        &f,
        &[&["-1R", "sub", "empty-dir"], &["-1Rp", "sub", "empty-dir"]],
    );
    let single: &[&[&str]] = &[&["-1R"], &["-1AR"], &["-1R", "sub"], &["-1Rp"]];
    if system_ls_is_gnu() {
        assert_same(&f, single);
        return;
    }
    // BSD ls leaves out the heading of a lone operand; the rest is the same
    for args in single {
        let mine = text(&eka(&f, args).stdout);
        let body = mine.split_once('\n').map_or("", |(_, rest)| rest);
        assert!(
            mine.lines().next().is_some_and(|l| l.ends_with(':')),
            "{args:?}"
        );
        assert_eq!(body, text(&sys_ls(&f, args).stdout), "{args:?}");
    }
}

#[test]
fn sort_orders_match() {
    need_ls!();
    assert_same(
        &flat_tree(),
        &[
            &["-1S"],
            &["-1Sr"],
            &["-1t"],
            &["-1tr"],
            &["-1ut"],
            &["-1r"],
        ],
    );
}

#[test]
fn missing_operands_fail_like_ls() {
    need_ls!();
    let f = standard_tree();
    for args in [&["nope"][..], &["-1", "nope", "a.txt"], &["-l", "nope"]] {
        let (mine, theirs) = (eka(&f, args), sys_ls(&f, args));
        assert!(
            !mine.status.success() && !theirs.status.success(),
            "{args:?}"
        );
        // what can be listed still is
        assert_eq!(mine.stdout, theirs.stdout, "{args:?}");
        assert!(
            !mine.stderr.is_empty() && !theirs.stderr.is_empty(),
            "{args:?}"
        );
    }
}

/// Mode without the BSD `@`/`+`/`.` suffix, then the remaining fields with
/// their padding collapsed. `total` lines are dropped (512 vs 1024 bytes).
fn normalize(out: &str, inode: bool) -> Vec<String> {
    out.lines()
        .filter(|l| !l.starts_with("total "))
        .map(|line| {
            let mut fields = line.split_whitespace();
            let first = if inode {
                fields.next().unwrap_or("").to_owned()
            } else {
                String::new()
            };
            let mode = fields
                .next()
                .unwrap_or("")
                .trim_end_matches(['@', '+', '.']);
            let rest: Vec<&str> = fields.collect();
            format!("{first} {mode} {}", rest.join(" "))
        })
        .collect()
}

fn assert_long_same(f: &Fixture, cases: &[&[&str]]) {
    let gnu = system_ls_is_gnu();
    let mut diffs = Vec::new();
    for args in cases {
        let (mine, theirs) = (eka(f, args), sys_ls(f, args));
        let inode = args
            .iter()
            .any(|a| a.starts_with('-') && !a.starts_with("--") && a.contains('i'));
        // gls does not print the macOS extended-attribute marker
        let same = if gnu && !cfg!(target_os = "macos") {
            mine.stdout == theirs.stdout
        } else {
            normalize(&text(&mine.stdout), inode) == normalize(&text(&theirs.stdout), inode)
        };
        if !same {
            diffs.push(format!(
                "{args:?}\n  eka:\n{}\n  ls:\n{}",
                text(&mine.stdout),
                text(&theirs.stdout)
            ));
        }
    }
    assert!(
        diffs.is_empty(),
        "differences from {}:\n{}",
        ls_path(),
        diffs.join("\n")
    );
}

#[test]
fn long_format_matches() {
    need_ls!();
    // Operands avoid symlinks, whose mtime is "now" and could differ by a minute
    let operands = [
        "a.txt",
        "a1",
        "a10",
        "a2",
        "backup~",
        "big.bin",
        "c.rs",
        "with space",
        "empty-dir",
        "sub",
    ];
    let with = |flags: &'static str| -> Vec<&'static str> {
        let mut v = vec![flags];
        v.extend(operands);
        v
    };
    let (l, ln, li, lr, lt) = (
        with("-l"),
        with("-ln"),
        with("-li"),
        with("-lr"),
        with("-lS"),
    );
    assert_long_same(
        &standard_tree(),
        &[
            &l,
            &ln,
            &li,
            &lr,
            &lt,
            &["-ld", "sub", "empty-dir"],
            &["-l", "sub"],
        ],
    );
    assert_long_same(
        &flat_tree(),
        &[
            &["-l"],
            &["-lt"],
            &["-lS"],
            &["-lu"],
            &["-lut"],
            &["-ln"],
            &["-lr"],
            &["-l", "f_big"],
        ],
    );
}

#[test]
fn long_format_with_inodes_and_classification_matches() {
    need_ls!();
    assert_long_same(&flat_tree(), &[&["-li"], &["-lF"], &["-liF"]]);
}

// ------------------------------------------------------------ GNU only

fn hostile_tree() -> Fixture {
    let f = Fixture::new();
    for name in [
        // A name with a newline is covered by its own test: how GNU ls shows
        // it unescaped depends on the coreutils version.
        "evil\u{1b}[2J",
        "tab\tname",
        "with space",
        "plain",
        "a$b",
        "x*y",
        "~tilde",
        "#hash",
        "eq=x",
        "back\\slash",
        "dq\"x",
        "semi;colon",
        "paren(s)",
        "it's",
        "it's x",
        "it's \"x\"",
        "it's$y",
        "'",
    ] {
        f.file(name, 1, day(1));
    }
    f
}

#[test]
fn gnu_access_time_sort_matches() {
    need_gnu!();
    // BSD ls only uses the access time with -t or -l
    assert_same(&flat_tree(), &[&["-1u"], &["-1ur"], &["-1c"]]);
}

#[test]
fn gnu_sort_and_filter_options_match() {
    need_gnu!();
    assert_same(
        &standard_tree(),
        &[
            &["-1v"],
            &["-1vr"],
            &["-1X"],
            &["-1U"],
            &["-1", "--group-directories-first"],
            &["-1r", "--group-directories-first"],
            &["-1", "-I", "*.txt"],
            &["-1", "-I", "a?", "-I", "*.rs"],
            &["-1", "--hide=a*"],
            &["-1a", "--hide=a*"],
            &["-1A", "-I", ".*"],
            &["-1B"],
            &["-1", "--sort=size"],
            &["-1", "--sort=time"],
            &["-1", "--sort=version"],
            &["-1", "--sort=extension"],
            &["-1", "--sort=none"],
        ],
    );
}

#[test]
fn gnu_long_format_options_match() {
    need_gnu!();
    assert_same(
        &flat_tree(),
        &[
            &["-lh"],
            &["-lg"],
            &["-lo"],
            &["-lgo"],
            &["-lG"],
            &["-ls"],
            &["-lsh"],
            &["-lsi"],
            &["-l", "--block-size=K"],
            &["-l", "--block-size=100"],
            &["-s"],
            &["-1s"],
            &["-l", "--time-style=long-iso"],
            &["-l", "--time-style=iso"],
            &["-l", "--time-style=full-iso"],
            &["-l", "--time-style=+%Y/%m/%d"],
            &["-l", "--time-style=+new %H\nold %Y"],
            &["--full-time"],
            &["-l", "--time=atime"],
            &["-lt", "--time=atime"],
            &["-n"],
            &["-ln"],
            &["-lk"],
            &["-lA"],
        ],
    );
}

#[test]
fn gnu_layouts_match() {
    need_gnu!();
    let f = Fixture::new();
    for n in ["a", "bb", "ccc", "dd", "e", "ffff", "g", "hhhhh", "i", "jj"] {
        f.file(n, 1, day(1));
    }
    assert_same_columns(
        &f,
        &[
            &["-C", "-w", "20"],
            &["-C", "-w", "30"],
            &["-C", "-w", "80"],
            &["-C", "-w", "7"],
            &["-C", "-w", "1"],
            &["-x", "-w", "20"],
            &["-x", "-w", "30"],
            &["-x", "-w", "80"],
            &["-m", "-w", "20"],
            &["-m", "-w", "30"],
            &["-m", "-w", "80"],
            &["-C", "-w", "0"],
            &["-Cs", "-w", "30"],
            &["-Ci", "-w", "40"],
            &["-CF", "-w", "30"],
        ],
    );
}

#[test]
fn gnu_newline_in_a_name_is_escaped_like_gnu() {
    need_gnu!();
    let f = Fixture::new();
    f.file("line\nbreak", 1, day(1)).file("plain", 1, day(1));
    // Only the styles that escape it: with the others, GNU ls prints the
    // newline raw or as "?" depending on the coreutils version, and eka
    // always prints "?" so one entry cannot span two lines.
    assert_same(
        &f,
        &[
            &["-1", "--quoting-style=shell-escape"],
            &["-1", "--quoting-style=shell-escape-always"],
            &["-1", "--quoting-style=c"],
            &["-1", "--quoting-style=escape"],
            &["-1b"],
            &["-1Q"],
        ],
    );
}

#[test]
fn gnu_quoting_styles_match() {
    need_gnu!();
    let mut cases: Vec<Vec<&str>> = Vec::new();
    for style in [
        "literal",
        "shell",
        "shell-always",
        "shell-escape",
        "shell-escape-always",
        "c",
        "escape",
        "locale",
        "clocale",
    ] {
        cases.push(vec![
            "-1",
            Box::leak(format!("--quoting-style={style}").into_boxed_str()),
        ]);
    }
    for flags in ["-1b", "-1Q", "-1N", "-1q"] {
        cases.push(vec![flags]);
    }
    cases.push(vec!["-m", "-w", "60", "--quoting-style=shell-escape"]);
    cases.push(vec!["-l", "--quoting-style=shell-escape"]);
    let refs: Vec<&[&str]> = cases.iter().map(Vec::as_slice).collect();
    assert_same(&hostile_tree(), &refs);
    assert_same_columns(
        &hostile_tree(),
        &[&["-C", "-w", "60", "--quoting-style=shell-escape"]],
    );
}

#[test]
fn gnu_locale_quotes_match_in_a_utf8_locale() {
    need_gnu!();
    let f = hostile_tree();
    f.file("\u{2018}open", 1, day(1));
    f.file("close\u{2019}", 1, day(1));
    let env = [("LC_ALL", "C.UTF-8")];
    for style in ["locale", "clocale", "shell", "shell-escape-always", "c"] {
        let option = format!("--quoting-style={style}");
        let args = ["-1", option.as_str()];
        let (mine, theirs) = (eka_env(&f, &args, &env), sys_ls_env(&f, &args, &env));
        assert_eq!(text(&mine.stdout), text(&theirs.stdout), "{style}");
    }
}

#[test]
fn gnu_quoting_of_symlink_targets_and_headings_matches() {
    need_gnu!();
    let f = Fixture::new();
    f.dir("d e")
        .file("d e/f g", 1, day(1))
        .link("t\u{1b}t", "ln");
    assert_same(
        &f,
        &[
            &["-R", "--quoting-style=shell-escape"],
            &["-R", "-Q"],
            &["-R", "-b"],
            &["-1", "d e", "--quoting-style=shell-escape"],
        ],
    );
}

#[test]
fn device_numbers_match_ls() {
    // BSD ls prints the device number in hex, so only GNU is a reference
    if !has_system_ls() || !system_ls_is_gnu() {
        return;
    }
    let f = hostile_tree();
    // Fields: mode links owner group major, minor ...
    let numbers = |out: &std::process::Output| {
        let line = text(&out.stdout);
        let fields: Vec<&str> = line.split_whitespace().collect();
        (fields[4].to_string(), fields[5].to_string())
    };
    for dev in ["/dev/null", "/dev/zero"] {
        let args = ["-l", dev];
        assert_eq!(
            numbers(&eka(&f, &args)),
            numbers(&sys_ls(&f, &args)),
            "{dev}"
        );
    }
}

#[test]
fn birth_time_matches_ls() {
    need_gnu!();
    let f = standard_tree();
    // The year hides the sub-second birth time, which differs per run
    assert_same(
        &f,
        &[
            &["-l", "--time=birth", "--time-style=+%Y"],
            &["-l", "--time=creation", "--time-style=+%Y"],
            &["-1t", "--time=birth"],
            &["-1", "--sort=time", "--time=birth"],
        ],
    );
}

#[test]
fn gnu_link_target_colors_match() {
    need_gnu!();
    let f = standard_tree();
    // `mi` and `ln=target` change how the name and the target are painted
    for ls_colors in [
        "di=34:ln=36:or=31:ex=32:*.rs=33",
        "di=34:ln=36:or=31:mi=41:*.rs=33",
        "di=34:ln=target:or=31:*.rs=33",
        "di=34:ln=target:or=31:mi=41:*.rs=33",
    ] {
        let env = [("LS_COLORS", ls_colors)];
        let args = ["-l", "--color=always", "link-ok", "link-dir", "link-broken"];
        let (mine, theirs) = (eka_env(&f, &args, &env), sys_ls_env(&f, &args, &env));
        // GNU resets the color (`ESC[0m`) before the first colored name of a
        // listing; the reset changes nothing on screen and eka omits it
        let strip = |out: &std::process::Output| text(&out.stdout).replace("\x1b[0m\x1b[", "\x1b[");
        assert_eq!(strip(&mine), strip(&theirs), "LS_COLORS={ls_colors}");
    }
}

#[test]
fn gnu_long_format_classifies_link_targets() {
    need_gnu!();
    assert_same(
        &standard_tree(),
        &[
            &["-lF", "link-dir", "link-ok", "link-broken"],
            &["-l", "--file-type", "link-dir", "link-ok", "link-broken"],
            &["-lp", "link-dir", "link-ok"],
            &["-l", "--indicator-style=slash", "link-dir", "link-ok"],
            &["-lF"],
        ],
    );
}

#[test]
fn gnu_author_matches() {
    need_gnu!();
    assert_same(
        &standard_tree(),
        &[
            &["-l", "--author"],
            &["-lo", "--author"],
            &["-lg", "--author"],
            &["-log", "--author"],
            &["-lG", "--author"],
            &["-ln", "--author"],
            &["-1", "--author"],
            &["-lhs", "--author"],
        ],
    );
}

#[test]
fn gnu_sort_width_matches() {
    need_gnu!();
    need_option!("--sort=width");
    assert_same(
        &standard_tree(),
        &[
            &["-1", "--sort=width"],
            &["-1r", "--sort=width"],
            &["-1a", "--sort=width"],
            &["-l", "--sort=width"],
            &["-1Q", "--sort=width"],
            &["-1", "--sort=width", "--quoting-style=shell-always"],
            &["-1", "--sort=width", "--quoting-style=shell"],
            &["-1S", "--sort=width"],
            &["-1", "--sort=width", "-S"],
            &["-1", "--sort=wid"],
            &["-m", "--sort=width"],
        ],
    );
}

#[test]
fn gnu_zero_matches() {
    need_gnu!();
    need_option!("--zero");
    let f = standard_tree();
    assert_same(
        &f,
        &[
            &["--zero"],
            &["--zero", "-1"],
            &["--zero", "-l"],
            &["--zero", "-lh", "-s"],
            &["--zero", "-m"],
            &["--zero", "-R"],
            &["--zero", "-lR"],
            &["--zero", "-sR"],
            &["--zero", "-F"],
            &["--zero", "-d", "."],
            &["--zero", "a1", "a2"],
            &["--zero", "sub", "empty-dir"],
            &["--zero", "-Q"],
            &["-Q", "--zero"],
            &["--zero", "-b"],
            &["--zero", "-q"],
            &["-q", "--zero"],
            &["--zero", "--quoting-style=shell"],
            &["--quoting-style=shell", "--zero"],
        ],
    );
    assert_same_columns(
        &f,
        &[
            &["--zero", "-C"],
            &["--zero", "-x"],
            &["--zero", "-C", "-w", "30"],
            &["--zero", "-x", "-w", "30"],
        ],
    );
}

#[test]
fn gnu_zero_prints_a_newline_in_a_name_as_it_is() {
    need_gnu!();
    need_option!("--zero");
    let f = Fixture::new();
    f.file("two\nlines", 1, day(1));
    f.file("tab\tname", 1, day(1));
    f.file("plain", 1, day(1));
    assert_same(&f, &[&["--zero"], &["--zero", "-l"], &["--zero", "-q"]]);
}

#[test]
fn gnu_hyperlinks_match() {
    need_gnu!();
    let f = standard_tree();
    assert_same(
        &f,
        &[
            &["--hyperlink=always", "-1"],
            &["--hyperlink", "-1"],
            &["--hyperlink=yes", "-1"],
            &["--hyperlink=force", "-1"],
            &["--hyperlink=auto", "-1"],
            &["--hyperlink=tty", "-1"],
            &["--hyperlink=never", "-1"],
            &["--hyperlink=none", "-1"],
            &["--hyperlink=always", "-l"],
            &["--hyperlink=always", "-lF"],
            &["--hyperlink=always", "-R"],
            &["--hyperlink=always", "-Q", "-1"],
            &["--hyperlink=always", "-m"],
            &["--hyperlink=always", "-d", "."],
            &["--hyperlink=always", "-1", "sub", "link-dir", "a1"],
            &["--hyperlink=always", "-lL", "link-ok"],
            &["--hyperlink=always", "-lR", "sub"],
        ],
    );
    assert_same_columns(&f, &[&["--hyperlink=always", "-C", "-w", "40"]]);
    if ls_accepts("--zero") {
        assert_same(&f, &[&["--hyperlink=always", "-1", "--zero"]]);
    }
    // Hyperlinks go inside the color escapes (GNU also emits a reset before
    // the first colored name, which eka omits)
    let env = [("LS_COLORS", "di=34:ln=36:or=31")];
    let args = [
        "--hyperlink=always",
        "--color=always",
        "-l",
        "link-ok",
        "link-broken",
    ];
    let strip = |out: &std::process::Output| {
        text(&st_terminated(&out.stdout)).replace("\x1b[0m\x1b[", "\x1b[")
    };
    let (mine, theirs) = (eka_env(&f, &args, &env), sys_ls_env(&f, &args, &env));
    assert_eq!(strip(&mine), strip(&theirs));
}

#[test]
fn gnu_hyperlinks_encode_special_names_like_ls() {
    need_gnu!();
    let f = Fixture::new();
    for name in [
        "a b",
        "a:b",
        "a,b",
        "a+b",
        "a@b",
        "a%b",
        "a'b",
        "a~b",
        "a#b",
        "a&b",
        "a=b",
        "a(b",
        "x_y-z",
        "caf\u{e9}",
        "t\tn",
    ] {
        f.file(name, 1, day(1));
    }
    f.link("nowhere", "broken");
    // A UTF-8 locale, where GNU does not escape the accented letter
    let env = [("LC_ALL", "C.UTF-8")];
    let cases: [&[&str]; 2] = [
        &["--hyperlink=always", "-1b"],
        &["--hyperlink=always", "-l", "-b"],
    ];
    for args in cases {
        let (mine, theirs) = (eka_env(&f, args, &env), sys_ls_env(&f, args, &env));
        assert_eq!(
            text(&mine.stdout),
            text(&st_terminated(&theirs.stdout)),
            "{args:?}"
        );
    }
}

#[test]
fn gnu_columns_use_the_display_width_of_wide_and_combining_characters() {
    need_gnu!();
    let f = Fixture::new();
    for (i, name) in [
        "日本語",
        "日本人",
        "한글",
        "ａｂ",
        "e\u{301}",
        "caf\u{e9}",
        "plain",
        "abc",
        "z",
    ]
    .iter()
    .enumerate()
    {
        f.file(name, 1, day(i as i64 + 1));
    }
    let env = [("LC_ALL", "C.UTF-8")];
    let mut cases: Vec<&[&str]> = vec![
        &["-C", "-w", "30"],
        &["-x", "-w", "30"],
        &["-C", "-w", "20"],
        &["-m", "-w", "30"],
        &["-C", "-F", "-w", "30"],
    ];
    if ls_accepts("--sort=width") {
        cases.push(&["-1", "--sort=width"]);
    }
    assert_same_columns_env(&f, &cases, &env);
}

#[test]
fn gnu_time_window_and_future_dates_match() {
    need_gnu!();
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs() as i64;
    let six_months = 31_556_952 / 2;
    let day_secs = 86_400;
    let f = Fixture::new();
    // a day either side of the six-month cut, so the test does not depend on
    // the second it runs in
    f.file("inside", 1, now - six_months + day_secs);
    f.file("outside", 1, now - six_months - day_secs);
    f.file("yesterday", 1, now - day_secs);
    f.file("soon", 1, now + 3_600);
    f.file("next-year", 1, now + 365 * day_secs);
    f.file("far-future", 1, now + 200 * 365 * day_secs);
    f.file("before-1970", 1, -day_secs * 400);
    f.file("epoch", 1, 0);
    let styles = ["locale", "iso", "long-iso", "full-iso", "+%Y|%b"];
    for tz in [
        "UTC",
        "America/Mexico_City",
        "Asia/Kolkata",
        "Pacific/Auckland",
    ] {
        let env = [("TZ", tz), ("LC_ALL", "C")];
        for style in styles {
            let style = format!("--time-style={style}");
            let args = ["-l", style.as_str()];
            let (mine, theirs) = (eka_env(&f, &args, &env), sys_ls_env(&f, &args, &env));
            assert_eq!(text(&mine.stdout), text(&theirs.stdout), "{tz} {args:?}");
        }
    }
}

#[test]
fn gnu_c_locale_escapes_names_above_ascii() {
    need_gnu!();
    let f = Fixture::new();
    for (i, name) in [
        "plain",
        "caf\u{e9}",
        "\u{65e5}\u{672c}",
        "x y \u{e9}",
        "e\u{301}",
        "\u{1f600}",
        "\u{fc}'s",
    ]
    .iter()
    .enumerate()
    {
        f.file(name, 1, day(i as i64 + 1));
    }
    for locale in ["C", "POSIX"] {
        let env = [("LC_ALL", locale)];
        let mut cases: Vec<&[&str]> = vec![
            &["-1"],
            &["-q"],
            &["-b"],
            &["-Q"],
            &["-N"],
            &["-m"],
            &["-lq"],
            &["--quoting-style=shell"],
            &["--quoting-style=shell-always"],
            &["--quoting-style=shell-escape"],
            &["--quoting-style=shell-escape-always"],
            &["--quoting-style=c"],
            &["--quoting-style=escape"],
            &["--quoting-style=locale"],
            &["--quoting-style=clocale"],
        ];
        if ls_accepts("--sort=width") {
            cases.push(&["--sort=width"]);
        }
        for args in cases {
            let (mine, theirs) = (eka_env(&f, args, &env), sys_ls_env(&f, args, &env));
            assert_eq!(
                text(&mine.stdout),
                text(&theirs.stdout),
                "{locale} {args:?}"
            );
        }
        // The bytes above ASCII have no width, which shows in the padding. The
        // line is wide enough for one row: GNU before 9.8 gives every column,
        // the last too, at least 3 cells, and splits the row at 30.
        assert_same_columns_env(&f, &[&["-C", "-w", "200"], &["-x", "-w", "200"]], &env);
    }
}

#[test]
fn gnu_shell_escape_opens_with_a_quote_before_an_escape() {
    need_gnu!();
    let f = Fixture::new();
    for (i, name) in ["\n", "\tz", "x\n", "\u{1b}[2J", "it's\n"]
        .iter()
        .enumerate()
    {
        f.file(name, 1, day(i as i64 + 1));
    }
    let env = [("LC_ALL", "C.UTF-8")];
    for style in ["shell-escape", "shell-escape-always"] {
        let style = format!("--quoting-style={style}");
        let args = [style.as_str()];
        let (mine, theirs) = (eka_env(&f, &args, &env), sys_ls_env(&f, &args, &env));
        assert_eq!(text(&mine.stdout), text(&theirs.stdout), "{args:?}");
    }
}

#[test]
fn gnu_number_columns_include_the_directory_operands() {
    need_gnu!();
    let f = Fixture::new();
    f.file("small", 3, day(1)).file("big", 123_456, day(2));
    // a directory with many entries has a larger link count and size than the
    // files listed beside it, and GNU widens the file rows for it
    f.dir("many");
    for i in 0..12 {
        f.dir(&format!("many/s{i}"));
    }
    f.dir("few");
    f.file("many/inner", 1, day(3)).file("few/inner", 1, day(3));
    f.link("small", "link");
    assert_same(
        &f,
        &[
            &["-l", "small", "many"],
            &["-l", "many", "small"],
            &["-l", "small", "many", "few"],
            &["-l", "small", "big", "many"],
            &["-l", "link", "many"],
            &["-lh", "small", "many"],
            &["-li", "small", "many"],
            &["-ls", "small", "many"],
            &["-lsi", "big", "small", "many", "few"],
            &["-s", "small", "many"],
            &["-si", "small", "many"],
            &["-sC", "-w", "40", "small", "big", "many"],
            &["-lR", "small", "many"],
            &["-lS", "small", "many"],
            &["-ln", "small", "many"],
            &["-lg", "small", "many"],
            &["-lo", "small", "many"],
            // with -d the directories are files, and count the same
            &["-ld", "small", "many"],
            &["-l", "many"],
            &["-l", "small"],
        ],
    );
}

#[test]
fn gnu_dereference_reports_links_it_cannot_follow() {
    need_gnu!();
    let f = standard_tree();
    f.link("nowhere", "sub/inner-broken");
    assert_same(
        &f,
        &[
            &["-L"],
            &["-L", "-1"],
            &["-LF"],
            &["-Lp"],
            &["-lL"],
            &["-lL", "--author"],
            &["-ilL"],
            &["-slL"],
            &["-LR"],
            &["-lLR"],
            &["-lL", "sub"],
            &["-lL", "link-dir"],
            &["-lL", "link-ok", "link-broken"],
            &["-L", "link-broken"],
            &["-lL", "link-broken"],
            &["-lH", "link-broken"],
            &["-lH", "link-dir"],
            &["-Ld", "link-broken"],
            &["-lLd", "link-ok"],
        ],
    );
    // a broken operand is a serious problem (2), a broken entry a minor one (1)
    for (args, code) in [
        (&["-lL"][..], 1),
        (&["-LF"][..], 1),
        (&["-L"][..], 0),
        (&["-lL", "link-broken"][..], 2),
        (&["-lL", "sub"][..], 1),
    ] {
        let mine = eka(&f, args);
        let theirs = sys_ls(&f, args);
        assert_eq!(mine.status.code(), Some(code), "eka {args:?}");
        assert_eq!(theirs.status.code(), Some(code), "ls {args:?}");
    }
}

#[test]
fn gnu_format_and_indicator_options_match() {
    need_ls!();
    if !system_ls_is_gnu() {
        return;
    }
    assert_same(
        &standard_tree(),
        &[
            &["--format=single-column"],
            &["--format=commas", "-w", "40"],
            &["--format=across", "-w", "40"],
            &["--format=horizontal", "-w", "40"],
            &["--format=vertical", "-w", "40"],
            &["--file-type", "-1"],
            &["--indicator-style=file-type", "-1"],
            &["--indicator-style=slash", "-1"],
            &["--indicator-style=none", "-1"],
        ],
    );
    assert_long_same(
        &standard_tree(),
        &[
            &["--format=long", "a.txt", "big.bin"],
            &["-l", "--si", "a.txt", "big.bin"],
            &["-lh", "--si", "big.bin"],
            &["-ls", "--si", "big.bin"],
        ],
    );
}

/// Runs `program` in the fixture under a UTF-8 locale
fn in_locale(program: &str, f: &Fixture, args: &[&str]) -> String {
    let mut cmd = std::process::Command::new(program);
    cmd.current_dir(f.root())
        .args(args)
        .env_clear()
        .env("LC_ALL", "en_US.UTF-8")
        .env("TZ", "UTC");
    text(&cmd.output().unwrap().stdout)
}

#[test]
fn gnu_locale_sort_order_matches() {
    need_ls!();
    if !system_ls_is_gnu() {
        return;
    }
    let f = Fixture::new();
    for name in [
        "a", "B", "c", "é", "e", "ñ", "n", "_x", ".h", "1", "10", "2", "a_b", "a-b", "a.b", "ab",
        "ab~", "Zed", "zed.txt", "b.tar.gz",
    ] {
        f.file(name, 1, day(1));
    }
    // Without the locale installed GNU ls sorts bytewise: nothing to compare
    if in_locale(&ls_path(), &f, &["-1A"]) == text(&sys_ls(&f, &["-1A"]).stdout) {
        return;
    }
    for args in [&["-1A"][..], &["-1Ar"], &["-1AX"], &["-1AS"], &["-1At"]] {
        assert_eq!(
            in_locale(EKA, &f, args),
            in_locale(&ls_path(), &f, args),
            "{args:?}"
        );
    }
}

#[test]
fn gnu_last_option_wins() {
    need_ls!();
    if !system_ls_is_gnu() {
        return;
    }
    assert_same(
        &standard_tree(),
        &[
            &["-vX"],
            &["-Xv"],
            &["-tS"],
            &["-St"],
            &["-Ut"],
            &["-tU"],
            &["-fS"],
            // -Sf is not compared: unsorted, GNU lists . and .. where readdir
            // returns them, and Rust's read_dir hides that position
            &["-1", "-C", "-w", "40"],
            &["-C", "-1", "-w", "40"],
            &["-x", "-C", "-w", "40"],
            &["-m", "-C", "-w", "40"],
            &["-C", "-m", "-w", "40"],
            &["-F", "-p"],
            &["-p", "-F"],
            &["-F", "--file-type"],
            &["--file-type", "-F"],
            &["--indicator-style=none", "-F"],
            &["-F", "--indicator-style=none"],
            &["-a", "-A"],
            &["-A", "-a"],
            &["-aa"],
            &["-1", "-1"],
            &["-Q", "-b"],
            &["-b", "-Q"],
            &["-N", "-Q"],
            &["-Q", "-N"],
            &["-u", "-c"],
            &["-c", "-u"],
            &["-t", "-u"],
        ],
    );
    assert_long_same(
        &standard_tree(),
        &[
            &["-l", "-1", "a.txt", "big.bin"],
            &["-1", "-l", "a.txt", "big.bin"],
            &["-l", "-m", "-w", "80", "a.txt", "big.bin"],
            &["-m", "-l", "a.txt", "big.bin"],
            &["-n", "-1", "a.txt", "big.bin"],
            &["-l", "-h", "-k", "big.bin"],
            &["-l", "-k", "-h", "big.bin"],
            &["-l", "-h", "--si", "big.bin"],
            &["-l", "--si", "-h", "big.bin"],
            &["-l", "-h", "--block-size=1", "big.bin"],
            &["-l", "--block-size=1", "-h", "big.bin"],
            &["-lu", "-c", "a.txt", "big.bin"],
            &["-lc", "-u", "a.txt", "big.bin"],
        ],
    );
}

/// What a command line that ls refuses prints, with the program name taken out
fn refusal(output: &std::process::Output, program: &str) -> (Option<i32>, String) {
    let basename = std::path::Path::new(program)
        .file_name()
        .map_or_else(String::new, |n| n.to_string_lossy().into_owned());
    let stderr = text(&output.stderr)
        .replace(program, "PROG")
        .replace(&basename, "PROG");
    (output.status.code(), stderr)
}

#[test]
fn gnu_command_line_errors_read_the_same() {
    need_gnu!();
    let f = standard_tree();
    let eka_path = env!("CARGO_BIN_EXE_eka");
    let gnu_path = ls_path();
    for args in [
        &["--bogus"][..],
        &["--bogus=1"],
        &["-z"],
        &["-V"],
        &["-lz"],
        &["-w", "abc"],
        &["-w", "-1"],
        &["-T", "abc"],
        &["-I"],
        &["--ignore"],
        &["--sort=foo"],
        &["--sort=n"],
        &["--sort="],
        &["--format=foo"],
        &["--color=foo"],
        &["--indicator-style=x"],
        &["--time=x"],
        &["--hyperlink=x"],
        &["-l", "--time-style=foo"],
        &["--block-size=zz"],
        &["--block-size="],
        &["--block-size=K2"],
    ] {
        let gnu = sys_ls(&f, args);
        if args[0] == "--hyperlink=x" && gnu.status.success() {
            continue; // before coreutils 8.28 there was no such option
        }
        let ours = eka(&f, args);
        assert_eq!(
            refusal(&ours, eka_path),
            refusal(&gnu, &gnu_path),
            "{args:?}"
        );
    }
    // GNU ls may list more styles than eka does (`c-maybe`): compare the lead
    let args = ["--quoting-style=x"];
    let theirs = refusal(&sys_ls(&f, &args), &gnu_path);
    let ours = refusal(&eka(&f, &args), eka_path);
    assert_eq!(theirs.0, ours.0);
    assert_eq!(theirs.1.lines().next(), ours.1.lines().next());
    // the time style is checked only for a long listing
    assert!(sys_ls(&f, &["--time-style=foo"]).status.success());
    assert!(eka(&f, &["--time-style=foo"]).status.success());
}

#[test]
fn gnu_uninstalled_locale_falls_back_to_c() {
    need_gnu!();
    let f = Fixture::new();
    for (i, name) in ["b", "caf\u{e9}", "B", "\u{e4}x"].iter().enumerate() {
        f.file(name, 1, day(i as i64 + 1));
    }
    let env = [("LC_ALL", "zz_ZZ.UTF-8")];
    for args in [&["-q"][..], &["-b"], &["-Q"], &["-1"], &["-C", "-w", "200"]] {
        let gnu = sys_ls_env(&f, args, &env);
        let ours = eka_env(&f, args, &env);
        assert_eq!(text(&ours.stdout), text(&gnu.stdout), "{args:?}");
    }
}

#[test]
fn gnu_version_sort_follows_filevercmp() {
    need_gnu!();
    let f = Fixture::new();
    let names = [
        "a",
        "-D_",
        "_x",
        "B",
        "b",
        "a1",
        "a01",
        "a2",
        "a10",
        "a1.txt",
        "a1.tar.gz",
        "a1.tar",
        "a~",
        "a1~",
        "a.b",
        "a-b",
        "a_b",
        "v1.2",
        "v1.10",
        "v1.2.3",
        ".hidden",
        ".h1",
        ".h10",
        "..x",
        "1",
        "01",
        "001",
        "10",
        "9",
        "x9y",
        "x10y",
        "x9",
        "z.TXT",
        "z.txt",
        "~t",
        "#h",
    ];
    for (i, name) in names.iter().enumerate() {
        f.file(name, 1, day(i as i64));
    }
    assert_same(
        &f,
        &[
            &["-v"],
            &["-vr"],
            &["-va"],
            &["-1v", "--", "a", "-D_", "a1", "a01", "_x", "B"],
            &["-vr", "--", "a", "-D_", "a1", "a01", "_x", "B"],
        ],
    );
}

#[test]
fn gnu_zero_is_one_entry_per_line_unless_a_format_follows() {
    need_gnu!();
    need_option!("--zero");
    let f = standard_tree();
    assert_same(
        &f,
        &[
            &["--zero"],
            &["-C", "--zero"],
            &["--zero", "-C"],
            &["-x", "--zero"],
            &["-m", "--zero"],
            &["--zero", "-m"],
            &["-l", "--zero"],
            &["--zero", "-l"],
            &["-F", "--zero", "-C"],
        ],
    );
}

#[test]
fn gnu_indicator_characters_in_names_are_escaped_or_quoted() {
    need_gnu!();
    let f = Fixture::new();
    for (i, name) in ["a*", "b@", "c|", "d=", "e>", "f#", "g%", "h^"]
        .iter()
        .enumerate()
    {
        f.file(name, 1, day(i as i64));
    }
    let mut cases: Vec<Vec<String>> = Vec::new();
    for indicator in ["-F", "--file-type", "-p", "--indicator-style=slash", "-1"] {
        for style in [
            "c",
            "escape",
            "locale",
            "clocale",
            "shell",
            "shell-always",
            "shell-escape",
            "literal",
        ] {
            cases.push(vec![
                "-1".into(),
                indicator.into(),
                format!("--quoting-style={style}"),
            ]);
        }
    }
    let refs: Vec<Vec<&str>> = cases
        .iter()
        .map(|c| c.iter().map(String::as_str).collect())
        .collect();
    let slices: Vec<&[&str]> = refs.iter().map(Vec::as_slice).collect();
    assert_same(&f, &slices);
}

#[test]
fn gnu_names_unreachable_with_dereference_are_reported_as_gnu_does() {
    need_gnu!();
    let f = Fixture::new();
    f.link("nowhere", "top")
        .dir("d/e")
        .link("nowhere", "d/e/deep");
    let (eka_path, gnu_path) = (env!("CARGO_BIN_EXE_eka"), ls_path());
    for args in [
        &["-L"][..],
        &["-RL"],
        &["-L", "."],
        &["-L", "./"],
        &["-RL", "d"],
        &["-L", "top"],
    ] {
        let (ours, theirs) = (eka(&f, args), sys_ls(&f, args));
        assert_eq!(
            refusal(&ours, eka_path),
            refusal(&theirs, &gnu_path),
            "{args:?}"
        );
    }
}

#[test]
fn gnu_alignment_details_match() {
    need_gnu!();
    let f = Fixture::new();
    f.file("a", 0, day(1))
        .file("b", 5000, day(2))
        .file("c", 100_000, day(3))
        .file("d e", 1, day(4))
        .dir("dir one")
        .dir("dir")
        .link("dir", "link")
        .link("nowhere", "broken");
    // -m does not pad the numbers; --sort=width counts the room an unquoted
    // name gets for alignment; a quoted directory operand makes the files among
    // the operands line up, and -p marks a link target only with
    // --group-directories-first
    assert_same(
        &f,
        &[
            &["-m", "-s"],
            &["-m", "-si"],
            &["-m", "-s", "--quoting-style=shell-always"],
            &["--sort=width", "-1", "--quoting-style=shell"],
            &["--sort=width", "-C", "-w", "100", "--quoting-style=shell"],
            &["--sort=width", "-o", "--quoting-style=shell"],
            &["--sort=width", "-or", "--quoting-style=shell"],
            &["-l", "--quoting-style=shell", "--", "a", "dir one"],
            &["-C", "--quoting-style=shell", "--", "a", "dir one"],
            &["-lp", "link"],
            &["-lp", "--group-directories-first"],
            &["-lF", "link"],
        ],
    );
}

#[test]
fn gnu_dereference_inode_and_classify_operands_match() {
    need_gnu!();
    let f = Fixture::new();
    f.file("f", 1, day(1))
        .dir("d")
        .link("f", "l")
        .link("d", "ld")
        .link("nowhere", "broken");
    // -L shows the inode of the target, -F (but not -p or --file-type) lists a
    // link to a directory as itself, and a heading does not escape the
    // indicator characters
    assert_same(
        &f,
        &[
            &["-iL"],
            &["-iL", "--", "l", "ld"],
            &["-F", "ld"],
            &["--file-type", "ld"],
            &["-p", "ld"],
            &["-F", "--", "ld", "l"],
        ],
    );
    let g = Fixture::new();
    g.dir("star*")
        .file("star*/a", 1, day(1))
        .file("x", 1, day(2));
    assert_same(
        &g,
        &[
            &["-R", "--file-type", "-b"],
            &["-R", "-F", "--quoting-style=c"],
            &["-R", "-F", "--quoting-style=shell-escape"],
        ],
    );
}

#[test]
fn gnu_context_column_matches() {
    need_gnu!();
    let f = Fixture::new();
    f.file("a", 1, day(1));
    f.file("longer name", 2000, day(2));
    f.dir("d");
    f.link("a", "l");
    f.link("nowhere", "broken");
    assert_same(
        &f,
        &[
            &["-Z"],
            &["--context"],
            &["-lZ"],
            &["-lZG"],
            &["-lZgo"],
            &["-lZ", "--author"],
            &["-ZL"],
            &["-lZL"],
            &["-Zm"],
            &["-Zis1"],
            &["-lZis"],
            &["-Zx", "-w", "100000"],
            &["-ZC", "-w", "100000"],
            &["-Z", "--zero"],
        ],
    );
}

/// Names that are special only to some of the styles: a control character that
/// is not a tab or a newline, a backslash, a double quote, the indicators
fn control_tree() -> Fixture {
    let f = Fixture::new();
    for (i, name) in [
        "plain",
        "a\u{1}b",
        "a\u{7f}b",
        "a\u{1} b",
        "a\u{1}'b",
        "a\u{1}\\b",
        "back\\slash",
        "say \"hi\"",
        "a b",
        "it's",
        "star*",
        "at@",
        "#hash",
        "~tilde",
        "caf\u{e9}",
        "\u{65e5}\u{672c}",
        "x\u{1b}[31m",
    ]
    .iter()
    .enumerate()
    {
        f.file(name, 1, day(i as i64 + 1));
    }
    f.dir("d\u{1}ir");
    f
}

#[test]
fn gnu_shell_style_leaves_a_control_character_bare() {
    need_gnu!();
    let f = control_tree();
    let mut cases: Vec<Vec<&str>> = Vec::new();
    for style in ["shell", "shell-escape"] {
        let option: &'static str = Box::leak(format!("--quoting-style={style}").into_boxed_str());
        for extra in [
            None,
            Some("-q"),
            Some("--show-control-chars"),
            Some("-F"),
            Some("-p"),
        ] {
            let mut args = vec!["-1", option];
            args.extend(extra);
            cases.push(args);
        }
    }
    let refs: Vec<&[&str]> = cases.iter().map(Vec::as_slice).collect();
    for locale in ["C", "C.UTF-8"] {
        let env = [("LC_ALL", locale)];
        for args in &refs {
            let (mine, theirs) = (eka_env(&f, args, &env), sys_ls_env(&f, args, &env));
            assert_eq!(
                text(&mine.stdout),
                text(&theirs.stdout),
                "{locale} {args:?}"
            );
        }
    }
}

#[test]
fn gnu_c_maybe_quotes_only_when_it_has_to_escape() {
    need_gnu!();
    need_option!("--quoting-style=c-maybe");
    let f = control_tree();
    let cases: Vec<Vec<&str>> = [
        vec![],
        vec!["-q"],
        vec!["-b"],
        vec!["-F"],
        vec!["--file-type"],
        vec!["-p"],
        vec!["-l"],
        vec!["-R"],
        vec!["-m", "-w", "100000"],
    ]
    .into_iter()
    .map(|mut extra| {
        let mut args = vec!["-1", "--quoting-style=c-maybe"];
        args.append(&mut extra);
        args
    })
    .collect();
    let refs: Vec<&[&str]> = cases.iter().map(Vec::as_slice).collect();
    for locale in ["C", "C.UTF-8"] {
        let env = [("LC_ALL", locale)];
        for args in &refs {
            let (mine, theirs) = (eka_env(&f, args, &env), sys_ls_env(&f, args, &env));
            assert_eq!(
                text(&mine.stdout),
                text(&theirs.stdout),
                "{locale} {args:?}"
            );
        }
    }
    // the style name is accepted as GNU lists it
    let args = ["--quoting-style=bogus"];
    let (mine, theirs) = (eka(&f, &args), sys_ls(&f, &args));
    assert_eq!(mine.status.code(), theirs.status.code());
}

#[test]
fn gnu_time_style_formats_match() {
    need_gnu!();
    let f = Fixture::new();
    // a second with nanoseconds, a date before 1970, a leap day and a winter and
    // a summer one, so the zone names and the day and week numbers differ
    for (i, secs) in [
        1_700_000_000,
        -86_400 * 400,
        1_709_769_005,
        1_720_000_000,
        951_782_400,
    ]
    .iter()
    .enumerate()
    {
        f.file(&format!("f{i}"), 1, *secs);
    }
    let mut formats: Vec<String> = Vec::new();
    for conversion in "aAbBcCdDeFgGhHIjklmMNpPrRsSTuUVwWxXyYzZ%".chars() {
        formats.push(format!("%{conversion}"));
    }
    for flag in ["-", "_", "0", "^", "#"] {
        for conversion in "aAbBCdeHjmpyYF".chars() {
            formats.push(format!("%{flag}{conversion}"));
            formats.push(format!("%{flag}4{conversion}"));
        }
    }
    for other in [
        "%3N",
        "%-N",
        "%10Y",
        "%12F",
        "%:z",
        "%::z",
        "%:::z",
        "%Ez",
        "%Od",
        "%Q",
        "%i",
        "%",
        "x%Zy",
        "%a %b %e %T %Y",
        "%G-%V",
        "new %H:%M\nold %Y",
    ] {
        formats.push(other.to_string());
    }
    for tz in [
        "UTC",
        "America/Mexico_City",
        "Asia/Kolkata",
        "America/St_Johns",
    ] {
        let env = [("TZ", tz), ("LC_ALL", "C")];
        for format in &formats {
            let style = format!("--time-style=+{format}");
            let args = ["-l", style.as_str()];
            let (mine, theirs) = (eka_env(&f, &args, &env), sys_ls_env(&f, &args, &env));
            assert_eq!(text(&mine.stdout), text(&theirs.stdout), "{tz} {format:?}");
        }
    }
}

#[test]
fn gnu_ambiguous_long_options_read_the_same() {
    need_gnu!();
    let f = standard_tree();
    let eka_path = env!("CARGO_BIN_EXE_eka");
    let gnu_path = ls_path();
    for arg in [
        "--al", "--almost", "--r", "--re", "--ig", "--ig=a", "--hid", "--tim", "--co", "--di",
        "--dir", "--dired", "--s", "--si", "--h", "--no", "--q", "--f", "--fo", "--d", "--de",
        "--der", "--b", "--l", "--c", "--cl", "--t", "--ta", "--i", "--in", "--a", "--au", "--z",
        "--zer",
    ] {
        let args = [arg];
        let (ours, theirs) = (eka(&f, &args), sys_ls(&f, &args));
        // an option GNU ls knows that eka does not (`--dired`) is not compared
        if arg.starts_with("--dir") && theirs.status.success() {
            continue;
        }
        let (ours, theirs) = (refusal(&ours, eka_path), refusal(&theirs, &gnu_path));
        assert_eq!(ours, theirs, "{arg}");
    }
}

#[test]
fn gnu_classify_takes_when() {
    need_gnu!();
    let f = standard_tree();
    f.dir("sub");
    for args in [
        &["-1", "--classify"][..],
        &["-1", "--classify=always"],
        &["-1", "--classify=never"],
        &["-1", "--classify=auto"],
        &["-1", "--classify=yes"],
        &["-1", "--classify=force"],
        &["-1", "--classify=no"],
        &["-1", "--classify=none"],
        &["-1", "--classify=tty"],
        &["-1", "--classify=al"],
        &["-1", "-F", "--classify=never"],
        &["-1", "-p", "--classify=never"],
        &["-1", "--classify=never", "-p"],
        &["-1", "--classify=never", "--file-type"],
        &["-1", "--classify=always", "--indicator-style=none"],
        &["-1", "--classify=bogus"],
    ] {
        let (mine, theirs) = (eka(&f, args), sys_ls(&f, args));
        assert_eq!(text(&mine.stdout), text(&theirs.stdout), "{args:?}");
        assert_eq!(mine.status.code(), theirs.status.code(), "{args:?}");
    }
}

#[test]
fn gnu_dereference_command_line_symlink_to_dir_matches() {
    need_gnu!();
    need_option!("--dereference-command-line-symlink-to-dir");
    let f = Fixture::new();
    f.dir("d");
    f.file("d/x", 1, day(1));
    f.file("a", 1, day(2));
    f.link("d", "ld");
    f.link("a", "la");
    f.link("nowhere", "lb");
    let option = "--dereference-command-line-symlink-to-dir";
    let mut cases: Vec<Vec<&str>> = Vec::new();
    for base in [&["-1"][..], &["-l"], &["-ld"], &["-1d"], &["-1F"], &["-1R"]] {
        for extra in [
            &[][..],
            &[option],
            &["-H", option],
            &[option, "-H"],
            &["-L", option],
            &[option, "-L"],
        ] {
            for operands in [&["ld"][..], &["la"], &["lb"], &["ld", "la", "d"]] {
                let mut args: Vec<&str> = base.to_vec();
                args.extend(extra);
                args.push("--");
                args.extend(operands);
                cases.push(args);
            }
        }
    }
    let refs: Vec<&[&str]> = cases.iter().map(Vec::as_slice).collect();
    assert_same(&f, &refs);
}

#[test]
fn gnu_numeric_ids_are_right_aligned_and_names_left_aligned() {
    need_gnu!();
    let f = Fixture::new();
    f.file("a", 1, day(1));
    // `/` belongs to root (id 0) and the fixture to the user: different widths
    assert_same(
        &f,
        &[
            &["-ldn", "/", "."],
            &["-ldng", "/", "."],
            &["-ldno", "/", "."],
            &["-ldn", "--author", "/", "."],
            &["-ldn", "-G", "/", "."],
            &["-ldn", "/", "/", "."],
            &["-ld", "/", "."],
            &["-ld", "--author", "/", "."],
            &["-ldn", "--zero", "/", "."],
        ],
    );
}
