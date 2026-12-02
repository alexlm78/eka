//! Quoting and escaping of file names for output.
//!
//! File names are attacker-controlled bytes. Printed raw to a terminal, a
//! name can move the cursor, clear the screen, set the window title or
//! reorder text with bidirectional overrides. This module turns a name into
//! bytes that are safe to print, following the GNU `--quoting-style` rules.

use clap::ValueEnum;

/// How names are quoted (`--quoting-style`)
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, ValueEnum)]
pub enum QuotingStyle {
    /// Print names as they are
    #[default]
    Literal,
    /// Quote with single quotes only when the shell would need it
    Shell,
    /// Always quote with single quotes
    ShellAlways,
    /// Like `shell`, with ANSI-C escapes for unprintable characters
    ShellEscape,
    /// Like `shell-always`, with ANSI-C escapes for unprintable characters
    ShellEscapeAlways,
    /// C string literal in double quotes
    C,
    /// Like `c` with the quotes of the locale: `‘…’` in a UTF-8 locale,
    /// else `'…'`
    Locale,
    /// Like `locale`, but `"…"` (as in `c`) when the locale has no quotes
    Clocale,
    /// Backslash escapes without quotes
    Escape,
    /// Like `c`, with the quotes left out when the name needs no escape
    CMaybe,
}

/// Characters that make a name need quoting in the shell styles
const SHELL_SPECIAL: &[char] = &[
    ' ', '\t', '\n', '!', '"', '$', '&', '\'', '(', ')', '*', ';', '<', '=', '>', '?', '[', '\\',
    '^', '`', '|', '{', '}',
];

/// One decoded unit of a name: a character, a byte that is not valid UTF-8,
/// or a byte above ASCII in the `C` locale
#[derive(Debug, Clone, Copy)]
enum Piece {
    Ch(char),
    Bad(u8),
    /// In the `C` locale every byte above ASCII is unprintable. Unlike a
    /// stray byte of a UTF-8 name it does not make the shell styles quote
    Byte(u8),
}

/// Splits a name into pieces. In the `C` locale (`c_locale`) there are no
/// multibyte characters: each byte is a character or an unprintable byte.
fn pieces(name: &[u8], c_locale: bool) -> Box<dyn Iterator<Item = Piece> + '_> {
    if c_locale {
        return Box::new(name.iter().map(|&b| {
            if b.is_ascii() {
                Piece::Ch(char::from(b))
            } else {
                Piece::Byte(b)
            }
        }));
    }
    Box::new(name.utf8_chunks().flat_map(|chunk| {
        chunk
            .valid()
            .chars()
            .map(Piece::Ch)
            .chain(chunk.invalid().iter().map(|&b| Piece::Bad(b)))
    }))
}

/// Whether a character is safe to show as is. Besides control characters
/// this excludes the bidirectional overrides and isolates (they can make
/// `evil\u{202e}txt.exe` look like `evilexe.txt`) and the line separators.
fn printable(c: char) -> bool {
    !c.is_control()
        && !matches!(
            c as u32,
            0x061C | 0x200E | 0x200F | 0x2028 | 0x2029 | 0x202A..=0x202E | 0x2066..=0x2069
        )
}

impl Piece {
    fn is_printable(self) -> bool {
        matches!(self, Piece::Ch(c) if printable(c))
    }
}

/// Appends the backslash escape for an unprintable piece (`\n`, `\033`, ...)
fn push_escape(out: &mut Vec<u8>, piece: Piece) {
    let short = match piece {
        Piece::Ch('\x07') => Some(b'a'),
        Piece::Ch('\x08') => Some(b'b'),
        Piece::Ch('\t') => Some(b't'),
        Piece::Ch('\n') => Some(b'n'),
        Piece::Ch('\x0b') => Some(b'v'),
        Piece::Ch('\x0c') => Some(b'f'),
        Piece::Ch('\r') => Some(b'r'),
        _ => None,
    };
    if let Some(letter) = short {
        out.extend_from_slice(&[b'\\', letter]);
        return;
    }
    // Octal per byte, so multibyte characters stay unambiguous
    let mut buf = [0u8; 4];
    let bytes: &[u8] = match piece {
        Piece::Ch(c) => c.encode_utf8(&mut buf).as_bytes(),
        Piece::Bad(b) | Piece::Byte(b) => {
            buf[0] = b;
            &buf[..1]
        }
    };
    for b in bytes {
        out.extend_from_slice(format!("\\{:03o}", b).as_bytes());
    }
}

fn push_piece_raw(out: &mut Vec<u8>, piece: Piece) {
    match piece {
        Piece::Ch(c) => {
            let mut buf = [0u8; 4];
            out.extend_from_slice(c.encode_utf8(&mut buf).as_bytes());
        }
        Piece::Bad(b) | Piece::Byte(b) => out.push(b),
    }
}

/// Turns names into printable bytes
#[derive(Debug, Clone, Copy)]
pub struct Quoter {
    style: QuotingStyle,
    /// Replace unprintable characters with `?` in the styles that print them
    hide_control: bool,
    /// The locale's character set is UTF-8, which has curly quotes
    utf8: bool,
    /// `--zero`: a newline cannot split an entry, so it is printed as it is
    raw_newline: bool,
    /// The locale is `C` or `POSIX`: names are bytes, and those above ASCII
    /// are unprintable
    c_locale: bool,
    /// Characters that get a backslash in the styles that escape: the
    /// indicators `-F` and `--file-type` append, which would otherwise be
    /// ambiguous (GNU ls does this)
    indicators: &'static [u8],
}

impl Quoter {
    pub fn new(style: QuotingStyle, hide_control: bool) -> Self {
        Self {
            style,
            hide_control,
            utf8: false,
            raw_newline: false,
            c_locale: false,
            indicators: b"",
        }
    }

    /// Escapes the characters of `indicators` in the escaping styles
    pub fn with_indicators(mut self, indicators: &'static [u8]) -> Self {
        self.indicators = indicators;
        self
    }

    /// With `--zero` entries end at a NUL, so a newline in a name is safe
    pub fn with_zero(mut self, zero: bool) -> Self {
        self.raw_newline = zero;
        self
    }

    /// In the `C` locale every byte above ASCII is unprintable, as in GNU `ls`
    pub fn with_c_locale(mut self, c_locale: bool) -> Self {
        self.c_locale = c_locale;
        self
    }

    /// Tells the `locale` and `clocale` styles whether the locale is UTF-8
    pub fn with_utf8(mut self, utf8: bool) -> Self {
        self.utf8 = utf8;
        self
    }

    /// Quotes `name` for output
    pub fn quote(&self, name: &[u8]) -> Vec<u8> {
        match self.style {
            QuotingStyle::Literal => self.literal(name),
            QuotingStyle::Escape => escape(name, true, self.c_locale, self.indicators),
            QuotingStyle::C => c_style(name, self.c_locale, self.indicators),
            QuotingStyle::CMaybe => c_maybe(name, self.c_locale, self.indicators),
            QuotingStyle::Locale if self.utf8 => {
                custom(name, "\u{2018}", "\u{2019}", self.c_locale, self.indicators)
            }
            QuotingStyle::Locale => custom(name, "'", "'", self.c_locale, self.indicators),
            QuotingStyle::Clocale if self.utf8 => {
                custom(name, "\u{2018}", "\u{2019}", self.c_locale, self.indicators)
            }
            QuotingStyle::Clocale => c_style(name, self.c_locale, self.indicators),
            QuotingStyle::Shell => self.shell(name, false, false),
            QuotingStyle::ShellAlways => self.shell(name, true, false),
            QuotingStyle::ShellEscape => self.shell(name, false, true),
            QuotingStyle::ShellEscapeAlways => self.shell(name, true, true),
        }
    }

    /// Quotes a directory heading. Like GNU ls, the escape style does not
    /// escape spaces there (it does in file names).
    pub fn quote_heading(&self, name: &[u8]) -> Vec<u8> {
        // The indicators are appended to file names only, so none is escaped
        let mut plain = *self;
        plain.indicators = b"";
        match self.style {
            QuotingStyle::Escape => escape(name, false, self.c_locale, b""),
            _ => plain.quote(name),
        }
    }

    /// Whether `quote(name)` starts with a quote that other names in the
    /// listing may not have. Used to align unquoted names, as GNU ls does.
    pub fn is_quoted(&self, name: &[u8]) -> bool {
        // A bare name never starts with a quote, since it would need one itself
        self.aligns() && matches!(self.quote(name).first(), Some(b'\'' | b'"'))
    }

    /// True for the styles where quoted and unquoted names mix in one listing
    pub fn aligns(&self) -> bool {
        matches!(
            self.style,
            QuotingStyle::Shell | QuotingStyle::ShellEscape | QuotingStyle::CMaybe
        )
    }

    /// Whether a piece is printed untouched in the styles that show names
    /// as they are. A newline is always replaced, as in GNU ls: left alone it
    /// would split one entry across two lines.
    fn shows_raw(&self, piece: Piece) -> bool {
        piece.is_printable()
            || (!self.hide_control && (self.raw_newline || !matches!(piece, Piece::Ch('\n'))))
    }

    fn literal(&self, name: &[u8]) -> Vec<u8> {
        let mut out = Vec::with_capacity(name.len());
        for p in pieces(name, self.c_locale) {
            if self.shows_raw(p) {
                push_piece_raw(&mut out, p);
            } else {
                out.push(b'?');
            }
        }
        out
    }

    fn shell(&self, name: &[u8], always: bool, escape: bool) -> Vec<u8> {
        let has_unprintable = pieces(name, self.c_locale).any(|p| !p.is_printable());
        // The escaping styles quote a name with unprintable bytes, even ones
        // that the plain shell style leaves bare
        let quoted =
            needs_shell_quotes(name, self.c_locale, self.indicators) || (escape && has_unprintable);
        if !always && !quoted {
            // A bare name is the literal one: with -q the bytes that the shell
            // style leaves alone in the C locale still become `?`
            return self.literal(name);
        }
        let mut out = Vec::with_capacity(name.len() + 2);
        if !has_unprintable && uses_double_quotes(name) {
            // GNU prefers "it's" to 'it'\''s' when nothing inside is special
            out.push(b'"');
            out.extend_from_slice(name);
            out.push(b'"');
            return out;
        }
        if escape && has_unprintable {
            // 'printable run'$'\n''more': like GNU, always open with a quote,
            // enter the ANSI-C part with `'$'` and leave it with `''`
            out.push(b'\'');
            let mut in_ansi = false;
            for p in pieces(name, self.c_locale) {
                if p.is_printable() {
                    match p {
                        // its first quote also ends an ANSI-C part
                        Piece::Ch('\'') => out.extend_from_slice(b"'\\''"),
                        _ => {
                            if in_ansi {
                                out.extend_from_slice(b"''");
                            }
                            push_piece_raw(&mut out, p);
                        }
                    }
                    in_ansi = false;
                } else {
                    if !in_ansi {
                        out.extend_from_slice(b"'$'");
                        in_ansi = true;
                    }
                    push_escape(&mut out, p);
                }
            }
            out.push(b'\'');
            return out;
        }
        out.push(b'\'');
        for p in pieces(name, self.c_locale) {
            match p {
                Piece::Ch('\'') => out.extend_from_slice(b"'\\''"),
                p if self.shows_raw(p) => push_piece_raw(&mut out, p),
                _ => out.push(b'?'),
            }
        }
        out.push(b'\'');
        out
    }
}

/// Whether a name with an apostrophe is quoted with double quotes in the
/// shell styles: it has no character that is special inside them
fn uses_double_quotes(name: &[u8]) -> bool {
    name.contains(&b'\'') && !name.iter().any(|b| matches!(b, b'"' | b'$' | b'`' | b'\\'))
}

/// Whether the shell styles must quote this name
fn needs_shell_quotes(name: &[u8], c_locale: bool, indicators: &[u8]) -> bool {
    if name.is_empty() || matches!(name[0], b'#' | b'~') {
        return true;
    }
    pieces(name, c_locale).any(|p| match p {
        // An unprintable character quotes the name only in the escaping styles
        // (see `shell`); the plain style leaves it bare, as GNU does. Tab and
        // newline are in SHELL_SPECIAL.
        Piece::Ch(c) => SHELL_SPECIAL.contains(&c) || is_indicator(c, indicators),
        Piece::Bad(_) => true,
        // GNU leaves the high bytes of the C locale bare in the shell style
        Piece::Byte(_) => false,
    })
}

fn escape(name: &[u8], escape_space: bool, c_locale: bool, extra: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(name.len());
    for p in pieces(name, c_locale) {
        match p {
            Piece::Ch('\\') => out.extend_from_slice(b"\\\\"),
            Piece::Ch(' ') if escape_space => out.extend_from_slice(b"\\ "),
            Piece::Ch(c) if is_indicator(c, extra) => out.extend_from_slice(&[b'\\', c as u8]),
            p if p.is_printable() => push_piece_raw(&mut out, p),
            p => push_escape(&mut out, p),
        }
    }
    out
}

/// The `c` style without the quotes, unless the name needs them: it has a
/// double quote, an unprintable character or an indicator character. A
/// backslash alone stays as it is. GNU never escapes the indicators here; they
/// only make the quotes appear.
fn c_maybe(name: &[u8], c_locale: bool, extra: &[u8]) -> Vec<u8> {
    let plain = pieces(name, c_locale).all(|p| {
        p.is_printable() && !matches!(p, Piece::Ch(c) if c == '"' || is_indicator(c, extra))
    });
    if !plain {
        return c_style(name, c_locale, b"");
    }
    let mut out = Vec::with_capacity(name.len());
    for p in pieces(name, c_locale) {
        push_piece_raw(&mut out, p);
    }
    out
}

fn c_style(name: &[u8], c_locale: bool, extra: &[u8]) -> Vec<u8> {
    let mut out = vec![b'"'];
    for p in pieces(name, c_locale) {
        match p {
            Piece::Ch('"') => out.extend_from_slice(b"\\\""),
            Piece::Ch('\\') => out.extend_from_slice(b"\\\\"),
            Piece::Ch(c) if is_indicator(c, extra) => out.extend_from_slice(&[b'\\', c as u8]),
            p if p.is_printable() => push_piece_raw(&mut out, p),
            p => push_escape(&mut out, p),
        }
    }
    out.push(b'"');
    out
}

/// Whether `c` is one of the indicator characters to escape
fn is_indicator(c: char, extra: &[u8]) -> bool {
    c.is_ascii() && extra.contains(&(c as u8))
}

/// `left` and `right` quotes around the name with the C escapes; the right
/// quote and the backslash are escaped, as in GNU's `locale` style
fn custom(name: &[u8], left: &str, right: &str, c_locale: bool, extra: &[u8]) -> Vec<u8> {
    let mut out = left.as_bytes().to_vec();
    let mut buf = [0u8; 4];
    for p in pieces(name, c_locale) {
        match p {
            Piece::Ch(c) if c.encode_utf8(&mut buf) == right => {
                out.push(b'\\');
                out.extend_from_slice(right.as_bytes());
            }
            Piece::Ch('\\') => out.extend_from_slice(b"\\\\"),
            Piece::Ch(c) if is_indicator(c, extra) => out.extend_from_slice(&[b'\\', c as u8]),
            p if p.is_printable() => push_piece_raw(&mut out, p),
            p => push_escape(&mut out, p),
        }
    }
    out.extend_from_slice(right.as_bytes());
    out
}

/// Whether the locale's character set is UTF-8. A locale that is set but not
/// installed counts as `C`, as in libc.
pub fn locale_is_utf8() -> bool {
    is_utf8_locale(crate::locale::ctype())
}

/// Whether the locale is `C` or `POSIX` (or none is set, or the one set is not
/// installed), where a name is a string of bytes and everything above ASCII is
/// unprintable
pub fn locale_is_c() -> bool {
    matches!(crate::locale::ctype(), "C" | "POSIX")
}

fn is_utf8_locale(locale: &str) -> bool {
    let charset = locale.split('@').next().unwrap_or("");
    charset.split_once('.').is_some_and(|(_, set)| {
        set.eq_ignore_ascii_case("utf-8") || set.eq_ignore_ascii_case("utf8")
    })
}

/// Quotes a path for an error message. Always safe to print: control
/// characters and invalid bytes are escaped, and the result is valid UTF-8.
pub fn quote_for_message(name: &[u8]) -> String {
    let quoted = Quoter::new(QuotingStyle::ShellEscapeAlways, true)
        .with_c_locale(locale_is_c())
        .quote(name);
    // Only valid characters and ASCII escapes are produced
    String::from_utf8_lossy(&quoted).into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn q(style: QuotingStyle, hide: bool, name: &[u8]) -> String {
        String::from_utf8_lossy(&Quoter::new(style, hide).quote(name)).into_owned()
    }

    /// Quotes in the `C` locale, where a byte above ASCII is unprintable
    fn qc(style: QuotingStyle, hide: bool, name: &str) -> String {
        let quoter = Quoter::new(style, hide).with_c_locale(true);
        String::from_utf8_lossy(&quoter.quote(name.as_bytes())).into_owned()
    }

    #[test]
    fn test_c_locale_treats_bytes_above_ascii_as_unprintable() {
        // each byte is hidden or escaped on its own
        assert_eq!(qc(QuotingStyle::Literal, true, "caf\u{e9}"), "caf??");
        assert_eq!(qc(QuotingStyle::Literal, false, "caf\u{e9}"), "caf\u{e9}");
        assert_eq!(
            qc(QuotingStyle::Escape, false, "caf\u{e9}"),
            "caf\\303\\251"
        );
        assert_eq!(qc(QuotingStyle::C, false, "caf\u{e9}"), "\"caf\\303\\251\"");
        assert_eq!(
            qc(QuotingStyle::Locale, false, "\u{65e5}'s"),
            "'\\346\\227\\245\\'s'"
        );
        // the shell style leaves them bare and the escaping one quotes them
        assert_eq!(qc(QuotingStyle::Shell, false, "caf\u{e9}"), "caf\u{e9}");
        assert_eq!(
            qc(QuotingStyle::ShellEscape, false, "caf\u{e9}"),
            "'caf'$'\\303\\251'"
        );
        // with an apostrophe the double quotes are not used: the name is not plain
        assert_eq!(qc(QuotingStyle::Shell, false, "\u{fc}'s"), "'\u{fc}'\\''s'");
        assert_eq!(
            qc(QuotingStyle::ShellEscape, false, "\u{fc}'s"),
            "''$'\\303\\274'\\''s'"
        );
        // in a UTF-8 locale the same character is printable
        assert_eq!(
            q(QuotingStyle::Escape, false, "caf\u{e9}".as_bytes()),
            "caf\u{e9}"
        );
    }

    #[test]
    fn test_literal_keeps_names_and_optionally_hides_control() {
        assert_eq!(q(QuotingStyle::Literal, false, b"a b"), "a b");
        assert_eq!(q(QuotingStyle::Literal, false, b"a\x1bb"), "a\x1bb");
        // a newline would split the entry across lines, so it is never raw
        assert_eq!(q(QuotingStyle::Literal, false, b"a\nb"), "a?b");
        assert_eq!(q(QuotingStyle::Shell, false, b"a\nb"), "'a?b'");
        assert_eq!(q(QuotingStyle::ShellAlways, false, b"a\nb"), "'a?b'");
        assert_eq!(q(QuotingStyle::Literal, true, b"a\x1b[2Jb"), "a?[2Jb");
        assert_eq!(q(QuotingStyle::Literal, true, b"a\xffb"), "a?b");
        assert_eq!(
            q(QuotingStyle::Literal, true, "caf\u{e9}".as_bytes()),
            "caf\u{e9}"
        );
    }

    #[test]
    fn test_bidi_and_c1_controls_are_unprintable() {
        for c in [
            '\u{202e}', '\u{2066}', '\u{200f}', '\u{2028}', '\u{85}', '\u{7f}',
        ] {
            let name = format!("a{c}b");
            assert_eq!(
                q(QuotingStyle::Literal, true, name.as_bytes()),
                "a?b",
                "{c:?}"
            );
        }
        // joiners used by emoji sequences stay printable
        let family = "\u{1f468}\u{200d}\u{1f469}";
        assert_eq!(q(QuotingStyle::Literal, true, family.as_bytes()), family);
    }

    #[test]
    fn test_double_quotes_for_apostrophes() {
        for style in [
            QuotingStyle::Shell,
            QuotingStyle::ShellAlways,
            QuotingStyle::ShellEscape,
            QuotingStyle::ShellEscapeAlways,
        ] {
            assert_eq!(q(style, false, b"it's"), "\"it's\"", "{style:?}");
            assert_eq!(q(style, false, b"'"), "\"'\"", "{style:?}");
            assert_eq!(q(style, false, b"it's x"), "\"it's x\"", "{style:?}");
            // a character that is special inside double quotes keeps the single ones
            for name in ["it's \"x\"", "it's$x", "it's`", "it's\\x"] {
                let single = format!("'{}'", name.replace('\'', "'\\''"));
                assert_eq!(q(style, false, name.as_bytes()), single, "{style:?} {name}");
            }
        }
        assert_eq!(
            q(QuotingStyle::ShellEscape, false, b"it's\tx"),
            "'it'\\''s'$'\\t''x'"
        );
        // names without an apostrophe are unchanged
        assert_eq!(q(QuotingStyle::Shell, false, b"a b"), "'a b'");
        assert_eq!(q(QuotingStyle::ShellAlways, false, b"a"), "'a'");
    }

    #[test]
    fn test_locale_and_clocale_styles() {
        let ql = |style, utf8, name: &str| {
            let quoter = Quoter::new(style, false).with_utf8(utf8);
            String::from_utf8_lossy(&quoter.quote(name.as_bytes())).into_owned()
        };
        // no UTF-8: locale uses plain single quotes, clocale falls back to c
        assert_eq!(ql(QuotingStyle::Locale, false, "it's x"), "'it\\'s x'");
        assert_eq!(ql(QuotingStyle::Locale, false, "a\"b\\c"), "'a\"b\\\\c'");
        assert_eq!(ql(QuotingStyle::Locale, false, "t\tn"), "'t\\tn'");
        assert_eq!(
            ql(QuotingStyle::Clocale, false, "it's \"x\""),
            "\"it's \\\"x\\\"\""
        );
        assert_eq!(ql(QuotingStyle::Clocale, false, "plain"), "\"plain\"");
        // UTF-8: curly quotes, only the closing one is escaped
        assert_eq!(
            ql(QuotingStyle::Locale, true, "it's x"),
            "\u{2018}it's x\u{2019}"
        );
        assert_eq!(
            ql(QuotingStyle::Clocale, true, "a\"b"),
            "\u{2018}a\"b\u{2019}"
        );
        assert_eq!(
            ql(QuotingStyle::Locale, true, "\u{2018}q\u{2019}"),
            "\u{2018}\u{2018}q\\\u{2019}\u{2019}"
        );
        // the locale styles quote every name, so nothing needs aligning
        let quoter = Quoter::new(QuotingStyle::Locale, false);
        assert!(!quoter.aligns() && !quoter.is_quoted(b"a b"));
    }

    #[test]
    fn test_zero_prints_a_newline_as_it_is() {
        let ql = |zero: bool, hide: bool| {
            let quoter = Quoter::new(QuotingStyle::Literal, hide).with_zero(zero);
            String::from_utf8_lossy(&quoter.quote(b"a\nb")).into_owned()
        };
        assert_eq!(ql(false, false), "a?b");
        assert_eq!(ql(true, false), "a\nb");
        // -q still hides it
        assert_eq!(ql(true, true), "a?b");
    }

    #[test]
    fn test_utf8_locale_detection() {
        for yes in ["en_US.UTF-8", "C.UTF-8", "de_DE.utf8", "sr_RS.UTF-8@latin"] {
            assert!(is_utf8_locale(yes), "{yes}");
        }
        for no in ["C", "POSIX", "en_US", "en_US.ISO-8859-1", ""] {
            assert!(!is_utf8_locale(no), "{no}");
        }
    }

    #[test]
    fn test_escape_style() {
        assert_eq!(q(QuotingStyle::Escape, false, b"a b"), "a\\ b");
        assert_eq!(q(QuotingStyle::Escape, false, b"a\\b"), "a\\\\b");
        assert_eq!(q(QuotingStyle::Escape, false, b"a\nb\tc"), "a\\nb\\tc");
        assert_eq!(q(QuotingStyle::Escape, false, b"\x1b[0m"), "\\033[0m");
        assert_eq!(q(QuotingStyle::Escape, false, b"x\xff"), "x\\377");
        assert_eq!(
            q(QuotingStyle::Escape, false, "\u{202e}".as_bytes()),
            "\\342\\200\\256"
        );
        assert_eq!(
            q(QuotingStyle::Escape, false, "caf\u{e9}".as_bytes()),
            "caf\u{e9}"
        );
    }

    #[test]
    fn test_heading_does_not_escape_spaces_in_escape_style() {
        let quoter = Quoter::new(QuotingStyle::Escape, false);
        assert_eq!(quoter.quote(b"./d e"), b"./d\\ e");
        assert_eq!(quoter.quote_heading(b"./d e"), b"./d e");
        // control characters are still escaped
        assert_eq!(quoter.quote_heading(b"d\x1b"), b"d\\033");
        // other styles are unchanged
        let shell = Quoter::new(QuotingStyle::ShellEscape, false);
        assert_eq!(shell.quote_heading(b"./d e"), shell.quote(b"./d e"));
    }

    #[test]
    fn test_c_style() {
        assert_eq!(q(QuotingStyle::C, false, b"plain"), "\"plain\"");
        assert_eq!(q(QuotingStyle::C, false, b"a\"b\\c"), "\"a\\\"b\\\\c\"");
        assert_eq!(q(QuotingStyle::C, false, b"a b\n"), "\"a b\\n\"");
        assert_eq!(q(QuotingStyle::C, false, b""), "\"\"");
    }

    #[test]
    fn test_shell_quotes_only_when_needed() {
        assert_eq!(q(QuotingStyle::Shell, false, b"plain.txt"), "plain.txt");
        assert_eq!(q(QuotingStyle::Shell, false, b"a b"), "'a b'");
        assert_eq!(q(QuotingStyle::Shell, false, b""), "''");
        assert_eq!(q(QuotingStyle::Shell, false, b"it's"), "\"it's\"");
        assert_eq!(q(QuotingStyle::Shell, false, b"it's$"), "'it'\\''s$'");
        assert_eq!(q(QuotingStyle::Shell, false, b"~home"), "'~home'");
        assert_eq!(q(QuotingStyle::Shell, false, b"a~"), "a~");
        assert_eq!(q(QuotingStyle::Shell, false, b"#c"), "'#c'");
        for special in [
            "a$b", "a*b", "a?b", "a;b", "a|b", "a&b", "a`b", "a(b", "a<b", "a=b",
        ] {
            assert!(q(QuotingStyle::Shell, false, special.as_bytes()).starts_with('\''));
        }
        assert_eq!(q(QuotingStyle::ShellAlways, false, b"plain"), "'plain'");
    }

    #[test]
    fn test_shell_escape_uses_ansi_c_quotes_for_unprintable() {
        assert_eq!(q(QuotingStyle::ShellEscape, false, b"a\nb"), "'a'$'\\n''b'");
        assert_eq!(q(QuotingStyle::ShellEscape, false, b"\n"), "''$'\\n'");
        assert_eq!(q(QuotingStyle::ShellEscape, false, b"a\n"), "'a'$'\\n'");
        assert_eq!(
            q(QuotingStyle::ShellEscape, false, b"\x1b[2J"),
            "''$'\\033''[2J'"
        );
        assert_eq!(
            q(QuotingStyle::ShellEscape, false, b"it's\n"),
            "'it'\\''s'$'\\n'"
        );
        assert_eq!(q(QuotingStyle::ShellEscape, false, b"x\xff"), "'x'$'\\377'");
        assert_eq!(q(QuotingStyle::ShellEscape, false, b"plain"), "plain");
        assert_eq!(q(QuotingStyle::ShellEscape, false, b"a b"), "'a b'");
        assert_eq!(
            q(QuotingStyle::ShellEscapeAlways, false, b"plain"),
            "'plain'"
        );
    }

    #[test]
    fn test_plain_shell_style_never_emits_raw_control_when_hiding() {
        // GNU leaves a control character bare in the plain shell style; with -q
        // it shows as `?`, and the escaping style quotes it
        assert_eq!(q(QuotingStyle::Shell, true, b"a\x1bb"), "a?b");
        assert_eq!(
            q(QuotingStyle::ShellEscape, true, b"a\x1bb"),
            "'a'$'\\033''b'"
        );
    }

    #[test]
    fn test_alignment_helpers() {
        let q = Quoter::new(QuotingStyle::ShellEscape, true);
        assert!(q.aligns() && q.is_quoted(b"a b") && !q.is_quoted(b"ab"));
        let always = Quoter::new(QuotingStyle::ShellEscapeAlways, true);
        assert!(!always.aligns() && !always.is_quoted(b"a b"));
        assert!(!Quoter::new(QuotingStyle::Literal, true).aligns());
    }

    #[test]
    fn test_message_quoting_is_always_safe() {
        let m = quote_for_message(b"/tmp/x\x1b]0;pwn\x07\xff");
        assert!(!m.bytes().any(|b| b < 0x20 || b == 0x7f), "{m:?}");
        assert!(m.contains("\\033") && m.contains("\\377"));
        assert_eq!(quote_for_message(b"ok"), "'ok'");
    }

    #[test]
    fn test_no_style_emits_raw_escape_when_it_should_not() {
        let evil: &[u8] = b"a\x1b[31m\x9b\xe2\x80\xaeb";
        for style in [
            QuotingStyle::Escape,
            QuotingStyle::C,
            QuotingStyle::ShellEscape,
            QuotingStyle::ShellEscapeAlways,
        ] {
            let out = Quoter::new(style, false).quote(evil);
            assert!(!out.contains(&0x1b), "{style:?}");
            assert!(std::str::from_utf8(&out).is_ok(), "{style:?}");
            assert!(
                !String::from_utf8_lossy(&out).contains('\u{202e}'),
                "{style:?}"
            );
        }
        for style in [
            QuotingStyle::Literal,
            QuotingStyle::Shell,
            QuotingStyle::ShellAlways,
        ] {
            let out = Quoter::new(style, true).quote(evil);
            assert!(!out.contains(&0x1b), "{style:?}");
            assert!(
                !String::from_utf8_lossy(&out).contains('\u{202e}'),
                "{style:?}"
            );
        }
    }

    // ---------------------------------------------------------------------
    // Property tests. A small xorshift generator keeps them free of
    // dependencies and reproducible: a failure prints the name and the seed.

    struct Rng(u64);

    impl Rng {
        fn next(&mut self) -> u64 {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 7;
            self.0 ^= self.0 << 17;
            self.0
        }

        fn below(&mut self, n: usize) -> usize {
            (self.next() % n as u64) as usize
        }
    }

    /// Pieces that make names hard to quote: shell specials, controls, escape
    /// introducers, multibyte characters, bidi overrides, C1 controls and
    /// bytes that are not UTF-8
    const PARTS: &[&[u8]] = &[
        b"a",
        b"Z",
        b"0",
        b".",
        b"-",
        b"~",
        b"#",
        b" ",
        b"'",
        b"\"",
        b"\\",
        b"$",
        b"`",
        b"!",
        b"*",
        b"?",
        b"[",
        b"{",
        b"=",
        b"&",
        b"|",
        b";",
        b"<",
        b">",
        b"(",
        b")",
        b"\n",
        b"\t",
        b"\r",
        b"\x07",
        b"\x08",
        b"\x1b",
        b"\x7f",
        b"\x00",
        "\u{e9}".as_bytes(),
        "\u{65e5}".as_bytes(),
        "\u{202e}".as_bytes(),
        "\u{85}".as_bytes(),
        "\u{2028}".as_bytes(),
        "\u{1f600}".as_bytes(),
        b"\xff",
        b"\xc3",
        b"\x80",
    ];

    fn random_name(rng: &mut Rng) -> Vec<u8> {
        let mut name = Vec::new();
        for _ in 0..rng.below(9) {
            name.extend_from_slice(PARTS[rng.below(PARTS.len())]);
        }
        name
    }

    const STYLES: [QuotingStyle; 9] = [
        QuotingStyle::Literal,
        QuotingStyle::Shell,
        QuotingStyle::ShellAlways,
        QuotingStyle::ShellEscape,
        QuotingStyle::ShellEscapeAlways,
        QuotingStyle::C,
        QuotingStyle::Locale,
        QuotingStyle::Clocale,
        QuotingStyle::Escape,
    ];

    fn quoters(style: QuotingStyle, hide: bool) -> Vec<(String, Quoter)> {
        let mut all = Vec::new();
        for (utf8, c_locale) in [(false, false), (true, false), (false, true)] {
            let quoter = Quoter::new(style, hide)
                .with_utf8(utf8)
                .with_c_locale(c_locale);
            all.push((
                format!("{style:?} hide={hide} utf8={utf8} c={c_locale}"),
                quoter,
            ));
        }
        all
    }

    /// Reads one shell word the way `sh` does, for the quoting the styles emit
    fn unshell(word: &[u8]) -> Vec<u8> {
        let mut out = Vec::new();
        let mut i = 0;
        while i < word.len() {
            match word[i] {
                b'\'' => {
                    i += 1;
                    while word[i] != b'\'' {
                        out.push(word[i]);
                        i += 1;
                    }
                    i += 1;
                }
                b'"' => {
                    i += 1;
                    while word[i] != b'"' {
                        out.push(word[i]);
                        i += 1;
                    }
                    i += 1;
                }
                b'$' if word.get(i + 1) == Some(&b'\'') => {
                    i += 2;
                    while word[i] != b'\'' {
                        i = unescape(word, i, &mut out);
                    }
                    i += 1;
                }
                b'\\' => {
                    out.push(word[i + 1]);
                    i += 2;
                }
                byte => {
                    out.push(byte);
                    i += 1;
                }
            }
        }
        out
    }

    /// Reads one character or backslash escape at `i`, returns the next index
    fn unescape(word: &[u8], i: usize, out: &mut Vec<u8>) -> usize {
        if word[i] != b'\\' {
            out.push(word[i]);
            return i + 1;
        }
        let simple = |b: u8| match b {
            b'a' => Some(7),
            b'b' => Some(8),
            b't' => Some(9),
            b'n' => Some(10),
            b'v' => Some(11),
            b'f' => Some(12),
            b'r' => Some(13),
            b'\\' | b'"' | b'\'' | b' ' => Some(b),
            _ => None,
        };
        if let Some(byte) = simple(word[i + 1]) {
            out.push(byte);
            return i + 2;
        }
        let digits = std::str::from_utf8(&word[i + 1..i + 4]).unwrap();
        out.push(u8::from_str_radix(digits, 8).unwrap());
        i + 4
    }

    /// Reads a C-style string (`"..."`), or a bare backslash-escaped one
    fn unc(text: &[u8], quoted: bool) -> Vec<u8> {
        let inner = if quoted {
            &text[1..text.len() - 1]
        } else {
            text
        };
        let mut out = Vec::new();
        let mut i = 0;
        while i < inner.len() {
            i = unescape(inner, i, &mut out);
        }
        out
    }

    #[test]
    fn property_unprintable_characters_never_reach_the_terminal() {
        let mut rng = Rng(0x9E37_79B9_7F4A_7C15);
        for _ in 0..4000 {
            let name = random_name(&mut rng);
            for style in STYLES {
                // These show names as they are unless told to hide the
                // unprintable ones
                let raw_unless_hidden = matches!(
                    style,
                    QuotingStyle::Literal | QuotingStyle::Shell | QuotingStyle::ShellAlways
                );
                for hide in [true, false] {
                    if raw_unless_hidden && !hide {
                        continue;
                    }
                    for (label, quoter) in quoters(style, hide) {
                        let out = quoter.quote(&name);
                        let shown = std::str::from_utf8(&out)
                            .unwrap_or_else(|_| panic!("{label}: not UTF-8: {name:?} -> {out:?}"));
                        assert!(
                            shown.chars().all(printable),
                            "{label}: {name:?} -> {shown:?}"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn property_quoted_names_read_back_as_they_were() {
        let mut rng = Rng(0xD1B5_4A32_D192_ED03);
        for _ in 0..6000 {
            let name = random_name(&mut rng);
            let has_newline = name.contains(&b'\n');
            for style in STYLES {
                for (label, quoter) in quoters(style, false) {
                    let out = quoter.quote(&name);
                    let back = match style {
                        QuotingStyle::ShellEscape | QuotingStyle::ShellEscapeAlways => {
                            unshell(&out)
                        }
                        // a newline never stays in a name that is not escaped
                        QuotingStyle::Shell | QuotingStyle::ShellAlways if !has_newline => {
                            unshell(&out)
                        }
                        QuotingStyle::C => unc(&out, true),
                        QuotingStyle::Escape => unc(&out, false),
                        _ => continue,
                    };
                    assert_eq!(back, name, "{label}: {name:?} -> {out:?}");
                }
            }
        }
    }

    #[test]
    fn property_a_hidden_name_has_one_question_mark_per_unprintable_piece() {
        let mut rng = Rng(0x2545_F491_4F6C_DD1D);
        for _ in 0..3000 {
            let name = random_name(&mut rng);
            let quoter = Quoter::new(QuotingStyle::Literal, true).with_utf8(true);
            let expected: Vec<u8> = pieces(&name, false)
                .flat_map(|p| {
                    let mut one = Vec::new();
                    if p.is_printable() {
                        push_piece_raw(&mut one, p);
                    } else {
                        one.push(b'?');
                    }
                    one
                })
                .collect();
            assert_eq!(quoter.quote(&name), expected, "{name:?}");
        }
    }
}
