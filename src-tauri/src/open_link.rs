//! Opens a link in the app the system picks for it: the browser for a web page, the mail
//! app for `mailto:`, Slack for `slack:`. macOS runs `open`, Linux `xdg-open`, both from an
//! argument list; Windows calls `ShellExecuteW`. Never a shell, so a link can't run a command.
//!
//! Each caller checks the link is one it means to open. This refuses anything else that
//! isn't a link: a file, a path, a flag, or a scheme such as `file:` that runs or reads
//! something on this computer.

use reqwest::Url;

/// The schemes a caller may hand over: the web, mail, phone and Slack.
const SCHEMES: [&str; 5] = ["https", "http", "mailto", "tel", "slack"];

/// Opens `link`, or says why it didn't.
pub(crate) fn open(link: &str) -> Result<(), String> {
    let url = checked(link).ok_or("Campo-Deck opens only web, mail and Slack links.")?;
    #[cfg(test)]
    {
        let _ = url;
        return Ok(());
    }
    #[allow(unreachable_code)]
    launch(url.as_str())
}

/// The link reserialized by the URL parser, when it is one of `SCHEMES` with nothing
/// that a launcher could read as an option, a path or a second argument.
fn checked(link: &str) -> Option<Url> {
    if link.len() > 8192 || link.starts_with('-') || link.chars().any(|c| c.is_control() || c.is_whitespace()) {
        return None;
    }
    let url = Url::parse(link).ok()?;
    if !SCHEMES.contains(&url.scheme()) || !url.username().is_empty() || url.password().is_some() {
        return None;
    }
    if matches!(url.scheme(), "https" | "http") && url.host_str().is_none_or(str::is_empty) {
        return None;
    }
    Some(url)
}

#[cfg(unix)]
fn launch(link: &str) -> Result<(), String> {
    use std::{process::Command, time::{Duration, Instant}};
    #[cfg(target_os = "macos")]
    let mut child = Command::new("/usr/bin/open");
    #[cfg(not(target_os = "macos"))]
    let mut child = Command::new("xdg-open");
    let mut child = child.arg(link).spawn().map_err(|_| "Campo-Deck couldn’t open the browser.".to_string())?;
    // `open` and most `xdg-open`s hand the link over and exit at once, so a failure shows
    // within moments. One that runs the browser itself and waits is left to finish on its
    // own thread; the commands calling this run on the main thread, so the wait stays short.
    let until = Instant::now() + Duration::from_millis(400);
    loop {
        match child.try_wait() {
            Ok(Some(status)) if status.success() => return Ok(()),
            Ok(Some(_)) | Err(_) => return Err("No app on this computer opens that link.".into()),
            Ok(None) if Instant::now() >= until => {
                std::thread::spawn(move || child.wait());
                return Ok(());
            }
            Ok(None) => std::thread::sleep(Duration::from_millis(20)),
        }
    }
}

#[cfg(windows)]
fn launch(link: &str) -> Result<(), String> {
    use windows_sys::Win32::UI::{Shell::ShellExecuteW, WindowsAndMessaging::SW_SHOWNORMAL};
    let wide = |s: &str| s.encode_utf16().chain(Some(0)).collect::<Vec<u16>>();
    let (verb, file) = (wide("open"), wide(link));
    // SAFETY: both strings are NUL-terminated and outlive the call; the rest may be null.
    let code = unsafe {
        ShellExecuteW(std::ptr::null_mut(), verb.as_ptr(), file.as_ptr(), std::ptr::null(), std::ptr::null(), SW_SHOWNORMAL)
    };
    // Above 32 is success; anything else is an error code.
    if code as isize > 32 { Ok(()) } else { Err("No app on this computer opens that link.".into()) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn web_mail_phone_and_slack_links_open() {
        for link in [
            "https://github.com/dgruhin-hrizn/dashledge",
            "http://192.168.1.8:8080/setup",
            "mailto:someone@example.com",
            "tel:+15555550100",
            "slack://user?team=T1&id=U1",
        ] {
            assert!(checked(link).is_some(), "{link}");
            assert_eq!(open(link), Ok(()), "{link}");
        }
    }

    #[test]
    fn files_paths_flags_and_other_schemes_never_open() {
        for link in [
            "",
            "file:///etc/passwd",
            "/Applications/Calculator.app",
            "C:\\Windows\\System32\\calc.exe",
            "C:/Windows/System32/calc.exe",
            "\\\\server\\share\\run.exe",
            "calc.exe",
            "-a Calculator",
            "--help",
            "javascript:alert(1)",
            "x-apple.systempreferences:com.apple.preference.security",
            "ms-settings:privacy",
            "smb://server/share",
            "https://",
            "https://user:pass@example.com/",
            "https://example.com/a b",
            "https://example.com/\nsecond",
            "https://example.com/\t-x",
        ] {
            assert!(checked(link).is_none(), "{link:?}");
            assert!(open(link).is_err(), "{link:?}");
        }
        assert!(checked(&format!("https://example.com/{}", "a".repeat(9000))).is_none());
    }

    #[test]
    fn the_link_that_opens_is_the_parsed_one() {
        assert_eq!(checked("HTTPS://Example.COM/a/../b").unwrap().as_str(), "https://example.com/b");
    }
}
