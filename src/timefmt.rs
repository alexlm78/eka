//! `strftime` as GNU `ls --time-style=+FORMAT` does it: the flags `_ - 0 ^ #`,
//! a field width, the `E` and `O` modifiers, `%N`, `%s` and the colon forms of
//! `%z`. A sequence it does not know is printed as it is, never an error.
//!
//! The text of each conversion comes from chrono; this module adds the rules
//! of the flags, which chrono does not have.

use chrono::{DateTime, Local, Timelike};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

/// Formats `dt` by `format`
pub fn format(dt: &DateTime<Local>, format: &str) -> String {
    let chars: Vec<char> = format.chars().collect();
    let mut out = String::new();
    let mut i = 0;
    while i < chars.len() {
        if chars[i] != '%' {
            out.push(chars[i]);
            i += 1;
            continue;
        }
        let start = i;
        i += 1;
        let mut flags: Vec<char> = Vec::new();
        while i < chars.len() && matches!(chars[i], '_' | '-' | '0' | '^' | '#') {
            flags.push(chars[i]);
            i += 1;
        }
        let mut width: Option<usize> = None;
        while i < chars.len() && chars[i].is_ascii_digit() {
            let digit = chars[i] as usize - '0' as usize;
            width = Some(width.unwrap_or(0).saturating_mul(10).saturating_add(digit));
            i += 1;
        }
        if i < chars.len() && matches!(chars[i], 'E' | 'O') {
            i += 1;
        }
        let mut colons = 0;
        while i < chars.len() && chars[i] == ':' {
            colons += 1;
            i += 1;
        }
        let Some(&conversion) = chars.get(i) else {
            // a lone `%` (or one with only flags) at the end stays as it is
            out.extend(&chars[start..]);
            break;
        };
        i += 1;
        match convert(dt, conversion, colons, &flags, width.map(|w| w.min(4096))) {
            Some(text) => out.push_str(&text),
            None => out.extend(&chars[start..i]),
        }
    }
    out
}

/// What a conversion prints by default
enum Kind {
    /// A number with its usual pad character and width
    Number(char, usize),
    /// Text: names, and the conversions that stand for a whole format
    Text,
}

fn kind(conversion: char) -> Option<Kind> {
    Some(match conversion {
        'd' | 'H' | 'I' | 'm' | 'M' | 'S' | 'U' | 'W' | 'V' | 'y' | 'g' | 'C' => {
            Kind::Number('0', 2)
        }
        'e' | 'k' | 'l' => Kind::Number(' ', 2),
        'j' => Kind::Number('0', 3),
        'u' | 'w' | 'Y' | 'G' | 's' => Kind::Number('0', 1),
        'a' | 'A' | 'b' | 'B' | 'h' | 'p' | 'P' | 'Z' | 'c' | 'D' | 'F' | 'r' | 'R' | 'T' | 'x'
        | 'X' | 'n' | 't' | '%' => Kind::Text,
        _ => return None,
    })
}

fn convert(
    dt: &DateTime<Local>,
    conversion: char,
    colons: usize,
    flags: &[char],
    width: Option<usize>,
) -> Option<String> {
    if colons > 0 {
        return (conversion == 'z' && colons <= 3).then(|| offset(dt, colons));
    }
    if conversion == 'N' {
        return Some(nanoseconds(dt.nanosecond() % 1_000_000_000, flags, width));
    }
    if conversion == 'z' {
        return Some(offset_number(dt, flags, width));
    }
    // chrono panics on a specifier it does not know, so ask first
    let kind = kind(conversion)?;
    let base = match conversion {
        's' => dt.timestamp().to_string(),
        'P' => dt.format("%p").to_string().to_lowercase(),
        'h' => dt.format("%b").to_string(),
        'n' => "\n".to_string(),
        't' => "\t".to_string(),
        '%' if flags.is_empty() && width.is_none() => "%".to_string(),
        '%' => return None,
        'Z' => zone_abbreviation(dt.offset().local_minus_utc()),
        c => dt.format(&format!("%{c}")).to_string(),
    };
    match kind {
        Kind::Number(pad, min) => Some(number(&base, pad, min, flags, width)),
        Kind::Text => {
            let mut text = base;
            let name = matches!(conversion, 'a' | 'A' | 'b' | 'B' | 'h');
            if conversion == 'P' {
                // always lower case, whatever the flags say
            } else if flags.contains(&'^') {
                text = text.to_uppercase();
            } else if flags.contains(&'#') && (name || matches!(conversion, 'p' | 'Z')) {
                // glibc swaps the case: upper for the names, lower for am/pm
                // and the zone name
                text = if name {
                    text.to_uppercase()
                } else {
                    text.to_lowercase()
                };
            }
            // `-` leaves the text as it is, width and all; `%F` is a number
            // to the padding: zeros
            if flags.contains(&'-') {
                return Some(text);
            }
            let zeros = conversion == 'F' && !flags.contains(&'_');
            Some(pad_text(text, zeros || flags.contains(&'0'), width))
        }
    }
}

/// A number with the pad character and width the flags ask for
fn number(base: &str, pad: char, min: usize, flags: &[char], width: Option<usize>) -> String {
    let (sign, digits) = match base.strip_prefix(['-', '+']) {
        Some(rest) => (&base[..1], rest),
        None => ("", base),
    };
    let trimmed = digits.trim_start_matches([' ', '0']);
    let trimmed = if trimmed.is_empty() { "0" } else { trimmed };
    // the last of the flags that choose the padding wins
    let choice = flags.iter().rev().find(|f| matches!(f, '_' | '-' | '0'));
    let (pad, min) = match choice {
        Some('-') => (pad, 0),
        Some('_') => (' ', width.unwrap_or(min)),
        Some('0') => ('0', width.unwrap_or(min)),
        _ => (pad, width.unwrap_or(min)),
    };
    let used = sign.len() + trimmed.len();
    let fill = min.saturating_sub(used);
    if pad == '0' {
        format!("{sign}{}{trimmed}", "0".repeat(fill))
    } else {
        format!("{}{sign}{trimmed}", " ".repeat(fill))
    }
}

/// Text padded on the left to the width, with zeros or spaces
fn pad_text(text: String, zeros: bool, width: Option<usize>) -> String {
    let Some(width) = width else {
        return text;
    };
    let fill = width.saturating_sub(text.chars().count());
    let pad = if zeros { "0" } else { " " };
    format!("{}{text}", pad.repeat(fill))
}

/// `%N`: the digits of a fraction, so the width cuts them and a `_` or `-`
/// works on the right: `-` drops the trailing zeros, `_` turns them to spaces
fn nanoseconds(nanos: u32, flags: &[char], width: Option<usize>) -> String {
    let mut digits = format!("{nanos:09}");
    let choice = flags.iter().rev().find(|f| matches!(f, '_' | '-'));
    let trimmed = digits.trim_end_matches('0').len().max(1);
    let keep = match choice {
        Some(_) => trimmed,
        None => 9,
    };
    let fill = if choice == Some(&'_') { ' ' } else { '0' };
    let width = width.unwrap_or(if choice == Some(&'-') { keep } else { 9 });
    digits.truncate(keep);
    if width < digits.len() {
        digits.truncate(width);
    }
    while choice != Some(&'-') && digits.len() < width {
        digits.push(fill);
    }
    digits
}

/// `%z`: the sign, then `hhmm` as a number that fills the width with zeros
/// (the sign counts in the width; `-` drops the zeros, `_` makes them spaces)
fn offset_number(dt: &DateTime<Local>, flags: &[char], width: Option<usize>) -> String {
    let seconds = dt.offset().local_minus_utc();
    let sign = if seconds < 0 { '-' } else { '+' };
    let abs = seconds.unsigned_abs();
    let value = (abs / 3600) * 100 + abs / 60 % 60;
    let choice = flags.iter().rev().find(|f| matches!(f, '_' | '-' | '0'));
    let min = if choice == Some(&'-') {
        0
    } else {
        width.unwrap_or(5)
    };
    let digits = value.to_string();
    let fill = min.saturating_sub(1 + digits.len());
    if choice == Some(&'_') {
        format!("{}{sign}{digits}", " ".repeat(fill))
    } else {
        format!("{sign}{}{digits}", "0".repeat(fill))
    }
}

/// `%:z`, `%::z` and `%:::z`
fn offset(dt: &DateTime<Local>, colons: usize) -> String {
    let seconds = dt.offset().local_minus_utc();
    let sign = if seconds < 0 { '-' } else { '+' };
    let abs = seconds.unsigned_abs();
    let (h, m, s) = (abs / 3600, abs / 60 % 60, abs % 60);
    match colons {
        1 => format!("{sign}{h:02}:{m:02}"),
        2 => format!("{sign}{h:02}:{m:02}:{s:02}"),
        _ if s != 0 => format!("{sign}{h:02}:{m:02}:{s:02}"),
        _ if m != 0 => format!("{sign}{h:02}:{m:02}"),
        _ => format!("{sign}{h:02}"),
    }
}

/// The abbreviation of the local time zone for an offset (`CST`, `IST`, `UTC`),
/// read from the time zone file the way libc finds it: `TZ`, else
/// `/etc/localtime`. chrono knows the offsets but not the names.
fn zone_abbreviation(offset: i32) -> String {
    static ZONE: OnceLock<Option<Zone>> = OnceLock::new();
    let zone = ZONE.get_or_init(|| {
        let path = zone_file()?;
        Zone::parse(&std::fs::read(path).ok()?)
    });
    if let Some(name) = zone.as_ref().and_then(|z| z.abbreviation(offset)) {
        return name;
    }
    // no file, or no type with this offset: the way tzdata names such a zone
    let abs = offset.unsigned_abs();
    let sign = if offset < 0 { '-' } else { '+' };
    match (offset, abs / 60 % 60) {
        (0, _) => "UTC".to_string(),
        (_, 0) => format!("{sign}{:02}", abs / 3600),
        (_, m) => format!("{sign}{:02}{m:02}", abs / 3600),
    }
}

fn zone_file() -> Option<PathBuf> {
    let Some(tz) = std::env::var("TZ").ok() else {
        return Some(PathBuf::from("/etc/localtime"));
    };
    let name = tz.strip_prefix(':').unwrap_or(&tz);
    if name.is_empty() {
        return Some(PathBuf::from("UTC")).and_then(|p| find_zone(&p));
    }
    find_zone(Path::new(name))
}

fn find_zone(name: &Path) -> Option<PathBuf> {
    if name.is_absolute() {
        return Some(name.to_path_buf());
    }
    // a name with `..` is not a zone
    if name
        .components()
        .any(|c| c == std::path::Component::ParentDir)
    {
        return None;
    }
    [
        "/usr/share/zoneinfo",
        "/usr/lib/zoneinfo",
        "/usr/share/lib/zoneinfo",
        "/etc/zoneinfo",
    ]
    .iter()
    .map(|dir| Path::new(dir).join(name))
    .find(|p| p.is_file())
}

/// The types of a TZif file: what the abbreviation of an offset is
struct Zone {
    /// (offset in seconds, abbreviation)
    types: Vec<(i32, String)>,
    /// the type in force after each transition, in time order
    after: Vec<usize>,
}

impl Zone {
    /// Reads the 64-bit block of a TZif file (the 32-bit one of version 1)
    fn parse(data: &[u8]) -> Option<Self> {
        fn be32(d: &[u8], at: usize) -> Option<u32> {
            Some(u32::from_be_bytes(d.get(at..at + 4)?.try_into().ok()?))
        }
        if data.get(..4)? != b"TZif" {
            return None;
        }
        let counts = |at: usize| -> Option<[usize; 6]> {
            let mut c = [0usize; 6];
            for (i, slot) in c.iter_mut().enumerate() {
                *slot = be32(data, at + 20 + 4 * i)? as usize;
            }
            Some(c)
        };
        let [isut, isstd, leap, time, typ, chars] = counts(0)?;
        let mut at = 44;
        let mut time_size = 4;
        let mut counts_now = [isut, isstd, leap, time, typ, chars];
        if data.get(4).is_some_and(|v| *v >= b'2') {
            let skip = time * 4 + time + typ * 6 + chars + leap * 8 + isstd + isut;
            let second = 44 + skip;
            if data.get(second..second + 4)? == b"TZif" {
                counts_now = counts(second)?;
                at = second + 44;
                time_size = 8;
            }
        }
        let [_, _, _, time, typ, chars] = counts_now;
        let indexes = at + time * time_size;
        let types_at = indexes + time;
        let names_at = types_at + typ * 6;
        let names = data.get(names_at..names_at + chars)?;
        let mut types = Vec::with_capacity(typ);
        for i in 0..typ {
            let entry = types_at + i * 6;
            let offset = be32(data, entry)? as i32;
            let name_at = usize::from(*data.get(entry + 5)?);
            let tail = names.get(name_at..)?;
            let end = tail.iter().position(|b| *b == 0)?;
            types.push((offset, String::from_utf8_lossy(&tail[..end]).into_owned()));
        }
        let after = data
            .get(indexes..indexes + time)?
            .iter()
            .map(|i| usize::from(*i))
            .collect();
        Some(Self { types, after })
    }

    /// The abbreviation of the type with this offset that was in force last
    fn abbreviation(&self, offset: i32) -> Option<String> {
        let last_use = |index: usize| self.after.iter().rposition(|t| *t == index);
        (0..self.types.len())
            .filter(|i| self.types[*i].0 == offset)
            .max_by_key(|i| last_use(*i).map_or(0, |p| p + 1))
            .map(|i| self.types[i].1.clone())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;

    fn at() -> DateTime<Local> {
        // the zone of the machine: only the fields that do not depend on it
        // are checked in the text below
        Local.timestamp_opt(1_700_000_000, 123_456_789).unwrap()
    }

    #[test]
    fn plain_conversions_keep_their_usual_padding() {
        let dt = at();
        assert_eq!(
            format(&dt, "%Y|%j|%u"),
            format!(
                "{}|{}|{}",
                dt.format("%Y"),
                dt.format("%j"),
                dt.format("%u")
            )
        );
        assert_eq!(format(&dt, "100%%"), "100%");
    }

    #[test]
    fn flags_change_the_padding_and_the_case() {
        let dt = Local.with_ymd_and_hms(2024, 3, 5, 7, 8, 9).unwrap();
        assert_eq!(format(&dt, "%d|%-d|%_d|%e|%-e|%0e"), "05|5| 5| 5|5|05");
        assert_eq!(format(&dt, "%^b|%#b|%^A|%#p|%P"), "MAR|MAR|TUESDAY|am|am");
        assert_eq!(format(&dt, "%3d|%10Y|%_5m|%-5m"), "005|0000002024|    3|3");
    }

    #[test]
    fn nanoseconds_and_the_epoch() {
        let dt = at();
        assert_eq!(format(&dt, "%N|%3N|%6N"), "123456789|123|123456");
        assert_eq!(format(&dt, "%s"), "1700000000");
    }

    #[test]
    fn unknown_sequences_are_printed_as_they_are() {
        let dt = at();
        assert_eq!(format(&dt, "%Q|%i|%E|%"), "%Q|%i|%E|%");
        assert_eq!(format(&dt, "%:y"), "%:y");
        assert_eq!(format(&dt, "50%"), "50%");
    }

    #[test]
    fn the_colon_forms_of_the_offset_have_the_gnu_shape() {
        let dt = at();
        let shown = format(&dt, "%:z|%::z|%:::z");
        let parts: Vec<&str> = shown.split('|').collect();
        assert_eq!(parts[0].len(), 6);
        assert_eq!(parts[1].len(), 9);
        assert!(parts[2].len() == 3 || parts[2].len() == 6, "{shown}");
    }

    /// A TZif version 1 file with the given (offset, name) types and the types
    /// in force after one transition each
    fn tzif(types: &[(i32, &str)], after: &[u8]) -> Vec<u8> {
        let mut names = Vec::new();
        let mut entries = Vec::new();
        for (offset, name) in types {
            entries.extend(offset.to_be_bytes());
            entries.push(0);
            entries.push(names.len() as u8);
            names.extend(name.bytes());
            names.push(0);
        }
        let mut out = b"TZif".to_vec();
        out.extend([0u8; 16]);
        for count in [0, 0, 0, after.len(), types.len(), names.len()] {
            out.extend((count as u32).to_be_bytes());
        }
        for i in 0..after.len() {
            out.extend((i as u32).to_be_bytes());
        }
        out.extend(after);
        out.extend(entries);
        out.extend(names);
        out
    }

    #[test]
    fn the_zone_abbreviation_is_the_name_of_the_offset_in_force() {
        let data = tzif(
            &[(-21_600, "CST"), (-18_000, "CDT"), (-25_200, "MST")],
            &[0, 1, 0, 1],
        );
        let zone = Zone::parse(&data).unwrap();
        assert_eq!(zone.abbreviation(-21_600).as_deref(), Some("CST"));
        assert_eq!(zone.abbreviation(-18_000).as_deref(), Some("CDT"));
        assert_eq!(zone.abbreviation(-25_200).as_deref(), Some("MST"));
        assert_eq!(zone.abbreviation(3600), None);
    }

    #[test]
    fn a_broken_zone_file_is_not_a_panic() {
        assert!(Zone::parse(b"").is_none());
        assert!(Zone::parse(b"TZif").is_none());
        let mut data = tzif(&[(0, "UTC")], &[]);
        data.truncate(50);
        assert!(Zone::parse(&data).is_none());
    }

    #[test]
    fn a_percent_with_a_flag_is_literal() {
        let dt = at();
        assert_eq!(format(&dt, "%-%|%%"), "%-%|%");
    }
}
