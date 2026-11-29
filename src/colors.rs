use crate::cli::ColorWhen;
use crate::hyperlink::Hyperlinker;
use crate::types::{FileEntry, FileType};
use std::io::{self, IsTerminal, Write};
use std::os::unix::ffi::OsStrExt;
use std::path::Path;

/// SGR codes per file type, plus `*.ext` overrides (as in LS_COLORS).
/// An empty code means "no coloring".
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Palette {
    dir: String,
    exec: String,
    link: String,
    orphan: String,
    fifo: String,
    sock: String,
    chr: String,
    blk: String,
    image: String,
    video: String,
    audio: String,
    archive: String,
    file: String,
    /// `mi`: a link whose target is missing; falls back to `orphan`
    missing: Option<String>,
    /// `ln=target`: a link is colored like what it points to
    link_as_target: bool,
    /// (suffix such as ".png", code), first match wins
    ext: Vec<(Vec<u8>, String)>,
}

impl Palette {
    /// Eka's own scheme, used when LS_COLORS is not set
    pub fn eka() -> Self {
        let c = |s: &str| s.to_string();
        Self {
            dir: c("36"),
            exec: c("32"),
            link: c("33"),
            orphan: c("31;1"),
            fifo: c("33"),
            sock: c("35"),
            chr: c("33;1"),
            blk: c("33;1"),
            image: c("35"),
            video: c("31"),
            audio: c("38;5;208"),
            archive: c("34"),
            file: String::new(),
            missing: None,
            link_as_target: false,
            ext: Vec::new(),
        }
    }

    /// GNU defaults overlaid with an LS_COLORS string. Media/archive classes
    /// fall back to `fi`; per-extension rules come from `*.ext` keys.
    pub fn from_ls_colors(spec: &str) -> Self {
        let c = |s: &str| s.to_string();
        let mut p = Self {
            dir: c("01;34"),
            exec: c("01;32"),
            link: c("01;36"),
            orphan: c("40;31;01"),
            fifo: c("40;33"),
            sock: c("01;35"),
            chr: c("40;33;01"),
            blk: c("40;33;01"),
            image: String::new(),
            video: String::new(),
            audio: String::new(),
            archive: String::new(),
            file: String::new(),
            missing: None,
            link_as_target: false,
            ext: Vec::new(),
        };
        for item in spec.split(':') {
            let Some((key, val)) = item.split_once('=') else {
                continue;
            };
            let val = val.to_string();
            match key {
                "di" => p.dir = val,
                "ex" => p.exec = val,
                "ln" if val == "target" => p.link_as_target = true,
                "ln" => p.link = val,
                "mi" => p.missing = Some(val),
                "or" => p.orphan = val,
                "pi" => p.fifo = val,
                "so" => p.sock = val,
                "cd" => p.chr = val,
                "bd" => p.blk = val,
                "fi" => p.file = val,
                k => {
                    if let Some(suffix) = k.strip_prefix('*') {
                        p.ext.push((suffix.as_bytes().to_vec(), val));
                    }
                }
            }
        }
        // Classes with no dedicated LS_COLORS key look like plain files
        p.image = p.file.clone();
        p.video = p.file.clone();
        p.audio = p.file.clone();
        p.archive = p.file.clone();
        p
    }

    /// Palette from a BSD `LSCOLORS` string: eleven foreground/background
    /// letter pairs (`a`-`h` for the eight colors, uppercase for bold, `x` for
    /// the default). Eka has no setuid, setgid or sticky classes, so only the
    /// first seven pairs are used; a broken link looks like a link and
    /// everything else is plain. Returns `None` when the string is invalid.
    pub fn from_lscolors(spec: &str) -> Option<Self> {
        let bytes = spec.as_bytes();
        if bytes.len() != 22 {
            return None;
        }
        let mut codes = Vec::with_capacity(11);
        for pair in bytes.chunks(2) {
            let fg = lscolors_letter(pair[0], 30)?;
            let bg = lscolors_letter(pair[1], 40)?;
            codes.push(match (fg, bg) {
                (Some(fg), Some(bg)) => format!("{fg};{bg}"),
                (Some(code), None) | (None, Some(code)) => code,
                (None, None) => String::new(),
            });
        }
        let mut p = Self::eka();
        p.dir = codes[0].clone();
        p.link = codes[1].clone();
        p.orphan = codes[1].clone();
        p.sock = codes[2].clone();
        p.fifo = codes[3].clone();
        p.exec = codes[4].clone();
        p.blk = codes[5].clone();
        p.chr = codes[6].clone();
        for plain in [&mut p.image, &mut p.video, &mut p.audio, &mut p.archive] {
            plain.clear();
        }
        Some(p)
    }

    /// Builds the palette from the environment: `LS_COLORS` first, then
    /// the BSD `LSCOLORS`, then eka's own scheme
    pub fn from_env() -> Self {
        if let Ok(v) = std::env::var("LS_COLORS")
            && !v.is_empty()
        {
            return Self::from_ls_colors(&v);
        }
        std::env::var("LSCOLORS")
            .ok()
            .and_then(|v| Self::from_lscolors(&v))
            .unwrap_or_else(Self::eka)
    }

    /// Whether `-l` colors a link like its target (`ln=target`)
    pub fn colors_links_as_target(&self) -> bool {
        self.link_as_target
    }

    /// SGR code for the target of a link: by the target's type when it
    /// exists, else the `mi` color, else the orphan color
    pub fn code_for_target(&self, target: Option<FileType>, name: &[u8]) -> &str {
        match target {
            Some(file_type) => self.code_for(file_type, name),
            None => self.missing.as_deref().unwrap_or(&self.orphan),
        }
    }

    /// SGR code for an entry; empty means uncolored
    pub fn code_for(&self, file_type: FileType, name: &[u8]) -> &str {
        let by_type = match file_type {
            FileType::Directory => &self.dir,
            FileType::Executable => &self.exec,
            FileType::Symlink => &self.link,
            FileType::BrokenSymlink => &self.orphan,
            FileType::Fifo => &self.fifo,
            FileType::Socket => &self.sock,
            FileType::CharDevice => &self.chr,
            FileType::BlockDevice => &self.blk,
            FileType::Image => &self.image,
            FileType::Video => &self.video,
            FileType::Audio => &self.audio,
            FileType::Compressed => &self.archive,
            FileType::Regular => &self.file,
        };
        let plain_file = matches!(
            file_type,
            FileType::Regular
                | FileType::Image
                | FileType::Video
                | FileType::Audio
                | FileType::Compressed
        );
        if plain_file
            && let Some((_, code)) = self.ext.iter().find(|(suffix, _)| name.ends_with(suffix))
        {
            return code;
        }
        by_type
    }
}

/// One `LSCOLORS` letter as an SGR code: `a`-`h` are the colors 0-7,
/// uppercase adds bold (`1;`), `x` is the default. `base` is 30 or 40.
/// The outer `None` is an invalid letter.
fn lscolors_letter(letter: u8, base: u8) -> Option<Option<String>> {
    if letter == b'x' {
        return Some(None);
    }
    let color = match letter.to_ascii_lowercase() {
        c @ b'a'..=b'h' => base + (c - b'a'),
        _ => return None,
    };
    Some(Some(if letter.is_ascii_uppercase() {
        format!("1;{color}")
    } else {
        color.to_string()
    }))
}

/// Whether an environment variable is set to something other than `""` or `0`
fn env_flag(name: &str) -> bool {
    std::env::var_os(name).is_some_and(|v| !v.is_empty() && v != "0")
}

/// Decides whether output is colored. For `--color=auto` (the default),
/// `NO_COLOR` wins, then `CLICOLOR_FORCE` (BSD) colors even a pipe, then
/// a terminal that is not `dumb`.
pub fn color_enabled(when: Option<ColorWhen>) -> bool {
    match when {
        Some(ColorWhen::Always) => true,
        Some(ColorWhen::Never) => false,
        Some(ColorWhen::Auto) | None => {
            let no_color = std::env::var_os("NO_COLOR").is_some_and(|v| !v.is_empty());
            if no_color {
                return false;
            }
            if env_flag("CLICOLOR_FORCE") {
                return true;
            }
            let dumb = std::env::var_os("TERM").is_some_and(|t| t == "dumb");
            !dumb && io::stdout().is_terminal()
        }
    }
}

/// Writes file names, colored when a palette is present
pub struct Painter {
    palette: Option<Palette>,
    links: Option<Hyperlinker>,
}

impl Painter {
    pub fn new(palette: Option<Palette>) -> Self {
        Self {
            palette,
            links: None,
        }
    }

    /// Makes every name a hyperlink to its file (`--hyperlink`)
    pub fn with_links(mut self, links: Option<Hyperlinker>) -> Self {
        self.links = links;
        self
    }

    /// Writes `shown` (the already quoted name), wrapped in the entry's
    /// color if any. The color is chosen from the raw name, not from `shown`.
    pub fn write_name(
        &self,
        out: &mut impl Write,
        entry: &FileEntry,
        shown: &[u8],
    ) -> io::Result<()> {
        let code = self.palette.as_ref().map_or("", |p| {
            let name = entry.name.as_bytes();
            let is_link = matches!(entry.file_type, FileType::Symlink | FileType::BrokenSymlink);
            match entry.target_type {
                // `ln=target`: the link takes the color of its target's type,
                // matched on the link's own name as GNU does
                Some(target) if is_link && p.colors_links_as_target() => p.code_for(target, name),
                _ => p.code_for(entry.file_type, name),
            }
        });
        paint(
            out,
            code,
            self.links.as_ref().map(|l| (l, entry.path.as_path())),
            shown,
        )
    }

    /// Writes `shown` as a link to `path` without color (a directory heading)
    pub fn write_link(&self, out: &mut impl Write, path: &Path, shown: &[u8]) -> io::Result<()> {
        paint(out, "", self.links.as_ref().map(|l| (l, path)), shown)
    }

    /// Writes the quoted target of a link in `-l`, colored by the type of
    /// the target (or as a missing file when it does not exist)
    pub fn write_target(
        &self,
        out: &mut impl Write,
        entry: &FileEntry,
        target: &[u8],
        shown: &[u8],
    ) -> io::Result<()> {
        let code = self
            .palette
            .as_ref()
            .map_or("", |p| p.code_for_target(entry.target_type, target));
        // A relative target is relative to the directory of the link
        let path = entry
            .path
            .parent()
            .unwrap_or(Path::new(""))
            .join(std::ffi::OsStr::from_bytes(target));
        paint(
            out,
            code,
            self.links.as_ref().map(|l| (l, path.as_path())),
            shown,
        )
    }
}

/// Writes `shown` in color `code`, inside a hyperlink when `link` is given
fn paint(
    out: &mut impl Write,
    code: &str,
    link: Option<(&Hyperlinker, &Path)>,
    shown: &[u8],
) -> io::Result<()> {
    if !code.is_empty() {
        write!(out, "\x1b[{}m", code)?;
    }
    match link {
        Some((links, path)) => {
            links.open(out, path)?;
            out.write_all(shown)?;
            links.close(out)?;
        }
        None => out.write_all(shown)?,
    }
    if !code.is_empty() {
        out.write_all(b"\x1b[0m")?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_ls_colors_parsing() {
        let p = Palette::from_ls_colors("di=01;35:ln=36:*.rs=33:*.tar.gz=31:bogus:ex=");
        assert_eq!(p.code_for(FileType::Directory, b"d"), "01;35");
        assert_eq!(p.code_for(FileType::Symlink, b"l"), "36");
        assert_eq!(p.code_for(FileType::Regular, b"main.rs"), "33");
        assert_eq!(p.code_for(FileType::Compressed, b"a.tar.gz"), "31");
        // empty value disables the class; unknown key ignored
        assert_eq!(p.code_for(FileType::Executable, b"run"), "");
        assert_eq!(p.code_for(FileType::Regular, b"plain"), "");
    }

    #[test]
    fn test_ls_colors_defaults_when_key_missing() {
        let p = Palette::from_ls_colors("");
        assert_eq!(p.code_for(FileType::Directory, b"d"), "01;34");
        assert_eq!(p.code_for(FileType::BrokenSymlink, b"x"), "40;31;01");
    }

    #[test]
    fn test_ext_does_not_override_directory_or_exec() {
        let p = Palette::from_ls_colors("*.rs=33:di=34:ex=32");
        assert_eq!(p.code_for(FileType::Directory, b"dir.rs"), "34");
        assert_eq!(p.code_for(FileType::Executable, b"run.rs"), "32");
    }

    #[test]
    fn test_ln_target_and_missing() {
        let p = Palette::from_ls_colors("ln=target:or=31:mi=41:di=34:*.rs=33");
        assert!(p.colors_links_as_target());
        assert_eq!(p.code_for_target(Some(FileType::Directory), b"d"), "34");
        assert_eq!(p.code_for_target(Some(FileType::Regular), b"a.rs"), "33");
        assert_eq!(p.code_for_target(None, b"gone"), "41");
        // without `mi` a missing target looks orphaned
        let p = Palette::from_ls_colors("or=31");
        assert!(!p.colors_links_as_target());
        assert_eq!(p.code_for_target(None, b"gone"), "31");
    }

    #[test]
    fn test_lscolors_parsing() {
        // directory bold blue, symlink magenta on green, socket default
        let p = Palette::from_lscolors("EhfcxxdxCxDxDxxxxxxxxx").unwrap();
        assert_eq!(p.code_for(FileType::Directory, b"d"), "1;34;47");
        assert_eq!(p.code_for(FileType::Symlink, b"l"), "35;42");
        assert_eq!(p.code_for(FileType::BrokenSymlink, b"l"), "35;42");
        assert_eq!(p.code_for(FileType::Socket, b"s"), "");
        assert_eq!(p.code_for(FileType::Fifo, b"p"), "33");
        assert_eq!(p.code_for(FileType::Executable, b"x"), "1;32");
        assert_eq!(p.code_for(FileType::Image, b"a.png"), "");
    }

    #[test]
    fn test_lscolors_rejects_bad_strings() {
        assert!(Palette::from_lscolors("").is_none());
        assert!(Palette::from_lscolors("exfxcxdxbxegedabagacad!").is_none());
        // right length but `z` is not a color
        assert!(Palette::from_lscolors("zxfxcxdxbxegedabagacad").is_none());
        assert!(Palette::from_lscolors("exfxcxdxbxegedabagacad").is_some());
    }

    #[test]
    fn test_color_when_explicit() {
        assert!(color_enabled(Some(ColorWhen::Always)));
        assert!(!color_enabled(Some(ColorWhen::Never)));
    }

    fn entry(name: &str, ft: FileType) -> FileEntry {
        FileEntry {
            name: name.into(),
            path: name.into(),
            file_type: ft,
            size: 0,
            rdev: 0,
            permissions: String::new(),
            modified: std::time::UNIX_EPOCH,
            accessed: std::time::UNIX_EPOCH,
            created: None,
            changed: std::time::UNIX_EPOCH,
            symlink_target: None,
            inode: 0,
            nlink: 1,
            uid: 0,
            gid: 0,
            blocks: 0,
            links_to_dir: false,
            target_type: None,
            unreadable: false,
        }
    }

    #[test]
    fn test_painter_plain_and_colored() {
        let e = entry("dir", FileType::Directory);
        let mut plain = Vec::new();
        Painter::new(None)
            .write_name(&mut plain, &e, e.name.as_bytes())
            .unwrap();
        assert_eq!(plain, b"dir");

        let mut colored = Vec::new();
        Painter::new(Some(Palette::eka()))
            .write_name(&mut colored, &e, e.name.as_bytes())
            .unwrap();
        assert_eq!(colored, b"\x1b[36mdir\x1b[0m");
    }

    #[test]
    fn test_empty_code_emits_no_escapes() {
        let e = entry("plain", FileType::Regular);
        let mut buf = Vec::new();
        Painter::new(Some(Palette::eka()))
            .write_name(&mut buf, &e, e.name.as_bytes())
            .unwrap();
        assert_eq!(buf, b"plain");
    }
}
