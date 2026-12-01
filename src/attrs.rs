//! The extra character `ls -l` prints after the permission bits when a file
//! has extended attributes or an access control list.

use std::path::Path;

/// `@` when the file has extended attributes, as BSD `ls` prints on macOS.
/// An access control list (`+`) cannot be read without unsafe code, so it is
/// not reported.
#[cfg(target_os = "macos")]
pub fn marker(path: &Path) -> &'static str {
    match xattr::list(path) {
        Ok(mut names) => {
            if names.next().is_some() {
                "@"
            } else {
                ""
            }
        }
        Err(_) => "",
    }
}

/// `+` when the file has a POSIX ACL and `.` when it has an SELinux context,
/// as GNU `ls` prints on Linux
#[cfg(not(target_os = "macos"))]
pub fn marker(path: &Path) -> &'static str {
    let Ok(names) = xattr::list(path) else {
        return "";
    };
    let (mut acl, mut context) = (false, false);
    for name in names {
        match name.to_str() {
            Some("system.posix_acl_access" | "system.posix_acl_default") => acl = true,
            Some("security.selinux") => context = true,
            _ => {}
        }
    }
    if acl {
        "+"
    } else if context {
        "."
    } else {
        ""
    }
}

/// The SELinux context GNU `ls -Z` prints, or `?` when the file has none.
/// `follow` reads the target of a link (`-L`) instead of the link itself.
#[cfg(target_os = "macos")]
pub fn context(_path: &Path, _follow: bool) -> String {
    "?".to_owned()
}

/// The SELinux context GNU `ls -Z` prints, or `?` when the file has none.
/// `follow` reads the target of a link (`-L`) instead of the link itself.
#[cfg(not(target_os = "macos"))]
pub fn context(path: &Path, follow: bool) -> String {
    let value = if follow {
        xattr::get_deref(path, "security.selinux")
    } else {
        xattr::get(path, "security.selinux")
    };
    match value {
        Ok(Some(bytes)) => {
            // the kernel stores the context with a closing NUL
            let text = String::from_utf8_lossy(&bytes);
            let text = text.trim_end_matches('\0');
            if text.is_empty() {
                "?".to_owned()
            } else {
                text.to_owned()
            }
        }
        _ => "?".to_owned(),
    }
}
