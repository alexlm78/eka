//! Which locale a category of the environment really selects.
//!
//! libc's `setlocale(LC_ALL, "")` reads `LC_ALL`, then the variable of the
//! category, then `LANG`. When the locale it finds is not installed, the call
//! fails and the program stays in the `C` locale, so `ls` lists bytes and
//! sorts by them. Eka does the same: a name it cannot find on the system is
//! `C`.

use std::path::Path;
use std::sync::OnceLock;

/// The first of `LC_ALL`, `category` and `LANG` that is set and not empty
fn requested(category: &str) -> Option<String> {
    ["LC_ALL", category, "LANG"]
        .iter()
        .filter_map(|name| std::env::var(name).ok())
        .find(|v| !v.is_empty())
}

/// The locale of `category` after the fallback: `C` for none, an unknown or
/// an uninstalled one
fn resolve(category: &str) -> String {
    match requested(category) {
        Some(name) if is_installed(&name) => name,
        _ => "C".to_string(),
    }
}

/// The locale of the character classification (`LC_CTYPE`)
pub fn ctype() -> &'static str {
    static NAME: OnceLock<String> = OnceLock::new();
    NAME.get_or_init(|| resolve("LC_CTYPE"))
}

/// The locale of the collation (`LC_COLLATE`)
pub fn collate() -> &'static str {
    static NAME: OnceLock<String> = OnceLock::new();
    NAME.get_or_init(|| resolve("LC_COLLATE"))
}

/// Whether the system has the locale `name`. `C`, `POSIX` and `C.UTF-8` are
/// built in. Otherwise it looks for the directory (macOS and the glibc
/// directories) or the name in the archive of glibc.
fn is_installed(name: &str) -> bool {
    let base = name.split('@').next().unwrap_or(name);
    if matches!(base, "C" | "POSIX" | "C.UTF-8" | "C.utf8") {
        return true;
    }
    // glibc spells the character set without a dash, in lower case
    let normalized = match base.split_once('.') {
        Some((language, set)) => {
            let set: String = set
                .chars()
                .filter(char::is_ascii_alphanumeric)
                .map(|c| c.to_ascii_lowercase())
                .collect();
            format!("{language}.{set}")
        }
        None => base.to_string(),
    };
    let directories = [
        "/usr/share/locale",
        "/usr/lib/locale",
        "/usr/local/lib/locale",
    ];
    let found = directories
        .iter()
        .any(|dir| Path::new(dir).join(base).is_dir() || Path::new(dir).join(&normalized).is_dir());
    found || in_archive(&normalized)
}

/// Whether the archive of glibc names the locale (stored in lower case)
fn in_archive(normalized: &str) -> bool {
    let Ok(archive) = std::fs::read("/usr/lib/locale/locale-archive") else {
        return false;
    };
    // the names are NUL-terminated strings: compare them in whole
    let mut wanted = normalized.as_bytes().to_vec();
    wanted.push(0);
    archive
        .windows(wanted.len())
        .any(|window| window.eq_ignore_ascii_case(&wanted))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_built_in_locales_are_always_there() {
        for name in ["C", "POSIX", "C.UTF-8", "C.utf8"] {
            assert!(is_installed(name), "{name}");
        }
    }

    #[test]
    fn a_locale_nobody_installed_is_not_there() {
        assert!(!is_installed("zz_ZZ.UTF-8"));
        assert!(!is_installed("nonsense"));
    }
}
