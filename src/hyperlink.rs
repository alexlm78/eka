//! OSC 8 terminal hyperlinks (`--hyperlink`): each name links to its file as
//! `file://HOST/ABSOLUTE/PATH`, with the path resolved the way GNU `ls` does.

use std::fs;
use std::io::{self, Write};
use std::os::unix::ffi::OsStrExt;
use std::path::{Component, Path, PathBuf};

/// Links in a listing share the host name and the working directory
#[derive(Debug, Clone)]
pub struct Hyperlinker {
    host: Vec<u8>,
    cwd: PathBuf,
}

impl Hyperlinker {
    pub fn new() -> Self {
        Self {
            host: gethostname::gethostname().as_bytes().to_vec(),
            cwd: std::env::current_dir().unwrap_or_else(|_| PathBuf::from("/")),
        }
    }

    /// Writes the sequence that starts a link to `path`
    pub fn open(&self, out: &mut impl Write, path: &Path) -> io::Result<()> {
        out.write_all(b"\x1b]8;;file://")?;
        out.write_all(&self.host)?;
        out.write_all(&encode(self.resolve(path).as_os_str().as_bytes()))?;
        out.write_all(b"\x1b\\")
    }

    /// Writes the sequence that ends the link
    pub fn close(&self, out: &mut impl Write) -> io::Result<()> {
        out.write_all(b"\x1b]8;;\x1b\\")
    }

    /// The absolute path with symbolic links resolved. A part that does not
    /// exist (a broken link's target) is resolved as far as it can be.
    fn resolve(&self, path: &Path) -> PathBuf {
        let absolute = normalize(&self.cwd.join(path));
        fs::canonicalize(&absolute).unwrap_or_else(|_| resolve_missing(&absolute, 0))
    }
}

/// Resolves the existing prefix of `path` and a final link, even when what it
/// points to is missing
fn resolve_missing(path: &Path, depth: usize) -> PathBuf {
    if depth < 40
        && let Ok(target) = fs::read_link(path)
        && let Some(parent) = path.parent()
    {
        let next = normalize(&parent.join(target));
        return fs::canonicalize(&next).unwrap_or_else(|_| resolve_missing(&next, depth + 1));
    }
    match (path.parent(), path.file_name()) {
        (Some(parent), Some(name)) => {
            let base =
                fs::canonicalize(parent).unwrap_or_else(|_| resolve_missing(parent, depth + 1));
            base.join(name)
        }
        _ => path.to_path_buf(),
    }
}

/// Removes `.` and `..` components without touching the file system
fn normalize(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for component in path.components() {
        match component {
            Component::CurDir => {}
            Component::ParentDir => {
                out.pop();
            }
            other => out.push(other),
        }
    }
    out
}

/// Percent-encodes everything but letters, digits and `/._~-`, in lowercase
/// hex as GNU `ls` does
fn encode(path: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(path.len());
    for &b in path {
        if b.is_ascii_alphanumeric() || matches!(b, b'/' | b'.' | b'_' | b'~' | b'-') {
            out.push(b);
        } else {
            out.extend_from_slice(format!("%{b:02x}").as_bytes());
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_encode_keeps_unreserved_and_lowercases_hex() {
        assert_eq!(encode(b"/a b/t\tn"), b"/a%20b/t%09n");
        assert_eq!(encode("é".as_bytes()), b"%c3%a9");
        assert_eq!(encode(b"a~b-c_d.e"), b"a~b-c_d.e");
        assert_eq!(encode(b"a:b,c+d"), b"a%3ab%2cc%2bd");
    }

    #[test]
    fn test_normalize_drops_dot_components() {
        assert_eq!(normalize(Path::new("/a/./b/../c")), PathBuf::from("/a/c"));
        assert_eq!(normalize(Path::new("/a/b/..")), PathBuf::from("/a"));
    }

    #[test]
    fn test_link_wraps_the_resolved_path() {
        let linker = Hyperlinker {
            host: b"host".to_vec(),
            cwd: PathBuf::from("/nonexistent-eka-dir"),
        };
        let mut out = Vec::new();
        linker.open(&mut out, Path::new("sub/a b")).unwrap();
        linker.close(&mut out).unwrap();
        assert_eq!(
            out,
            b"\x1b]8;;file://host/nonexistent-eka-dir/sub/a%20b\x1b\\\x1b]8;;\x1b\\"
        );
    }
}
