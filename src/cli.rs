use crate::quoting::QuotingStyle;
use clap::builder::{PossibleValue, TypedValueParser};
use clap::error::ErrorKind;
use clap::{
    Arg, ArgAction, ArgMatches, Command, CommandFactory, FromArgMatches, Parser, ValueEnum,
    ValueHint,
};
use std::ffi::OsString;
use std::str::FromStr;

/// Value parser for an enum option that takes any unambiguous prefix, and
/// still lists the values for `--help` and the shell completions
pub struct PrefixParser<T>(std::marker::PhantomData<fn() -> T>);

impl<T> PrefixParser<T> {
    pub const fn new() -> Self {
        Self(std::marker::PhantomData)
    }
}

impl<T> Clone for PrefixParser<T> {
    fn clone(&self) -> Self {
        Self::new()
    }
}

/// The values GNU ls lists in its error messages, one group per value: the
/// first name and then its aliases, in GNU's order
pub trait Choices {
    const LIST: &'static [&'static [&'static str]];
}

impl Choices for SortField {
    const LIST: &'static [&'static [&'static str]] = &[
        &["none"],
        &["size"],
        &["time"],
        &["version"],
        &["extension"],
        &["name"],
        &["width"],
    ];
}

impl Choices for FormatWord {
    const LIST: &'static [&'static [&'static str]] = &[
        &["verbose", "long"],
        &["commas"],
        &["horizontal", "across"],
        &["vertical"],
        &["single-column"],
    ];
}

impl Choices for ColorWhen {
    const LIST: &'static [&'static [&'static str]] = &[
        &["always", "yes", "force"],
        &["never", "no", "none"],
        &["auto", "tty", "if-tty"],
    ];
}

impl Choices for HyperlinkWhen {
    const LIST: &'static [&'static [&'static str]] = ColorWhen::LIST;
}

impl Choices for TimeField {
    const LIST: &'static [&'static [&'static str]] = &[
        &["atime", "access", "use"],
        &["ctime", "status"],
        &["mtime", "modification"],
        &["birth", "creation"],
    ];
}

impl Choices for IndicatorStyle {
    const LIST: &'static [&'static [&'static str]] =
        &[&["none"], &["slash"], &["file-type"], &["classify"]];
}

impl Choices for QuotingStyle {
    const LIST: &'static [&'static [&'static str]] = &[
        &["literal"],
        &["shell"],
        &["shell-always"],
        &["shell-escape"],
        &["shell-escape-always"],
        &["c"],
        &["c-maybe"],
        &["escape"],
        &["locale"],
        &["clocale"],
    ];
}

/// Quotes a word of the command line for a message, as GNU ls does:
/// `‘word’` in a UTF-8 locale, else `'word'`
pub fn quote_word(word: &str) -> String {
    use crate::quoting::{Quoter, locale_is_c, locale_is_utf8};
    let quoter = Quoter::new(QuotingStyle::Locale, false)
        .with_utf8(locale_is_utf8())
        .with_c_locale(locale_is_c());
    String::from_utf8_lossy(&quoter.quote(word.as_bytes())).into_owned()
}

/// An error that carries the whole message GNU ls would print, so that
/// `Args::parse_resolved` can print it as GNU does and pick the exit status
fn gnu_error(kind: ErrorKind, message: String) -> clap::Error {
    use clap::error::{ContextKind, ContextValue};
    let mut error = clap::Error::new(kind);
    error.insert(ContextKind::Custom, ContextValue::String(message));
    error
}

/// A value parser whose errors are complete GNU messages
#[derive(Clone)]
pub struct Checked<T>(fn(&str) -> Result<T, String>);

impl<T: Clone + Send + Sync + 'static> TypedValueParser for Checked<T> {
    type Value = T;

    fn parse_ref(
        &self,
        cmd: &Command,
        _arg: Option<&Arg>,
        value: &std::ffi::OsStr,
    ) -> Result<T, clap::Error> {
        let Some(text) = value.to_str() else {
            return Err(cmd.clone().error(ErrorKind::InvalidUtf8, "invalid UTF-8"));
        };
        (self.0)(text).map_err(|message| gnu_error(ErrorKind::ValueValidation, message))
    }
}

/// The text of GNU's `argmatch` errors: the bad word, the option, the choices
fn argmatch_message(problem: &str, word: &str, option: &str, list: &[&[&str]]) -> String {
    let mut text = format!(
        "{problem} argument {} for {}\nValid arguments are:",
        quote_word(word),
        quote_word(option)
    );
    for group in list {
        let names: Vec<String> = group.iter().map(|n| quote_word(n)).collect();
        text.push_str("\n  - ");
        text.push_str(&names.join(", "));
    }
    text
}

/// Parses a width or tab size as GNU does: digits only, and a number too big
/// for the type is as good as unlimited
fn parse_columns(what: &'static str, value: &str) -> Result<usize, String> {
    if !value.is_empty() && value.bytes().all(|b| b.is_ascii_digit()) {
        return Ok(value.parse().unwrap_or(usize::MAX));
    }
    Err(format!("invalid {what}: {}", quote_word(value)))
}

pub fn parse_line_width(value: &str) -> Result<usize, String> {
    parse_columns("line width", value)
}

pub fn parse_tab_size(value: &str) -> Result<usize, String> {
    parse_columns("tab size", value)
}

/// Parses `--time-style`: a prefix of `full-iso`, `long-iso`, `iso` or
/// `locale`, or `+FORMAT`. With `posix-` in front, the style applies outside
/// the `C` locale only.
fn lenient_time_style(value: &str) -> Result<TimeStyle, String> {
    Ok(parse_time_style(value).unwrap_or_else(TimeStyle::Bad))
}

pub fn parse_time_style(value: &str) -> Result<TimeStyle, String> {
    let bad = || {
        let mut text = format!(
            "invalid argument {} for {}\nValid arguments are:",
            quote_word(value),
            quote_word("time style")
        );
        text.push_str(
            "\n  - [posix-]full-iso\n  - [posix-]long-iso\n  - [posix-]iso\n  - [posix-]locale\n  - +FORMAT (e.g., +%H:%M) for a 'date'-style format",
        );
        text
    };
    if value.starts_with('+') {
        return value.parse().map_err(|_| bad());
    }
    let (posix, word) = match value.strip_prefix("posix-") {
        Some(rest) => (true, rest),
        None => (false, value),
    };
    let names = ["full-iso", "long-iso", "iso", "locale"];
    let style = if let Some(i) = names.iter().position(|n| *n == word) {
        i
    } else {
        let hits: Vec<usize> = names
            .iter()
            .enumerate()
            .filter(|(_, n)| !word.is_empty() && n.starts_with(word))
            .map(|(i, _)| i)
            .collect();
        match hits.as_slice() {
            [i] => *i,
            _ => return Err(bad()),
        }
    };
    if posix && crate::quoting::locale_is_c() {
        return Ok(TimeStyle::Locale);
    }
    Ok(match style {
        0 => TimeStyle::FullIso,
        1 => TimeStyle::LongIso,
        2 => TimeStyle::Iso,
        _ => TimeStyle::Locale,
    })
}

impl<T: ValueEnum + Choices + Clone + Send + Sync + 'static> TypedValueParser for PrefixParser<T> {
    type Value = T;

    fn parse_ref(
        &self,
        cmd: &Command,
        arg: Option<&Arg>,
        value: &std::ffi::OsStr,
    ) -> Result<T, clap::Error> {
        let option = arg
            .and_then(|a| a.get_long())
            .map_or_else(String::new, |long| format!("--{long}"));
        let text = value
            .to_str()
            .ok_or_else(|| cmd.clone().error(ErrorKind::InvalidUtf8, "invalid UTF-8"))?;
        enum_prefix::<T>(text).map_err(|ambiguous| {
            let problem = if ambiguous { "ambiguous" } else { "invalid" };
            gnu_error(
                ErrorKind::InvalidValue,
                argmatch_message(problem, text, &option, T::LIST),
            )
        })
    }

    fn possible_values(&self) -> Option<Box<dyn Iterator<Item = PossibleValue> + '_>> {
        Some(Box::new(
            T::value_variants()
                .iter()
                .filter_map(|v| v.to_possible_value()),
        ))
    }
}

/// Parses an enum value, accepting any unambiguous prefix as GNU ls does
/// (`--sort=t` is `--sort=time`). The error says whether the word is
/// ambiguous (else it matches nothing).
pub fn enum_prefix<T: ValueEnum + Clone>(value: &str) -> Result<T, bool> {
    let variants = T::value_variants();
    let mut hits: Vec<usize> = Vec::new();
    for (i, v) in variants.iter().enumerate() {
        let Some(pv) = v.to_possible_value() else {
            continue;
        };
        if pv.get_name_and_aliases().any(|n| n == value) {
            return Ok(v.clone());
        }
        if pv.get_name_and_aliases().any(|n| n.starts_with(value)) {
            hits.push(i);
        }
    }
    match hits.as_slice() {
        [i] if !value.is_empty() => Ok(variants[*i].clone()),
        [] => Err(false),
        _ => Err(true),
    }
}

/// Sort keys for directory listing
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, ValueEnum)]
pub enum SortField {
    /// Sort by name (default)
    #[default]
    Name,
    /// Directory order, no sorting
    None,
    /// Sort by file size, largest first
    Size,
    /// Sort by time, newest first
    Time,
    /// Sort by extension
    Extension,
    /// Sort by version number in names
    Version,
    /// Sort by the display width of the name, narrowest first
    Width,
}

/// When names are links to their files (--hyperlink)
#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum HyperlinkWhen {
    #[value(alias = "yes", alias = "force")]
    Always,
    #[value(alias = "tty", alias = "if-tty")]
    Auto,
    #[value(alias = "no", alias = "none")]
    Never,
}

/// Which timestamp is shown (-l) and used for time sorting (-t)
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, ValueEnum)]
pub enum TimeField {
    #[default]
    #[value(alias = "mtime", alias = "modification")]
    Modified,
    #[value(alias = "atime", alias = "access", alias = "use")]
    Accessed,
    #[value(alias = "ctime", alias = "status")]
    Changed,
    #[value(alias = "creation")]
    Birth,
}

/// Format selected by --format
#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum FormatWord {
    Across,
    Commas,
    Horizontal,
    Long,
    SingleColumn,
    Verbose,
    Vertical,
}

/// Indicator appended to names (-F, -p, --file-type, --indicator-style)
#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum IndicatorStyle {
    None,
    Slash,
    FileType,
    Classify,
}

/// Date format used by long listings
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TimeStyle {
    Locale,
    Iso,
    LongIso,
    FullIso,
    Custom(String),
    /// A style GNU ls rejects, with its message. Only a long listing needs a
    /// style, so only then is it an error.
    Bad(String),
}

impl FromStr for TimeStyle {
    type Err = String;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        match value {
            "locale" => Ok(Self::Locale),
            "iso" => Ok(Self::Iso),
            "long-iso" => Ok(Self::LongIso),
            "full-iso" => Ok(Self::FullIso),
            _ if value.starts_with('+') => {
                let format = &value[1..];
                Ok(Self::Custom(format.to_string()))
            }
            _ => Err("invalid --time-style argument".to_string()),
        }
    }
}

/// A block size for `--block-size`: how many bytes one unit is, and the
/// suffix GNU ls prints after sizes (only when the option was a bare unit).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BlockSize {
    pub bytes: u64,
    pub suffix: &'static str,
}

impl BlockSize {
    /// A plain size without a suffix
    #[cfg(test)]
    pub const fn of(bytes: u64) -> Self {
        Self { bytes, suffix: "" }
    }
}

/// (spelling, bytes per unit, suffix printed for a bare unit)
const UNITS: [(&str, u64, &str); 18] = [
    ("K", 1 << 10, "K"),
    ("M", 1 << 20, "M"),
    ("G", 1 << 30, "G"),
    ("T", 1 << 40, "T"),
    ("P", 1 << 50, "P"),
    ("E", 1 << 60, "E"),
    ("KiB", 1 << 10, "KiB"),
    ("MiB", 1 << 20, "MiB"),
    ("GiB", 1 << 30, "GiB"),
    ("TiB", 1 << 40, "TiB"),
    ("PiB", 1 << 50, "PiB"),
    ("EiB", 1 << 60, "EiB"),
    ("KB", 1_000, "kB"),
    ("kB", 1_000, "kB"),
    ("MB", 1_000_000, "MB"),
    ("GB", 1_000_000_000, "GB"),
    ("TB", 1_000_000_000_000, "TB"),
    ("PB", 1_000_000_000_000_000, "PB"),
];

/// Parses a GNU block size: an optional positive integer and an optional
/// unit (`K`, `KiB` and friends are powers of 1024, `KB` and friends powers of
/// 1000). A unit alone means one of it, and then sizes print with its suffix.
pub fn parse_block_size_option(value: &str) -> Result<BlockSize, String> {
    parse_block_size(value).map_err(|why| match why {
        BlockSizeError::Suffix => {
            format!(
                "invalid suffix in --block-size argument {}",
                quote_word(value)
            )
        }
        BlockSizeError::Number => format!("invalid --block-size argument {}", quote_word(value)),
    })
}

/// What is wrong with a block size
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BlockSizeError {
    /// The number is missing, zero or too big
    Number,
    /// The unit is not one GNU ls knows
    Suffix,
}

pub fn parse_block_size(value: &str) -> Result<BlockSize, BlockSizeError> {
    let invalid = || BlockSizeError::Number;
    let split = value
        .find(|c: char| !c.is_ascii_digit())
        .unwrap_or(value.len());
    let (digits, unit) = value.split_at(split);

    let (multiplier, suffix) = if unit.is_empty() {
        (1, "")
    } else if let Some(&(_, bytes, shown)) = UNITS.iter().find(|(name, _, _)| *name == unit) {
        // "K" alone prints with a suffix; "2K" or "1K" does not
        (bytes, if digits.is_empty() { shown } else { "" })
    } else if unit == "EB" {
        (
            1_000_000_000_000_000_000,
            if digits.is_empty() { "EB" } else { "" },
        )
    } else {
        return Err(BlockSizeError::Suffix);
    };

    let count = if digits.is_empty() {
        if unit.is_empty() {
            return Err(invalid());
        }
        1
    } else {
        digits.parse::<u64>().map_err(|_| invalid())?
    };
    match count.checked_mul(multiplier) {
        Some(bytes) if count > 0 => Ok(BlockSize { bytes, suffix }),
        _ => Err(invalid()),
    }
}

/// When to colorize output (--color)
#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum ColorWhen {
    #[value(alias = "yes", alias = "force")]
    Always,
    #[value(alias = "tty", alias = "if-tty")]
    Auto,
    #[value(alias = "no", alias = "none")]
    Never,
}

/// How the short format arranges entries
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Layout {
    /// One entry per line
    Single,
    /// Columns, sorted vertically (-C)
    Columns,
    /// Columns, sorted horizontally (-x)
    Across,
    /// Comma separated, wrapped to the width (-m)
    Commas,
    /// One detailed entry per line (-l)
    Long,
}

/// Output layout picked by the last of -1 -C -x -m -l (and the options that
/// imply -l) on the command line
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LayoutChoice {
    Single,
    Columns,
    Across,
    Commas,
    Long,
}

/// Command-line arguments structure for eka
#[derive(Parser, Debug, Default)]
#[command(name = "eka", version, disable_version_flag = true, about = "A modern replacement for ls", long_about = None)]
#[command(infer_long_args = true, args_override_self = true)]
#[command(disable_help_flag = true)]
pub struct Args {
    /// Print help
    #[arg(long, action = ArgAction::Help)]
    pub help: Option<bool>,

    /// Print the completion script for SHELL and exit
    #[arg(long, value_name = "SHELL", value_enum)]
    pub completions: Option<clap_complete::Shell>,

    /// Layout chosen by the last format option, set by `resolve`
    #[arg(skip)]
    pub layout_choice: Option<LayoutChoice>,

    /// Do not sort, and list all entries (same as -aU)
    #[arg(short = 'f')]
    pub no_sort_all: bool,

    /// Set the layout to WORD: across, commas, horizontal, long,
    /// single-column, verbose or vertical
    #[arg(long, value_parser = PrefixParser::<FormatWord>::new(), value_name = "WORD")]
    pub format: Option<FormatWord>,

    /// List one file per line
    #[arg(short = '1')]
    pub one_per_line: bool,

    /// List entries by columns
    #[arg(short = 'C')]
    pub columns: bool,

    /// List entries by lines instead of by columns
    #[arg(short = 'x')]
    pub across: bool,

    /// Fill the width with a comma separated list of entries
    #[arg(short = 'm')]
    pub commas: bool,

    /// Use a long listing format
    #[arg(short = 'l')]
    pub long: bool,

    /// Like -l, but show numeric user and group IDs
    #[arg(short = 'n', long = "numeric-uid-gid")]
    pub numeric_uid_gid: bool,

    /// Like -l, but do not list the owner
    #[arg(short = 'g')]
    pub no_owner: bool,

    /// Like -l, but do not list the group
    #[arg(short = 'o')]
    pub no_group_short: bool,

    /// In long format, do not print the group column
    #[arg(short = 'G', long = "no-group")]
    pub no_group: bool,

    /// Assume tab stops at each COLS (default 8); 0 pads columns with spaces
    #[arg(short = 'T', long = "tabsize", value_name = "COLS", value_parser = Checked(parse_tab_size), allow_hyphen_values = true)]
    pub tabsize: Option<usize>,

    /// Set output width to COLS; 0 means no limit
    #[arg(short = 'w', long = "width", value_name = "COLS", value_parser = Checked(parse_line_width), allow_hyphen_values = true)]
    pub width: Option<usize>,

    /// List directories themselves, not their contents
    #[arg(short = 'd', long = "directory")]
    pub directories: bool,

    /// Do not ignore entries whose names start with a dot
    #[arg(short = 'a', long = "all")]
    pub all: bool,

    /// Do not list implied . and ..
    #[arg(short = 'A', long = "almost-all")]
    pub almost_all: bool,

    /// With -l, print sizes in human readable format (1K 234M 2G)
    #[arg(short = 'h', long = "human-readable")]
    pub human_readable: bool,

    /// Like -h, but use powers of 1000 (1k 234M 2G)
    #[arg(long)]
    pub si: bool,

    /// Print allocated size in blocks
    #[arg(short = 's', long = "size")]
    pub size: bool,

    /// Use 1024-byte blocks (the default)
    #[arg(short = 'k', long = "kibibytes")]
    pub kibibytes: bool,

    /// Scale displayed sizes by SIZE bytes
    #[arg(long, value_name = "SIZE", value_parser = Checked(parse_block_size_option))]
    pub block_size: Option<BlockSize>,

    /// Append indicator (one of */=>@|) to entries
    #[arg(short = 'F')]
    pub classify: bool,

    /// Likewise -F, when WHEN is always, auto or never (default: always)
    #[arg(
        long = "classify",
        value_parser = PrefixParser::<ColorWhen>::new(),
        value_name = "WHEN",
        num_args = 0..=1,
        require_equals = true,
        default_missing_value = "always"
    )]
    pub classify_when: Option<ColorWhen>,

    /// Append an indicator to directories (-p), or choose the style: none,
    /// slash, file-type or classify
    #[arg(short = 'p', long = "indicator-style", value_name = "STYLE", value_parser = PrefixParser::<IndicatorStyle>::new(), default_missing_value = "slash", num_args = 0..=1, require_equals = true)]
    pub indicator_style: Option<IndicatorStyle>,

    /// Likewise -F, except do not append `*`
    #[arg(long = "file-type")]
    pub file_type: bool,

    /// List subdirectories recursively
    #[arg(short = 'R', long = "recursive")]
    pub recursive: bool,

    /// Sort by file size, largest first
    #[arg(short = 'S')]
    pub sort_size: bool,

    /// Sort by time, newest first
    #[arg(short = 't')]
    pub sort_time: bool,

    /// Sort by version number in names
    #[arg(short = 'v')]
    pub sort_version: bool,

    /// Sort by extension
    #[arg(short = 'X')]
    pub sort_extension: bool,

    /// Do not sort; list entries in directory order
    #[arg(short = 'U')]
    pub sort_none: bool,

    /// With -lt: sort by, and show, access time; with -l: show access time
    /// and sort by name; otherwise: sort by access time, newest first
    #[arg(short = 'u')]
    pub sort_access: bool,

    /// With -lt: sort by, and show, ctime; with -l: show ctime and sort by
    /// name; otherwise: sort by ctime, newest first
    #[arg(short = 'c')]
    pub sort_change: bool,

    /// Select the timestamp shown by -l and used by -t
    #[arg(long = "time", value_parser = PrefixParser::<TimeField>::new(), value_name = "WORD")]
    pub time: Option<TimeField>,

    /// Select the timestamp format used by -l
    #[arg(long = "time-style", value_name = "STYLE", value_parser = Checked(lenient_time_style), allow_hyphen_values = true)]
    pub time_style: Option<TimeStyle>,

    /// Like -l --time-style=full-iso
    #[arg(long = "full-time")]
    pub full_time: bool,

    /// Reverse order while sorting
    #[arg(short = 'r', long = "reverse")]
    pub reverse: bool,

    /// List directories before other entries
    #[arg(long = "group-directories-first")]
    pub group_directories_first: bool,

    /// Do not list entries matching PATTERN
    #[arg(short = 'I', long = "ignore", value_name = "PATTERN", action = ArgAction::Append)]
    pub ignore: Vec<String>,

    /// Do not list entries matching PATTERN unless -a or -A is given
    #[arg(long = "hide", value_name = "PATTERN", action = ArgAction::Append)]
    pub hide: Vec<String>,

    /// Do not list entries ending in ~
    #[arg(short = 'B', long = "ignore-backups")]
    pub ignore_backups: bool,

    /// Print entry names without quoting
    #[arg(short = 'N', long = "literal")]
    pub literal: bool,

    /// Print C-style escapes for nongraphic characters
    #[arg(short = 'b', long = "escape")]
    pub escape: bool,

    /// Enclose entry names in double quotes
    #[arg(short = 'Q', long = "quote-name")]
    pub quote_name: bool,

    /// Print ? instead of nongraphic characters
    #[arg(short = 'q', long = "hide-control-chars")]
    pub hide_control_chars: bool,

    /// Show nongraphic characters as is (the default when not a terminal)
    #[arg(long = "show-control-chars")]
    pub show_control_chars: bool,

    /// Use quoting style WORD for entry names
    #[arg(long = "quoting-style", value_parser = PrefixParser::<QuotingStyle>::new(), value_name = "WORD")]
    pub quoting_style: Option<QuotingStyle>,

    /// Print the index number of each file
    #[arg(short = 'i', long = "inode")]
    pub inode: bool,

    /// Follow symbolic links listed on the command line
    #[arg(short = 'H', long = "dereference-command-line")]
    pub deref_cmdline: bool,

    /// When showing file information for a symbolic link, show the
    /// information for the file the link references
    #[arg(short = 'L', long = "dereference")]
    pub deref_all: bool,

    /// Follow a symbolic link listed on the command line only when it points to a directory
    #[arg(long = "dereference-command-line-symlink-to-dir")]
    pub deref_cmdline_dir: bool,

    /// Do not follow symbolic links (default; overrides -H and -L)
    #[arg(short = 'P')]
    pub no_deref: bool,

    /// Sort by WORD instead of name
    #[arg(long, value_parser = PrefixParser::<SortField>::new(), value_name = "WORD")]
    pub sort: Option<SortField>,

    /// Colorize the output
    #[arg(
        long,
        value_parser = PrefixParser::<ColorWhen>::new(),
        value_name = "WHEN",
        num_args = 0..=1,
        require_equals = true,
        default_missing_value = "always"
    )]
    pub color: Option<ColorWhen>,

    /// Print the author of each file in the long format (the owner)
    #[arg(long = "author")]
    pub author: bool,

    /// Print the security context of each file (`?` when it has none)
    #[arg(short = 'Z', long = "context")]
    pub context: bool,

    /// End each line with NUL, not newline, and list one name per line
    #[arg(long = "zero")]
    pub zero: bool,

    /// Link each name to its file with an OSC 8 hyperlink
    #[arg(
        long,
        value_parser = PrefixParser::<HyperlinkWhen>::new(),
        value_name = "WHEN",
        num_args = 0..=1,
        require_equals = true,
        default_missing_value = "always"
    )]
    pub hyperlink: Option<HyperlinkWhen>,

    /// Files or directories to list
    #[arg(value_hint = ValueHint::AnyPath, default_value = ".")]
    pub paths: Vec<String>,
}

/// Writes the completion script of `shell` for the `eka` command
pub fn write_completions(shell: clap_complete::Shell, out: &mut dyn std::io::Write) {
    clap_complete::generate(shell, &mut command(), "eka", out);
}

/// The command, with `--version` and no `-V`: GNU `ls` has no short form, and
/// `-V` would be one more thing to keep
fn command() -> Command {
    Args::command().arg(
        Arg::new("version")
            .long("version")
            .action(ArgAction::Version)
            .help("Print version"),
    )
}

/// The long options of GNU `ls`, in the order of its table. A prefix that fits
/// more than one of them is ambiguous, and the message lists them in this order.
const GNU_LONG_OPTIONS: [&str; 43] = [
    "all",
    "escape",
    "directory",
    "dired",
    "full-time",
    "group-directories-first",
    "human-readable",
    "inode",
    "kibibytes",
    "numeric-uid-gid",
    "no-group",
    "hide-control-chars",
    "reverse",
    "size",
    "width",
    "almost-all",
    "ignore-backups",
    "classify",
    "file-type",
    "si",
    "dereference-command-line",
    "dereference-command-line-symlink-to-dir",
    "hide",
    "ignore",
    "indicator-style",
    "dereference",
    "literal",
    "quote-name",
    "quoting-style",
    "recursive",
    "format",
    "show-control-chars",
    "sort",
    "tabsize",
    "time",
    "time-style",
    "color",
    "hyperlink",
    "block-size",
    "context",
    "author",
    "zero",
    "help",
];

/// The message GNU prints for a long option that is the prefix of several
/// options (`--al`), or `None` when the arguments have no such option. The
/// scan stops at `--`.
fn ambiguous_option<'a>(program: &str, args: impl Iterator<Item = &'a OsString>) -> Option<String> {
    for arg in args {
        let text = arg.to_str()?;
        if text == "--" {
            return None;
        }
        let Some(rest) = text.strip_prefix("--").filter(|r| !r.is_empty()) else {
            continue;
        };
        let name = rest.split('=').next().unwrap_or(rest);
        // `version` is the last of the table; an exact name is never ambiguous
        let mut table = GNU_LONG_OPTIONS.iter().copied().chain(["version"]);
        if table.clone().any(|option| option == name) {
            continue;
        }
        let fits: Vec<String> = table
            .by_ref()
            .filter(|option| option.starts_with(name))
            .map(|option| format!("'--{option}'"))
            .collect();
        if fits.len() > 1 {
            return Some(format!(
                "{program}: option '{text}' is ambiguous; possibilities: {}",
                fits.join(" ")
            ));
        }
    }
    None
}

/// Prints a command-line error the way GNU ls does and exits. A word that is
/// not an option, or an option without its argument, is trouble (2); a bad
/// word for an option with a list of choices is an error of the value (1).
fn exit_with_usage_error(error: &clap::Error) -> ! {
    use clap::error::{ContextKind, ContextValue};
    let word = |kind| match error.get(kind) {
        Some(ContextValue::String(text)) => Some(text.clone()),
        _ => None,
    };
    let program = std::env::args_os()
        .next()
        .map_or_else(|| "eka".to_string(), |a| a.to_string_lossy().into_owned());
    let (message, code, try_help) = if let Some(custom) = word(ContextKind::Custom) {
        let code = if error.kind() == ErrorKind::InvalidValue {
            1
        } else {
            2
        };
        let listed = custom.contains("\nValid arguments are:");
        (format!("eka: {custom}"), code, listed)
    } else {
        let mut arg = word(ContextKind::InvalidArg).unwrap_or_default();
        // clap leaves out the `=value` of an unknown option
        if error.kind() == ErrorKind::UnknownArgument
            && let Some(typed) = std::env::args().find(|a| a.starts_with(&arg))
        {
            arg = typed;
        }
        let name = arg.split_whitespace().next().unwrap_or("").to_string();
        match error.kind() {
            ErrorKind::UnknownArgument if name.starts_with("--") => {
                (format!("{program}: unrecognized option '{arg}'"), 2, true)
            }
            ErrorKind::UnknownArgument => {
                let letter = name.trim_start_matches('-').chars().next().unwrap_or('-');
                (format!("{program}: invalid option -- '{letter}'"), 2, true)
            }
            // The option that lacks its argument ends the command line, and
            // clap names it by its long form even when it was given short
            ErrorKind::InvalidValue if name.starts_with('-') => {
                let last = std::env::args().next_back().unwrap_or_default();
                let message = if last.starts_with("--") {
                    // GNU names the whole option, not the prefix that was typed
                    let typed = last.trim_start_matches("--");
                    let full = GNU_LONG_OPTIONS
                        .iter()
                        .find(|option| **option == typed)
                        .or_else(|| {
                            let mut fits = GNU_LONG_OPTIONS.iter().filter(|o| o.starts_with(typed));
                            fits.next().filter(|_| fits.next().is_none())
                        });
                    let shown = full.map_or(last.clone(), |option| format!("--{option}"));
                    format!("{program}: option '{shown}' requires an argument")
                } else {
                    let letter = last.chars().next_back().unwrap_or('-');
                    format!("{program}: option requires an argument -- '{letter}'")
                };
                (message, 2, true)
            }
            _ => error.exit(),
        }
    };
    eprintln!("{message}");
    if try_help {
        eprintln!("Try '{program} --help' for more information.");
    }
    std::process::exit(code);
}

impl Args {
    /// Parses the command line (or exits with the usage error). Options that
    /// compete for the same setting are resolved so that the last one wins,
    /// as in GNU ls.
    pub fn parse_resolved() -> Self {
        let argv: Vec<OsString> = std::env::args_os().collect();
        let program = argv
            .first()
            .map_or_else(|| "eka".to_string(), |a| a.to_string_lossy().into_owned());
        if let Some(message) = ambiguous_option(&program, argv.iter().skip(1)) {
            eprintln!("{message}\nTry '{program} --help' for more information.");
            std::process::exit(2);
        }
        Self::from_args(argv).unwrap_or_else(|e| exit_with_usage_error(&e))
    }

    pub fn from_args<I, T>(args: I) -> Result<Self, clap::Error>
    where
        I: IntoIterator<Item = T>,
        T: Into<OsString> + Clone,
    {
        let matches = command().try_get_matches_from(args)?;
        let mut parsed = Self::from_arg_matches(&matches)?;
        parsed.resolve(&matches);
        if parsed.is_long()
            && let Some(TimeStyle::Bad(message)) = &parsed.time_style
        {
            return Err(gnu_error(ErrorKind::ValueValidation, message.clone()));
        }
        Ok(parsed)
    }

    /// Settles each group of competing options on the one given last
    fn resolve(&mut self, m: &ArgMatches) {
        // Position of the last occurrence of the option, if it was given
        let at = |id: &str| {
            // Flags that were not given still have an implicit default value
            if m.value_source(id) == Some(clap::parser::ValueSource::CommandLine) {
                m.indices_of(id).and_then(|i| i.max())
            } else {
                None
            }
        };
        let last = |ids: &[&'static str]| -> Option<&'static str> {
            ids.iter()
                .filter_map(|id| at(id).map(|i| (i, *id)))
                .max()
                .map(|(_, id)| id)
        };

        // -1 has no effect after a long format option, as in GNU ls
        let mut occurrences: Vec<(usize, &str)> = [
            "one_per_line",
            "columns",
            "across",
            "commas",
            "long",
            "numeric_uid_gid",
            "no_owner",
            "no_group_short",
            "full_time",
            "format",
            "zero",
        ]
        .into_iter()
        .filter(|id| m.value_source(id) == Some(clap::parser::ValueSource::CommandLine))
        .flat_map(|id| m.indices_of(id).into_iter().flatten().map(move |i| (i, id)))
        .collect();
        occurrences.sort();
        for (_, id) in occurrences {
            let choice = match id {
                // --zero asks for one entry per line, which a format option
                // given after it replaces (and -l is not undone, as with -1)
                "one_per_line" | "zero" => LayoutChoice::Single,
                "columns" => LayoutChoice::Columns,
                "across" => LayoutChoice::Across,
                "commas" => LayoutChoice::Commas,
                "format" => match self.format {
                    Some(FormatWord::Across | FormatWord::Horizontal) => LayoutChoice::Across,
                    Some(FormatWord::Commas) => LayoutChoice::Commas,
                    Some(FormatWord::SingleColumn) => LayoutChoice::Single,
                    Some(FormatWord::Vertical) => LayoutChoice::Columns,
                    _ => LayoutChoice::Long,
                },
                _ => LayoutChoice::Long,
            };
            if choice == LayoutChoice::Single && self.layout_choice == Some(LayoutChoice::Long) {
                continue;
            }
            self.layout_choice = Some(choice);
        }

        // --classify=WHEN only ever turns -F on: `never`, or `auto` away from a
        // terminal, leaves the style that other options chose, as in GNU
        let classify_now = match self.classify_when {
            Some(ColorWhen::Always) => true,
            Some(ColorWhen::Auto) => std::io::IsTerminal::is_terminal(&std::io::stdout()),
            _ => false,
        };
        let styles: &[&str] = if classify_now {
            &["classify", "classify_when", "indicator_style", "file_type"]
        } else {
            &["classify", "indicator_style", "file_type"]
        };
        if let Some(id) = last(styles) {
            self.indicator_style = match id {
                "classify" | "classify_when" => Some(IndicatorStyle::Classify),
                "file_type" => Some(IndicatorStyle::FileType),
                _ => self.indicator_style,
            };
        }

        if let Some(id) = last(&[
            "sort",
            "sort_none",
            "no_sort_all",
            "sort_size",
            "sort_time",
            "sort_version",
            "sort_extension",
        ]) {
            self.sort = match id {
                "sort_none" | "no_sort_all" => Some(SortField::None),
                "sort_size" => Some(SortField::Size),
                "sort_time" => Some(SortField::Time),
                "sort_version" => Some(SortField::Version),
                "sort_extension" => Some(SortField::Extension),
                _ => self.sort,
            };
        }

        if let Some(id) = last(&["sort_access", "sort_change", "time"]) {
            self.time = match id {
                "sort_access" => Some(TimeField::Accessed),
                "sort_change" => Some(TimeField::Changed),
                _ => self.time,
            };
        }

        if let Some(id) = last(&["quote_name", "escape", "literal", "quoting_style", "zero"]) {
            self.quoting_style = match id {
                "quote_name" => Some(QuotingStyle::C),
                "escape" => Some(QuotingStyle::Escape),
                // --zero lists names as they are, like -N
                "literal" | "zero" => Some(QuotingStyle::Literal),
                _ => self.quoting_style,
            };
        }

        if let Some(id) = last(&["hide_control_chars", "show_control_chars", "zero"]) {
            // --zero also shows control characters, since names end at a NUL
            self.show_control_chars = id != "hide_control_chars";
            self.hide_control_chars = !self.show_control_chars;
        }

        if let Some(id) = last(&[
            "deref_cmdline",
            "deref_all",
            "no_deref",
            "deref_cmdline_dir",
        ]) {
            self.deref_cmdline = id == "deref_cmdline";
            self.deref_all = id == "deref_all";
            self.no_deref = id == "no_deref";
            self.deref_cmdline_dir = id == "deref_cmdline_dir";
        }

        // -f is -a plus an unsorted listing (handled above)
        if let Some(id) = last(&["all", "almost_all", "no_sort_all"]) {
            self.all = id != "almost_all";
            self.almost_all = id == "almost_all";
            self.no_sort_all = false;
        } else {
            self.no_sort_all = false;
        }

        // -h, --si and --block-size decide whether sizes are scaled to K, M, G;
        // -k and --block-size decide the block size. -k does not undo -h.
        let human = last(&["human_readable", "si", "block_size"]);
        let blocks = last(&["kibibytes", "block_size"]);
        if human.is_some() || blocks.is_some() {
            self.human_readable = human == Some("human_readable");
            self.si = human == Some("si");
            self.kibibytes = blocks == Some("kibibytes");
            if self.human() || blocks == Some("kibibytes") {
                self.block_size = None;
            }
        }
    }

    /// Whether any option requires the long listing format.
    pub fn is_long(&self) -> bool {
        if let Some(choice) = self.layout_choice {
            return choice == LayoutChoice::Long;
        }
        self.long
            || self.numeric_uid_gid
            || self.no_owner
            || self.no_group_short
            || self.full_time
            || matches!(self.format, Some(FormatWord::Long | FormatWord::Verbose))
    }

    /// Sort key: the last of --sort=WORD, -U, -S, -t, -v, -X (see `resolve`);
    /// without one, time for -u/-c without -l, else name.
    /// With -l, -u/-c only change the displayed time.
    pub fn sort_field(&self) -> SortField {
        if let Some(s) = self.sort {
            s
        } else if self.sort_none || self.no_sort_all {
            SortField::None
        } else if self.sort_size {
            SortField::Size
        } else if self.sort_time || (!self.is_long() && self.time_field() != TimeField::Modified) {
            SortField::Time
        } else if self.sort_version {
            SortField::Version
        } else if self.sort_extension {
            SortField::Extension
        } else {
            SortField::Name
        }
    }

    /// Timestamp used for display and time sorting
    pub fn time_field(&self) -> TimeField {
        if let Some(time) = self.time {
            time
        } else if self.sort_change {
            TimeField::Changed
        } else if self.sort_access {
            TimeField::Accessed
        } else {
            TimeField::Modified
        }
    }

    /// Output arrangement. Precedence: -l, -m, -x, -C, -1; with none of them,
    /// columns on a terminal and one entry per line otherwise (like ls).
    pub fn layout(&self, stdout_is_tty: bool) -> Layout {
        match self.layout_choice {
            Some(LayoutChoice::Long) => return Layout::Long,
            Some(LayoutChoice::Commas) => return Layout::Commas,
            Some(LayoutChoice::Across) => return Layout::Across,
            Some(LayoutChoice::Columns) => return Layout::Columns,
            Some(LayoutChoice::Single) => return Layout::Single,
            None => {}
        }
        if self.is_long() {
            Layout::Long
        } else if self.commas || self.format == Some(FormatWord::Commas) {
            Layout::Commas
        } else if self.across
            || matches!(
                self.format,
                Some(FormatWord::Across | FormatWord::Horizontal)
            )
        {
            Layout::Across
        } else if self.columns || self.format == Some(FormatWord::Vertical) {
            Layout::Columns
        } else if self.one_per_line
            || self.format == Some(FormatWord::SingleColumn)
            || self.zero
            || !stdout_is_tty
        {
            Layout::Single
        } else {
            Layout::Columns
        }
    }

    /// Line width for column layouts: -w, then $COLUMNS, then the terminal,
    /// then 80. Zero means unlimited.
    pub fn line_width(&self) -> usize {
        if let Some(w) = self.width {
            return w;
        }
        if let Some(w) = std::env::var("COLUMNS")
            .ok()
            .and_then(|v| v.parse::<usize>().ok())
            && w > 0
        {
            return w;
        }
        terminal_size::terminal_size().map_or(80, |(w, _)| w.0 as usize)
    }

    /// Quoting style. Precedence: --quoting-style, -Q, -b, -N, $QUOTING_STYLE;
    /// the default is `shell-escape` on a terminal and `literal` otherwise.
    pub fn quoting_style(&self, stdout_is_tty: bool) -> QuotingStyle {
        select_quoting_style(
            self,
            stdout_is_tty,
            std::env::var("QUOTING_STYLE").ok().as_deref(),
        )
    }

    /// The byte that ends each listed line: NUL with --zero, else a newline
    pub fn line_end(&self) -> u8 {
        if self.zero { 0 } else { b'\n' }
    }

    /// Whether names are hyperlinks: --hyperlink, and on a terminal for `auto`
    pub fn hyperlinks(&self, stdout_is_tty: bool) -> bool {
        match self.hyperlink {
            Some(HyperlinkWhen::Always) => true,
            Some(HyperlinkWhen::Auto) => stdout_is_tty,
            Some(HyperlinkWhen::Never) | None => false,
        }
    }

    /// Whether unprintable characters print as `?` in the styles that show
    /// them: -q, or by default on a terminal; --show-control-chars turns it off.
    pub fn hide_control(&self, stdout_is_tty: bool) -> bool {
        if self.show_control_chars {
            false
        } else {
            self.hide_control_chars || stdout_is_tty
        }
    }

    /// Tab stop distance for padding columns (-T)
    pub fn tab_size(&self) -> usize {
        self.tabsize.unwrap_or(8)
    }

    /// True when hidden entries are listed (-a or -A)
    pub fn show_hidden(&self) -> bool {
        self.all || self.almost_all || self.no_sort_all
    }

    /// True when `.` and `..` are listed (-a or -f)
    pub fn show_dots(&self) -> bool {
        self.all || self.no_sort_all
    }

    /// True when sizes are scaled to K, M, G (-h or --si)
    pub fn human(&self) -> bool {
        self.human_readable || self.si
    }

    /// Indicator style; `resolve` folds -F, -p, --file-type and
    /// --indicator-style into `indicator_style`, the last one winning.
    pub fn indicator(&self) -> IndicatorStyle {
        match self.indicator_style {
            Some(style) => style,
            None if self.classify => IndicatorStyle::Classify,
            None if self.file_type => IndicatorStyle::FileType,
            None => IndicatorStyle::None,
        }
    }

    /// The characters the indicator style appends that GNU ls escapes in names
    /// (`-F` leaves out `*`, which `--file-type` includes)
    pub fn indicator_escapes(&self) -> &'static [u8] {
        match self.indicator() {
            IndicatorStyle::Classify => b"@|=>",
            IndicatorStyle::FileType => b"*@|=>",
            _ => b"",
        }
    }

    /// Follow every symlink (-L), unless -P is given
    pub fn dereference(&self) -> bool {
        self.deref_all && !self.no_deref
    }

    /// Follow symlinks named on the command line (-H or -L), unless -P is given
    pub fn dereference_cmdline(&self) -> bool {
        (self.deref_cmdline || self.deref_all) && !self.no_deref
    }

    /// Effective time style, with TIME_STYLE as a fallback.
    pub fn time_style(&self) -> TimeStyle {
        select_time_style(
            self.time_style.as_ref(),
            self.full_time,
            std::env::var("TIME_STYLE").ok().as_deref(),
        )
    }
}

fn select_quoting_style(args: &Args, tty: bool, environment: Option<&str>) -> QuotingStyle {
    if let Some(style) = args.quoting_style {
        style
    } else if args.quote_name {
        QuotingStyle::C
    } else if args.escape {
        QuotingStyle::Escape
    } else if args.literal {
        QuotingStyle::Literal
    } else if let Some(style) = environment.and_then(|v| QuotingStyle::from_str(v, true).ok()) {
        style
    } else if tty {
        QuotingStyle::ShellEscape
    } else {
        QuotingStyle::Literal
    }
}

fn select_time_style(
    explicit: Option<&TimeStyle>,
    full_time: bool,
    environment: Option<&str>,
) -> TimeStyle {
    if full_time {
        TimeStyle::FullIso
    } else if let Some(style) = explicit {
        style.clone()
    } else {
        environment
            .and_then(|style| style.parse().ok())
            .unwrap_or(TimeStyle::Locale)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(args: &[&str]) -> Args {
        Args::from_args(std::iter::once("eka").chain(args.iter().copied())).unwrap()
    }

    #[test]
    fn test_default_sort_is_name() {
        assert_eq!(parse(&[]).sort_field(), SortField::Name);
        assert_eq!(parse(&[]).paths, vec!["."]);
    }

    #[test]
    fn test_size_and_time_sort() {
        assert_eq!(parse(&["-S"]).sort_field(), SortField::Size);
        assert_eq!(parse(&["-t"]).sort_field(), SortField::Time);
    }

    #[test]
    fn test_sort_word_overrides_flags() {
        assert_eq!(
            parse(&["-S", "--sort=extension"]).sort_field(),
            SortField::Extension
        );
        assert_eq!(parse(&["--sort=none"]).sort_field(), SortField::None);
    }

    #[test]
    fn test_sort_short_options_and_precedence() {
        assert_eq!(parse(&["-v"]).sort_field(), SortField::Version);
        assert_eq!(parse(&["-X"]).sort_field(), SortField::Extension);
        assert_eq!(parse(&["-U"]).sort_field(), SortField::None);
        // The last sort option wins
        assert_eq!(parse(&["-vX"]).sort_field(), SortField::Extension);
        assert_eq!(parse(&["-Xv"]).sort_field(), SortField::Version);
        assert_eq!(parse(&["-tv"]).sort_field(), SortField::Version);
        assert_eq!(parse(&["-StvX"]).sort_field(), SortField::Extension);
        assert_eq!(parse(&["-UStvXS"]).sort_field(), SortField::Size);
        assert_eq!(
            parse(&["--sort=version", "-U"]).sort_field(),
            SortField::None
        );
        assert_eq!(
            parse(&["-U", "--sort=version"]).sort_field(),
            SortField::Version
        );
        assert_eq!(parse(&["-fS"]).sort_field(), SortField::Size);
        assert_eq!(parse(&["-Sf"]).sort_field(), SortField::None);
    }

    #[test]
    fn test_grouping_and_filter_options() {
        let args = parse(&[
            "--group-directories-first",
            "-I",
            "*.tmp",
            "--ignore=*.bak",
            "--hide=*.o",
            "-B",
        ]);
        assert!(args.group_directories_first && args.ignore_backups);
        assert_eq!(args.ignore, ["*.tmp", "*.bak"]);
        assert_eq!(args.hide, ["*.o"]);
    }

    #[test]
    fn test_access_time_semantics() {
        // -u alone sorts by atime; with -l it only changes the displayed time
        assert_eq!(parse(&["-u"]).sort_field(), SortField::Time);
        assert_eq!(parse(&["-u"]).time_field(), TimeField::Accessed);
        assert_eq!(parse(&["-lu"]).sort_field(), SortField::Name);
        assert_eq!(parse(&["-lut"]).sort_field(), SortField::Time);
        assert_eq!(parse(&["-c"]).time_field(), TimeField::Changed);
    }

    #[test]
    fn test_h_is_human_readable_not_help() {
        let a = parse(&["-lh"]);
        assert!(a.long && a.human_readable);
    }

    #[test]
    fn test_almost_all_vs_all() {
        let a = parse(&["-A"]);
        assert!(a.show_hidden() && !a.all);
        assert!(parse(&["-a"]).all);
    }

    #[test]
    fn test_classify_takes_when_and_never_does_not_undo() {
        assert_eq!(parse(&["--classify"]).indicator(), IndicatorStyle::Classify);
        assert_eq!(
            parse(&["--classify=always"]).indicator(),
            IndicatorStyle::Classify
        );
        assert_eq!(
            parse(&["--classify=never"]).indicator(),
            IndicatorStyle::None
        );
        // away from a terminal `auto` is off
        assert_eq!(
            parse(&["--classify=auto"]).indicator(),
            IndicatorStyle::None
        );
        // `never` leaves what the other options chose
        assert_eq!(
            parse(&["-F", "--classify=never"]).indicator(),
            IndicatorStyle::Classify
        );
        assert_eq!(
            parse(&["--file-type", "--classify=never"]).indicator(),
            IndicatorStyle::FileType
        );
        assert_eq!(
            parse(&["--classify", "--file-type"]).indicator(),
            IndicatorStyle::FileType
        );
        assert!(Args::from_args(["eka", "--classify=bogus"]).is_err());
    }

    #[test]
    fn test_symlink_to_dir_option_competes_with_h_and_l() {
        let option = "--dereference-command-line-symlink-to-dir";
        assert!(parse(&[option]).deref_cmdline_dir);
        assert!(!parse(&[option, "-H"]).deref_cmdline_dir);
        assert!(parse(&["-L", option]).deref_cmdline_dir && !parse(&["-L", option]).deref_all);
    }

    #[test]
    fn test_ambiguous_long_options_name_every_candidate() {
        let ambiguous = |arg: &str| {
            let args = [OsString::from(arg)];
            ambiguous_option("ls", args.iter())
        };
        assert_eq!(
            ambiguous("--al").as_deref(),
            Some("ls: option '--al' is ambiguous; possibilities: '--all' '--almost-all'")
        );
        assert!(
            ambiguous("--hid=a")
                .unwrap()
                .ends_with("'--hide-control-chars' '--hide'")
        );
        // an exact name, a unique prefix and an eka extension are not ambiguous
        assert_eq!(ambiguous("--all"), None);
        assert_eq!(ambiguous("--sor"), None);
        assert_eq!(ambiguous("--compl"), None);
        // nothing after `--` is an option
        let args = [OsString::from("--"), OsString::from("--al")];
        assert_eq!(ambiguous_option("ls", args.iter()), None);
    }

    #[test]
    fn test_dereference_flags() {
        assert!(!parse(&[]).dereference_cmdline());
        assert!(parse(&["-H"]).dereference_cmdline() && !parse(&["-H"]).dereference());
        assert!(parse(&["-L"]).dereference() && parse(&["-L"]).dereference_cmdline());
        assert!(!parse(&["-LP"]).dereference());
    }

    #[test]
    fn test_zero_ends_lines_and_resets_quoting() {
        assert_eq!(parse(&[]).line_end(), b'\n');
        assert_eq!(parse(&["--zero"]).line_end(), 0);
        // one name per line on a terminal, unless a format is asked for
        assert_eq!(parse(&["--zero"]).layout(true), Layout::Single);
        assert_eq!(parse(&["--zero", "-C"]).layout(true), Layout::Columns);
        // like -N, --zero wins over earlier quoting options and loses to later ones
        let style = |args: &[&str]| parse(args).quoting_style(true);
        assert_eq!(style(&["--zero"]), QuotingStyle::Literal);
        assert_eq!(style(&["-Q", "--zero"]), QuotingStyle::Literal);
        assert_eq!(style(&["--zero", "-Q"]), QuotingStyle::C);
        assert_eq!(
            style(&["--zero", "--quoting-style=shell"]),
            QuotingStyle::Shell
        );
        // and it shows control characters unless -q comes after it
        assert!(!parse(&["--zero"]).hide_control(true));
        assert!(!parse(&["-q", "--zero"]).hide_control(true));
        assert!(parse(&["--zero", "-q"]).hide_control(false));
    }

    #[test]
    fn test_hyperlink_forms() {
        for (arg, when) in [
            ("--hyperlink", HyperlinkWhen::Always),
            ("--hyperlink=always", HyperlinkWhen::Always),
            ("--hyperlink=yes", HyperlinkWhen::Always),
            ("--hyperlink=force", HyperlinkWhen::Always),
            ("--hyperlink=auto", HyperlinkWhen::Auto),
            ("--hyperlink=tty", HyperlinkWhen::Auto),
            ("--hyperlink=if-tty", HyperlinkWhen::Auto),
            ("--hyperlink=never", HyperlinkWhen::Never),
            ("--hyperlink=no", HyperlinkWhen::Never),
            ("--hyperlink=none", HyperlinkWhen::Never),
        ] {
            assert_eq!(parse(&[arg]).hyperlink, Some(when), "{arg}");
        }
        assert!(Args::from_args(["eka", "--hyperlink=bogus"]).is_err());
        assert!(parse(&["--hyperlink"]).hyperlinks(false));
        assert!(!parse(&["--hyperlink=auto"]).hyperlinks(false));
        assert!(parse(&["--hyperlink=auto"]).hyperlinks(true));
        assert!(!parse(&[]).hyperlinks(true));
    }

    #[test]
    fn test_sort_width_and_author() {
        assert_eq!(parse(&["--sort=width"]).sort_field(), SortField::Width);
        assert_eq!(parse(&["--sort=wi"]).sort_field(), SortField::Width);
        assert_eq!(parse(&["--sort=width", "-S"]).sort_field(), SortField::Size);
        assert_eq!(
            parse(&["-S", "--sort=width"]).sort_field(),
            SortField::Width
        );
        assert!(parse(&["--author"]).author);
        assert!(!parse(&[]).author);
    }

    #[test]
    fn test_color_flag_forms() {
        assert_eq!(parse(&["--color"]).color, Some(ColorWhen::Always));
        assert_eq!(parse(&["--color=never"]).color, Some(ColorWhen::Never));
        assert_eq!(parse(&["--color=auto"]).color, Some(ColorWhen::Auto));
        assert_eq!(parse(&[]).color, None);
    }

    #[test]
    fn test_layout_precedence() {
        assert_eq!(parse(&[]).layout(false), Layout::Single);
        assert_eq!(parse(&[]).layout(true), Layout::Columns);
        assert_eq!(parse(&["-1"]).layout(true), Layout::Single);
        assert_eq!(parse(&["-C"]).layout(false), Layout::Columns);
        assert_eq!(parse(&["-x"]).layout(false), Layout::Across);
        assert_eq!(parse(&["-m"]).layout(true), Layout::Commas);
        // The last format option wins, except that -1 does not undo -l
        assert_eq!(parse(&["-l", "-m"]).layout(true), Layout::Commas);
        assert_eq!(parse(&["-m", "-l"]).layout(true), Layout::Long);
        assert_eq!(parse(&["-l", "-C"]).layout(false), Layout::Columns);
        assert_eq!(parse(&["-l", "-1"]).layout(true), Layout::Long);
        assert_eq!(parse(&["-1", "-l"]).layout(true), Layout::Long);
        assert_eq!(parse(&["-n", "-1"]).layout(true), Layout::Long);
        assert_eq!(parse(&["-g", "-x"]).layout(true), Layout::Across);
        assert_eq!(parse(&["-x", "-o"]).layout(true), Layout::Long);
    }

    #[test]
    fn test_width_option() {
        assert_eq!(parse(&["-w", "40"]).line_width(), 40);
        assert_eq!(parse(&["--width=0"]).line_width(), 0);
    }

    #[test]
    fn test_quoting_style_defaults_and_precedence() {
        let style = |a: &[&str], tty, env| select_quoting_style(&parse(a), tty, env);
        assert_eq!(style(&[], false, None), QuotingStyle::Literal);
        assert_eq!(style(&[], true, None), QuotingStyle::ShellEscape);
        assert_eq!(style(&["-N"], true, None), QuotingStyle::Literal);
        assert_eq!(style(&["-b"], false, None), QuotingStyle::Escape);
        assert_eq!(style(&["-Q"], false, None), QuotingStyle::C);
        assert_eq!(style(&["-Q", "-b"], false, None), QuotingStyle::Escape);
        assert_eq!(style(&["-b", "-Q"], false, None), QuotingStyle::C);
        assert_eq!(
            style(&["-Q", "--quoting-style=shell"], false, None),
            QuotingStyle::Shell
        );
        // environment sits below the options and above the default
        assert_eq!(style(&[], true, Some("c")), QuotingStyle::C);
        assert_eq!(style(&["-b"], true, Some("c")), QuotingStyle::Escape);
        assert_eq!(style(&[], true, Some("bogus")), QuotingStyle::ShellEscape);
        assert!(Args::try_parse_from(["eka", "--quoting-style=nope"]).is_err());
    }

    #[test]
    fn test_hide_control_defaults() {
        assert!(!parse(&[]).hide_control(false));
        assert!(parse(&[]).hide_control(true));
        assert!(parse(&["-q"]).hide_control(false));
        assert!(!parse(&["--show-control-chars"]).hide_control(true));
        assert!(!parse(&["-q", "--show-control-chars"]).hide_control(true));
    }

    #[test]
    fn test_gnu_long_options() {
        let a = parse(&[
            "--all",
            "--reverse",
            "--recursive",
            "--directory",
            "--inode",
        ]);
        assert!(a.all && a.reverse && a.recursive && a.directories && a.inode);
    }

    #[test]
    fn test_implied_long_options_and_no_group() {
        for option in ["-n", "--numeric-uid-gid", "-g", "-o", "--full-time"] {
            assert!(parse(&[option]).is_long(), "{option}");
        }
        assert!(!parse(&["-G"]).is_long());
        assert_eq!(parse(&["-n", "-u"]).sort_field(), SortField::Name);
    }

    #[test]
    fn test_new_formatting_options() {
        let a = parse(&["-s", "-k", "--block-size=2M", "-p"]);
        assert!(a.size && !a.kibibytes && a.indicator() == IndicatorStyle::Slash);
        assert_eq!(a.block_size, Some(BlockSize::of(2 * 1024 * 1024)));
        assert_eq!(parse(&["-F", "-p"]).indicator(), IndicatorStyle::Slash);
        assert_eq!(parse(&["-p", "-F"]).indicator(), IndicatorStyle::Classify);
        assert_eq!(
            parse(&["--indicator-style=slash"]).indicator(),
            IndicatorStyle::Slash
        );
    }

    #[test]
    fn test_block_size_parser() {
        let bytes = |s: &str| parse_block_size(s).unwrap().bytes;
        let suffix = |s: &str| parse_block_size(s).unwrap().suffix;
        assert_eq!(bytes("1"), 1);
        assert_eq!(bytes("2K"), 2048);
        assert_eq!(bytes("3M"), 3 * 1024 * 1024);
        assert_eq!(bytes("4KB"), 4000);
        assert_eq!(bytes("5GB"), 5_000_000_000);
        assert_eq!(bytes("2KiB"), 2048);
        assert_eq!(bytes("1kB"), 1000);
        assert_eq!(bytes("1EB"), 1_000_000_000_000_000_000);
        // a bare unit means one of it, and sizes print with its suffix
        assert_eq!((bytes("K"), suffix("K")), (1024, "K"));
        assert_eq!((bytes("M"), suffix("M")), (1 << 20, "M"));
        assert_eq!((bytes("KB"), suffix("KB")), (1000, "kB"));
        assert_eq!((bytes("kB"), suffix("kB")), (1000, "kB"));
        assert_eq!((bytes("MB"), suffix("MB")), (1_000_000, "MB"));
        assert_eq!((bytes("KiB"), suffix("KiB")), (1024, "KiB"));
        // a number in front means no suffix, even for 1K
        for plain in ["1", "1K", "2K", "1M", "1024", "100", "1KB"] {
            assert_eq!(suffix(plain), "", "{plain}");
        }
        assert!(parse_block_size("").is_err());
        assert!(parse_block_size("0").is_err());
        assert!(parse_block_size("0K").is_err());
        assert!(parse_block_size("12Q").is_err());
        assert!(parse_block_size("K2").is_err());
        assert!(parse_block_size("-1").is_err());
        assert!(parse_block_size("99999999999999999999").is_err());
        assert!(parse_block_size("20E").is_err()); // overflows u64
        assert!(Args::try_parse_from(["eka", "--block-size=wat"]).is_err());
    }

    #[test]
    fn test_time_option_aliases_and_styles() {
        assert_eq!(parse(&["--time=access"]).time_field(), TimeField::Accessed);
        assert_eq!(parse(&["--time=status"]).time_field(), TimeField::Changed);
        assert_eq!(parse(&["--time=mtime"]).time_field(), TimeField::Modified);
        assert_eq!(
            parse(&["--time=access", "-t"]).sort_field(),
            SortField::Time
        );
        assert_eq!("+%F".parse(), Ok(TimeStyle::Custom("%F".to_string())));
        assert!("bad".parse::<TimeStyle>().is_err());
        // like GNU, any format is accepted: what is not a conversion is printed as it is
        assert!("+%Q".parse::<TimeStyle>().is_ok());
        assert!("+%".parse::<TimeStyle>().is_ok());
        assert!("+%Y-%m-%d %H:%M:%S".parse::<TimeStyle>().is_ok());
        assert!("+recent %H:%M\nold %Y".parse::<TimeStyle>().is_ok());
        assert_eq!(
            select_time_style(Some(&TimeStyle::Iso), false, Some("full-iso")),
            TimeStyle::Iso
        );
        assert_eq!(
            select_time_style(None, false, Some("long-iso")),
            TimeStyle::LongIso
        );
        assert_eq!(
            select_time_style(None, false, Some("bad")),
            TimeStyle::Locale
        );
    }

    #[test]
    fn enum_values_accept_unambiguous_prefixes() {
        assert_eq!(enum_prefix::<SortField>("t"), Ok(SortField::Time));
        assert_eq!(enum_prefix::<SortField>("si"), Ok(SortField::Size));
        assert_eq!(enum_prefix::<SortField>("none"), Ok(SortField::None));
        assert!(enum_prefix::<SortField>("n").is_err());
        assert!(enum_prefix::<SortField>("").is_err());
        assert!(enum_prefix::<SortField>("zzz").is_err());
        assert_eq!(enum_prefix::<ColorWhen>("al"), Ok(ColorWhen::Always));
    }

    #[test]
    fn long_options_can_be_abbreviated() {
        assert!(parse(&["--recurs"]).recursive);
        assert_eq!(parse(&["--sort=t"]).sort, Some(SortField::Time));
    }

    #[test]
    fn f_lists_everything_unsorted() {
        let a = parse(&["-f"]);
        assert!(a.show_dots() && a.show_hidden());
        assert_eq!(a.sort_field(), SortField::None);
    }

    #[test]
    fn format_selects_the_layout() {
        assert_eq!(parse(&["--format=commas"]).layout(true), Layout::Commas);
        assert_eq!(parse(&["--format=across"]).layout(true), Layout::Across);
        assert_eq!(parse(&["--format=horizontal"]).layout(true), Layout::Across);
        assert_eq!(parse(&["--format=vertical"]).layout(false), Layout::Columns);
        assert_eq!(
            parse(&["--format=single-column"]).layout(true),
            Layout::Single
        );
        assert_eq!(parse(&["--format=verbose"]).layout(true), Layout::Long);
        assert!(parse(&["--format=long"]).is_long());
    }

    #[test]
    fn indicator_styles() {
        assert_eq!(parse(&[]).indicator(), IndicatorStyle::None);
        assert_eq!(parse(&["-F"]).indicator(), IndicatorStyle::Classify);
        assert_eq!(parse(&["-p"]).indicator(), IndicatorStyle::Slash);
        assert_eq!(parse(&["-pF"]).indicator(), IndicatorStyle::Classify);
        assert_eq!(parse(&["-Fp"]).indicator(), IndicatorStyle::Slash);
        assert_eq!(
            parse(&["-F", "--file-type"]).indicator(),
            IndicatorStyle::FileType
        );
        assert_eq!(
            parse(&["--indicator-style=none", "-F"]).indicator(),
            IndicatorStyle::Classify
        );
        assert_eq!(
            parse(&["--file-type"]).indicator(),
            IndicatorStyle::FileType
        );
        assert_eq!(
            parse(&["--indicator-style=file-type"]).indicator(),
            IndicatorStyle::FileType
        );
        assert_eq!(
            parse(&["--indicator-style=none"]).indicator(),
            IndicatorStyle::None
        );
    }

    #[test]
    fn birth_time_and_si() {
        assert_eq!(parse(&["--time=birth"]).time_field(), TimeField::Birth);
        assert_eq!(parse(&["--time=creation"]).time_field(), TimeField::Birth);
        assert!(parse(&["--si"]).human());
    }

    #[test]
    fn repeated_options_are_accepted() {
        assert!(parse(&["-aa"]).all);
        assert!(parse(&["-ll"]).long);
        assert_eq!(
            parse(&["--sort=size", "--sort=time"]).sort_field(),
            SortField::Time
        );
        assert_eq!(parse(&["-p", "-p"]).indicator(), IndicatorStyle::Slash);
    }

    #[test]
    fn last_option_wins_for_hidden_entries_and_sizes() {
        let a = parse(&["-a", "-A"]);
        assert!(a.almost_all && !a.all && !a.show_dots() && a.show_hidden());
        let a = parse(&["-A", "-a"]);
        assert!(a.all && a.show_dots());
        let a = parse(&["-f", "-A"]);
        assert!(!a.show_dots() && a.show_hidden());
        assert!(parse(&["-A", "-f"]).show_dots());
        assert!(parse(&["-h", "-k"]).human());
        assert!(parse(&["-k", "-h"]).human());
        assert!(parse(&["--block-size=1K", "-k"]).block_size.is_none());
        assert!(parse(&["-k", "--block-size=2K"]).block_size.is_some());
        assert!(parse(&["-h", "--si"]).si);
        let a = parse(&["--si", "-h"]);
        assert!(a.human_readable && !a.si);
        assert!(parse(&["-h", "--block-size=1K"]).block_size.is_some());
        assert!(!parse(&["-h", "--block-size=1K"]).human());
        assert!(parse(&["--block-size=1K", "-h"]).block_size.is_none());
    }

    #[test]
    fn last_option_wins_for_time_quoting_and_symlinks() {
        assert_eq!(parse(&["-c", "-u"]).time_field(), TimeField::Accessed);
        assert_eq!(parse(&["-u", "-c"]).time_field(), TimeField::Changed);
        assert_eq!(
            parse(&["-u", "--time=ctime"]).time_field(),
            TimeField::Changed
        );
        assert_eq!(parse(&["-t", "-u"]).sort_field(), SortField::Time);
        assert_eq!(parse(&["-u"]).sort_field(), SortField::Time);
        assert_eq!(parse(&["-u", "-l"]).sort_field(), SortField::Name);
        assert!(parse(&["-q", "--show-control-chars"]).show_control_chars);
        assert!(!parse(&["--show-control-chars", "-q"]).show_control_chars);
        assert!(parse(&["-H", "-L"]).dereference());
        assert!(!parse(&["-L", "-H"]).dereference());
        assert!(parse(&["-L", "-H"]).dereference_cmdline());
        assert!(!parse(&["-L", "-P"]).dereference_cmdline());
    }
}
