//! The Mac behind `core/`: files in `~/.config`, programs, shortcuts, sensors and the mixer.
pub mod focus;
pub mod keys;
pub mod mixer;
pub mod sensors;

/// `~/.config/<name>`, where the separate helpers keep their settings too.
fn folder(name: &str) -> std::path::PathBuf {
    dirs::home_dir().unwrap_or_default().join(".config").join(name)
}
/// Writes a file only this user can read, in one rename.
fn save(file: &std::path::Path, data: &[u8]) -> std::io::Result<()> {
    use std::io::Write;
    let dir = file.parent().ok_or(std::io::ErrorKind::NotFound)?;
    std::fs::create_dir_all(dir)?;
    let mut part = tempfile::NamedTempFile::new_in(dir)?;
    part.write_all(data)?;
    part.persist(file)?;
    Ok(())
}

/// What a program printed and whether it worked, or None when it can't run or takes longer.
fn run(program: &str, args: &[&str], within: std::time::Duration) -> Option<std::process::Output> {
    use std::process::{Command, Stdio};
    let mut child = Command::new(program).args(args).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().ok()?;
    let end = std::time::Instant::now() + within;
    // Its output is read meanwhile, so a long one can't block it.
    let read = |pipe: Option<Box<dyn std::io::Read + Send>>| std::thread::spawn(move || {
        let mut out = Vec::new();
        if let Some(mut pipe) = pipe {
            let _ = std::io::Read::read_to_end(&mut pipe, &mut out);
        }
        out
    });
    let stdout = read(child.stdout.take().map(|p| Box::new(p) as _));
    let stderr = read(child.stderr.take().map(|p| Box::new(p) as _));
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) if std::time::Instant::now() < end => std::thread::sleep(std::time::Duration::from_millis(20)),
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return None;
            }
        }
    };
    Some(std::process::Output { status, stdout: stdout.join().ok()?, stderr: stderr.join().ok()? })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_program_that_hangs_is_stopped() {
        let wait = std::time::Duration::from_millis(200);
        assert!(run("/bin/sleep", &["5"], wait).is_none());
        assert_eq!(run("/bin/echo", &["hi"], std::time::Duration::from_secs(5)).unwrap().stdout, b"hi\n");
        assert!(run("/no/such/program", &[], wait).is_none());
    }
}
