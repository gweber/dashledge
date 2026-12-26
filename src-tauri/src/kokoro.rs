//! Natural voices: Kokoro-82M (Apache-2.0) run by sherpa-onnx (Apache-2.0), downloaded
//! on request from the official k2-fsa/sherpa-onnx GitHub releases and never bundled.
//! Every file is checked against a pinned SHA-256 before it is unpacked, and unpacking
//! (in Rust, on every system) refuses links and paths that leave the folder.
//!
//! Speaking runs the downloaded `sherpa-onnx-offline-tts` as a separate process for
//! each line, writing a WAV that `speech_player.rs` plays at Dashledge's own volume.
//! Nothing stays in memory between lines, and a separate process means macOS never has
//! to load unsigned code into Dashledge itself.
//!
//! The runtime is the one prebuilt for this system (`runtime_for`): the Mac on Apple
//! silicon, and Windows and Linux on x64 and Arm. The model and dictionary are the same
//! everywhere.

use ring::digest::{Context, SHA256};
use serde::Serialize;
use std::io::{Read, Write};
use std::path::{Component, Path, PathBuf};
use std::process::Command;
use std::sync::{Mutex, OnceLock};

struct Download {
    name: &'static str,
    url: &'static str,
    sha256: &'static str,
    /// Approximate size in bytes, for progress before the server says.
    size: u64,
}

const MODEL: Download = Download {
    name: "model",
    url: "https://github.com/k2-fsa/sherpa-onnx/releases/download/tts-models/kokoro-int8-en-v0_19.tar.bz2",
    sha256: "c9f0dd393615805b0bab050c340834d5e684e732aec91c0e860cd30e982c08bd",
    size: 103_000_000,
};

const LEXICON: Download = Download {
    name: "lexicon",
    url: "https://github.com/k2-fsa/sherpa-onnx/releases/download/tts-models/lexicon-en-us.txt",
    sha256: "8b67ae549a465eee78f92ecb74644ad90c3c58ce65f19c68baf85878a10ef73a",
    size: 6_500_000,
};

/// The speech runtime, sherpa-onnx v2.0.3's shared build, by `std::env::consts::{OS, ARCH}`.
/// Each SHA-256 is the one GitHub lists for the asset on the v2.0.3 release. Windows takes
/// the `MT` build, whose program needs only `onnxruntime.dll` beside it and no Visual C++
/// runtime installed.
const RUNTIMES: [(&str, &str, Download); 5] = [
    (
        "macos",
        "aarch64",
        Download {
            name: "runtime",
            url: "https://github.com/k2-fsa/sherpa-onnx/releases/download/v2.0.3/sherpa-onnx-v2.0.3-osx-arm64-shared.tar.bz2",
            sha256: "14afb4ed15dc4f376c69be5a795039824e47f5ffcfc2488556f796ecaf420d07",
            size: 21_900_000,
        },
    ),
    (
        "linux",
        "x86_64",
        Download {
            name: "runtime",
            url: "https://github.com/k2-fsa/sherpa-onnx/releases/download/v2.0.3/sherpa-onnx-v2.0.3-linux-x64-shared.tar.bz2",
            sha256: "615b1bf0140bf09051c15fde6579e48543696352ebd477217d2e69b49d9aec13",
            size: 29_900_000,
        },
    ),
    (
        "linux",
        "aarch64",
        Download {
            name: "runtime",
            url: "https://github.com/k2-fsa/sherpa-onnx/releases/download/v2.0.3/sherpa-onnx-v2.0.3-linux-aarch64-shared-cpu.tar.bz2",
            sha256: "c42748225180235bdd4ba10f8c4575b54beb8d5b26a5303bb3051026a0fe4e53",
            size: 29_500_000,
        },
    ),
    (
        "windows",
        "x86_64",
        Download {
            name: "runtime",
            url: "https://github.com/k2-fsa/sherpa-onnx/releases/download/v2.0.3/sherpa-onnx-v2.0.3-win-x64-shared-MT-Release.tar.bz2",
            sha256: "1d2414ac8921f718ba3188782f80475f525a3d82eeb59cef75ceb9360fbf8182",
            size: 32_200_000,
        },
    ),
    (
        "windows",
        "aarch64",
        Download {
            name: "runtime",
            url: "https://github.com/k2-fsa/sherpa-onnx/releases/download/v2.0.3/sherpa-onnx-v2.0.3-win-arm64-shared-MT-Release.tar.bz2",
            sha256: "9a5cf7347efb3850eaeb678706bce867a5442d27be02170b60013c9d1afe7240",
            size: 29_700_000,
        },
    ),
];

/// The runtime prebuilt for `os` and `arch`, if sherpa-onnx publishes one Dashledge pins.
fn runtime_for(os: &str, arch: &str) -> Option<&'static Download> {
    RUNTIMES.iter().find(|(o, a, _)| *o == os && *a == arch).map(|(.., download)| download)
}

/// Everything installing downloads on this system, or nothing where no runtime is pinned.
fn downloads() -> Vec<&'static Download> {
    downloads_for(std::env::consts::OS, std::env::consts::ARCH)
}

fn downloads_for(os: &str, arch: &str) -> Vec<&'static Download> {
    runtime_for(os, arch).map(|runtime| vec![&MODEL, runtime, &LEXICON]).unwrap_or_default()
}

/// The download size shown before installing, in megabytes.
pub fn download_mb() -> u64 {
    downloads().iter().map(|d| d.size).sum::<u64>() / 1_000_000
}

/// Kokoro v0.19's speakers, by speaker id: (id, name, accent).
pub const VOICES: [(u32, &str, &str); 11] = [
    (0, "Kokoro", "US"),
    (1, "Bella", "US"),
    (2, "Nicole", "US"),
    (3, "Sarah", "US"),
    (4, "Sky", "US"),
    (5, "Adam", "US"),
    (6, "Michael", "US"),
    (7, "Emma", "UK"),
    (8, "Isabella", "UK"),
    (9, "George", "UK"),
    (10, "Lewis", "UK"),
];

/// The speaker for a `kokoro:<name>` voice id, by its lowercase name.
pub fn speaker(voice: &str) -> Option<u32> {
    let name = voice.strip_prefix("kokoro:")?;
    VOICES.iter().find(|(_, n, _)| n.eq_ignore_ascii_case(name)).map(|(id, ..)| *id)
}

#[derive(Clone, Debug, Serialize, PartialEq)]
#[serde(tag = "state", rename_all = "camelCase")]
pub enum Status {
    Missing,
    Downloading { progress: f32 },
    Ready,
    Failed { detail: String },
}

static STATUS: OnceLock<Mutex<Status>> = OnceLock::new();
static ROOT: OnceLock<PathBuf> = OnceLock::new();

fn status_cell() -> &'static Mutex<Status> {
    STATUS.get_or_init(|| Mutex::new(Status::Missing))
}

fn set_status(next: Status) {
    *status_cell().lock().unwrap() = next;
}

pub fn init(app_data: &Path) {
    let root = app_data.join("voices").join("kokoro");
    let _ = ROOT.set(root);
    set_status(if ready() { Status::Ready } else { Status::Missing });
}

fn root() -> Option<&'static PathBuf> {
    ROOT.get()
}

struct Paths {
    bin: PathBuf,
    model: PathBuf,
    voices: PathBuf,
    tokens: PathBuf,
    lexicon: PathBuf,
}

/// The runtime's program: `sherpa-onnx-offline-tts`, with `.exe` on Windows.
fn program() -> String {
    format!("sherpa-onnx-offline-tts{}", std::env::consts::EXE_SUFFIX)
}

fn paths() -> Option<Paths> {
    let root = root()?;
    let model = root.join("model");
    Some(Paths {
        bin: root.join("runtime").join("bin").join(program()),
        model: model.join("model.int8.onnx"),
        voices: model.join("voices.bin"),
        tokens: model.join("tokens.txt"),
        lexicon: root.join("lexicon-en-us.txt"),
    })
}

/// Whether every file speaking needs is in place.
pub fn ready() -> bool {
    paths().is_some_and(|p| [&p.bin, &p.model, &p.voices, &p.tokens, &p.lexicon].iter().all(|f| f.is_file()))
}

pub fn status() -> Status {
    status_cell().lock().unwrap().clone()
}

/// Whether this system can speak: sherpa-onnx publishes a runtime for it that Dashledge
/// pins. Settings › Voice says so where it can't (an Intel Mac, a 32-bit system).
pub fn available() -> bool {
    runtime_for(std::env::consts::OS, std::env::consts::ARCH).is_some()
}

/// Downloads, checks and unpacks everything. Runs once at a time.
pub async fn install() -> Result<(), String> {
    if !available() {
        return Err("Natural voices aren't available for this computer.".into());
    }
    {
        let mut status = status_cell().lock().unwrap();
        if matches!(*status, Status::Downloading { .. }) {
            return Err("Natural voices are already downloading.".into());
        }
        *status = Status::Downloading { progress: 0.0 };
    }
    let result = install_inner().await;
    set_status(match &result {
        Ok(()) => Status::Ready,
        Err(detail) => Status::Failed { detail: detail.clone() },
    });
    result
}

async fn install_inner() -> Result<(), String> {
    let root = root().ok_or("Voices aren't ready yet.")?.clone();
    let staging = root.with_file_name("kokoro-staging");
    let _ = std::fs::remove_dir_all(&staging);
    std::fs::create_dir_all(&staging).map_err(|e| e.to_string())?;
    let client = reqwest::Client::builder().user_agent("Dashledge").build().map_err(|e| e.to_string())?;
    let downloads = downloads();
    let total: u64 = downloads.iter().map(|d| d.size).sum();
    let mut done = 0u64;
    for download in downloads {
        let file = staging.join(download.name);
        fetch(&client, download, &file, done, total).await?;
        done += download.size;
    }
    // Unpack: the model folder, then only the runtime's program and libraries.
    untar(&staging.join("model"), &staging)?;
    let model_dir = staging.join("kokoro-int8-en-v0_19");
    if !model_dir.join("model.int8.onnx").is_file() {
        return Err("The voice download wasn't what Campo-Deck expected.".into());
    }
    std::fs::rename(&model_dir, staging.join("model-files")).map_err(|e| e.to_string())?;
    untar(&staging.join("runtime"), &staging)?;
    let runtime_dir = std::fs::read_dir(&staging)
        .map_err(|e| e.to_string())?
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .find(|path| path.is_dir() && path.file_name().is_some_and(|n| n.to_string_lossy().starts_with("sherpa-onnx-v")))
        .ok_or("The speech runtime download wasn't what Campo-Deck expected.")?;
    let runtime = staging.join("runtime-files");
    std::fs::create_dir_all(runtime.join("bin")).map_err(|e| e.to_string())?;
    std::fs::rename(runtime_dir.join("bin").join(program()), runtime.join("bin").join(program())).map_err(|e| e.to_string())?;
    if cfg!(windows) {
        // Windows finds a program's DLLs beside it: onnxruntime.dll and its provider.
        for entry in std::fs::read_dir(runtime_dir.join("bin")).map_err(|e| e.to_string())?.filter_map(Result::ok) {
            let path = entry.path();
            if path.extension().is_some_and(|e| e.eq_ignore_ascii_case("dll")) {
                std::fs::rename(&path, runtime.join("bin").join(entry.file_name())).map_err(|e| e.to_string())?;
            }
        }
    } else {
        // The program looks in `../lib` (its rpath).
        std::fs::rename(runtime_dir.join("lib"), runtime.join("lib")).map_err(|e| e.to_string())?;
    }

    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).map_err(|e| e.to_string())?;
    std::fs::rename(staging.join("model-files"), root.join("model")).map_err(|e| e.to_string())?;
    std::fs::rename(&runtime, root.join("runtime")).map_err(|e| e.to_string())?;
    std::fs::rename(staging.join("lexicon"), root.join("lexicon-en-us.txt")).map_err(|e| e.to_string())?;
    let _ = std::fs::remove_dir_all(&staging);
    if !ready() {
        return Err("Natural voices didn't install completely.".into());
    }
    // A short line proves the runtime starts on this computer.
    synthesize("Ready.", 1, None, &root.join("check.wav"))?;
    let _ = std::fs::remove_file(root.join("check.wav"));
    Ok(())
}

async fn fetch(client: &reqwest::Client, download: &Download, file: &Path, done: u64, total: u64) -> Result<(), String> {
    let failed = |e: String| format!("Couldn't download natural voices: {e}");
    let mut response = client.get(download.url).send().await.map_err(|e| failed(e.to_string()))?;
    if !response.status().is_success() {
        return Err(failed(format!("GitHub answered {}", response.status())));
    }
    let mut out = std::fs::File::create(file).map_err(|e| e.to_string())?;
    let mut digest = Context::new(&SHA256);
    let mut got = 0u64;
    while let Some(chunk) = response.chunk().await.map_err(|e| failed(e.to_string()))? {
        digest.update(&chunk);
        out.write_all(&chunk).map_err(|e| e.to_string())?;
        got += chunk.len() as u64;
        set_status(Status::Downloading { progress: ((done + got.min(download.size)) as f32 / total as f32).min(0.99) });
    }
    let sum: String = digest.finish().as_ref().iter().map(|b| format!("{b:02x}")).collect();
    if sum != download.sha256 {
        let _ = std::fs::remove_file(file);
        return Err("A natural-voice download didn't match its checksum, so Campo-Deck discarded it.".into());
    }
    Ok(())
}

/// Unpacks a `.tar.bz2` into `into`, then deletes it.
fn untar(archive: &Path, into: &Path) -> Result<(), String> {
    let file = std::fs::File::open(archive).map_err(|e| e.to_string())?;
    unpack(bzip2::read::BzDecoder::new(std::io::BufReader::new(file)), into)?;
    let _ = std::fs::remove_file(archive);
    Ok(())
}

/// The most an archive may unpack to, and the most entries it may hold. The model is
/// about 330 MB in a few hundred files.
const UNPACK_BYTES: u64 = 1024 * 1024 * 1024;
const UNPACK_ENTRIES: usize = 20_000;

/// Unpacks a tar stream into `into`: plain files and folders only. A link of any kind, a
/// device, or a path that is absolute or steps out with `..` refuses the whole archive.
/// Files keep their owner's execute bit and nothing else (no setuid, no other owners).
fn unpack<R: std::io::Read>(stream: R, into: &Path) -> Result<(), String> {
    let refused = || "The natural-voice download wasn't what Campo-Deck expected, so it wasn't unpacked.".to_string();
    let mut archive = tar::Archive::new(stream);
    let (mut bytes, mut count) = (0u64, 0usize);
    for entry in archive.entries().map_err(|_| refused())? {
        let mut entry = entry.map_err(|_| refused())?;
        count += 1;
        if count > UNPACK_ENTRIES {
            return Err(refused());
        }
        let kind = entry.header().entry_type();
        // Extended headers carry a following entry's name or times; tar reads them itself.
        if matches!(kind, tar::EntryType::XGlobalHeader | tar::EntryType::XHeader) {
            continue;
        }
        let path = entry.path().map_err(|_| refused())?.into_owned();
        let mut relative = PathBuf::new();
        for part in path.components() {
            match part {
                Component::Normal(name) => relative.push(name),
                Component::CurDir => {}
                Component::ParentDir | Component::RootDir | Component::Prefix(_) => return Err(refused()),
            }
        }
        if relative.as_os_str().is_empty() {
            continue;
        }
        let target = into.join(&relative);
        match kind {
            tar::EntryType::Directory => std::fs::create_dir_all(&target).map_err(|e| e.to_string())?,
            tar::EntryType::Regular => {
                let size = entry.size();
                bytes = bytes.saturating_add(size);
                if bytes > UNPACK_BYTES {
                    return Err(refused());
                }
                if let Some(parent) = target.parent() {
                    std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
                }
                // A file never replaces anything: not a folder, and not a file a link
                // could have put there (links are refused, but check anyway).
                if std::fs::symlink_metadata(&target).is_ok() {
                    return Err(refused());
                }
                let mut out = std::fs::File::create_new(&target).map_err(|e| e.to_string())?;
                let copied = std::io::copy(&mut (&mut entry).take(size), &mut out).map_err(|e| e.to_string())?;
                if copied != size {
                    return Err(refused());
                }
                #[cfg(unix)]
                {
                    use std::os::unix::fs::PermissionsExt;
                    let mode = if entry.header().mode().unwrap_or(0) & 0o100 != 0 { 0o755 } else { 0o644 };
                    std::fs::set_permissions(&target, std::fs::Permissions::from_mode(mode)).map_err(|e| e.to_string())?;
                }
            }
            _ => return Err(refused()),
        }
    }
    Ok(())
}

/// Deletes the downloaded voices.
pub fn remove() -> Result<(), String> {
    if matches!(status(), Status::Downloading { .. }) {
        return Err("Wait for the download to finish.".into());
    }
    if let Some(root) = root() {
        std::fs::remove_dir_all(root).or_else(|e| if e.kind() == std::io::ErrorKind::NotFound { Ok(()) } else { Err(e.to_string()) })?;
    }
    set_status(Status::Missing);
    Ok(())
}

/// The installed pronunciation dictionary, read for one line (about 170,000 words).
pub fn lexicon() -> crate::pronounce::Lexicon {
    paths().and_then(|p| std::fs::read_to_string(p.lexicon).ok()).map(|text| crate::pronounce::parse_lexicon(&text)).unwrap_or_default()
}

/// Writes `text` spoken by `speaker` to `out` as a WAV, with `extra` (pronunciations
/// for words the dictionary lacks) read before the main dictionary. About a second.
pub fn synthesize(text: &str, speaker: u32, extra: Option<&Path>, out: &Path) -> Result<(), String> {
    let p = paths().ok_or("Natural voices aren't installed.")?;
    let lexicons = match extra {
        Some(extra) => format!("{},{}", extra.display(), p.lexicon.display()),
        None => p.lexicon.display().to_string(),
    };
    // Two sentences are made at once, so each takes half the cores (up to four).
    let threads = std::thread::available_parallelism().map(|n| (n.get() / 2).clamp(1, 4)).unwrap_or(2);
    let mut command = Command::new(&p.bin);
    #[cfg(windows)]
    {
        // A console program started from Dashledge would otherwise flash a window.
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    let output = command
        .arg(format!("--kokoro-model={}", p.model.display()))
        .arg(format!("--kokoro-voices={}", p.voices.display()))
        .arg(format!("--kokoro-tokens={}", p.tokens.display()))
        .arg(format!("--kokoro-lexicon={lexicons}"))
        .arg(format!("--num-threads={threads}"))
        .arg(format!("--sid={speaker}"))
        .arg(format!("--output-filename={}", out.display()))
        // The runtime reads anything starting with "-" as an option.
        .arg(text.trim_start_matches(|c: char| c == '-' || c.is_whitespace()))
        .output()
        .map_err(|e| format!("Couldn't start the natural voice: {e}"))?;
    if !output.status.success() || !out.is_file() {
        return Err("The natural voice couldn't say that.".into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_system_downloads_its_own_runtime() {
        let runtime = |os, arch| runtime_for(os, arch).map(|d| d.url.rsplit('/').next().unwrap());
        assert_eq!(runtime("macos", "aarch64"), Some("sherpa-onnx-v2.0.3-osx-arm64-shared.tar.bz2"));
        assert_eq!(runtime("linux", "x86_64"), Some("sherpa-onnx-v2.0.3-linux-x64-shared.tar.bz2"));
        assert_eq!(runtime("linux", "aarch64"), Some("sherpa-onnx-v2.0.3-linux-aarch64-shared-cpu.tar.bz2"));
        assert_eq!(runtime("windows", "x86_64"), Some("sherpa-onnx-v2.0.3-win-x64-shared-MT-Release.tar.bz2"));
        assert_eq!(runtime("windows", "aarch64"), Some("sherpa-onnx-v2.0.3-win-arm64-shared-MT-Release.tar.bz2"));
        // No runtime, no download and no Voice: an Intel Mac, a 32-bit system.
        assert_eq!(runtime("macos", "x86_64"), None);
        assert_eq!(runtime("linux", "arm"), None);
        assert!(downloads_for("macos", "x86_64").is_empty());
        let names: Vec<_> = downloads_for("windows", "x86_64").iter().map(|d| d.name).collect();
        assert_eq!(names, ["model", "runtime", "lexicon"], "the model comes first, so install unpacks it first");
    }

    #[test]
    fn this_system_can_speak() {
        // Every system Dashledge ships for: the Mac on Apple silicon, Windows and Linux on x64 and Arm.
        let shipped = matches!((std::env::consts::OS, std::env::consts::ARCH), ("macos" | "linux" | "windows", "aarch64") | ("linux" | "windows", "x86_64"));
        assert_eq!(available(), shipped);
        assert_eq!(program().ends_with(".exe"), cfg!(windows));
    }

    #[test]
    fn voices_resolve_by_name() {
        assert_eq!(speaker("kokoro:bella"), Some(1));
        assert_eq!(speaker("kokoro:George"), Some(9));
        assert_eq!(speaker("kokoro:nobody"), None);
        assert_eq!(speaker("com.apple.voice.compact.en-US.Samantha"), None);
    }

    /// Downloads for real (about 130 MB): `KOKORO_TEST_DIR=/tmp/x cargo test -- --ignored natural_voice_installs`.
    #[test]
    #[ignore]
    fn natural_voice_installs_and_speaks() {
        let dir = PathBuf::from(std::env::var("KOKORO_TEST_DIR").expect("set KOKORO_TEST_DIR"));
        init(&dir);
        tauri::async_runtime::block_on(install()).expect("install");
        assert_eq!(status(), Status::Ready);
        let out = dir.join("george.wav");
        let started = std::time::Instant::now();
        synthesize("-- Laundry is due now.", 9, None, &out).expect("speak");
        eprintln!("synthesized in {:?}, {} bytes", started.elapsed(), std::fs::metadata(&out).unwrap().len());
        remove().unwrap();
        assert!(!ready());
    }

    #[test]
    fn downloads_are_pinned() {
        for (os, arch, _) in &RUNTIMES {
            for download in downloads_for(os, arch) {
                assert!(download.url.starts_with("https://github.com/k2-fsa/sherpa-onnx/releases/download/"));
                assert_eq!(download.sha256.len(), 64);
                assert!(download.sha256.bytes().all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase()));
            }
            let mb = downloads_for(os, arch).iter().map(|d| d.size).sum::<u64>() / 1_000_000;
            assert!((125..150).contains(&mb), "{os} {arch}: {mb} MB");
        }
    }

    /// A tar entry written byte for byte, so a hostile name or type gets through as is
    /// (`tar::Builder` refuses `..` itself).
    fn entry(out: &mut Vec<u8>, name: &str, kind: tar::EntryType, body: &[u8], link: &str) {
        let mut header = tar::Header::new_old();
        header.as_old_mut().name[..name.len()].copy_from_slice(name.as_bytes());
        header.as_old_mut().linkname[..link.len()].copy_from_slice(link.as_bytes());
        header.set_entry_type(kind);
        header.set_size(body.len() as u64);
        header.set_mode(0o755);
        header.set_cksum();
        out.extend_from_slice(header.as_bytes());
        out.extend_from_slice(body);
        out.resize(out.len().div_ceil(512) * 512, 0);
    }

    fn archive(entries: &[(&str, tar::EntryType, &[u8], &str)]) -> Vec<u8> {
        let mut tar = Vec::new();
        for (name, kind, body, link) in entries {
            entry(&mut tar, name, *kind, body, link);
        }
        tar.resize(tar.len() + 1024, 0);
        let mut packed = bzip2::write::BzEncoder::new(Vec::new(), bzip2::Compression::fast());
        packed.write_all(&tar).unwrap();
        packed.finish().unwrap()
    }

    fn unpacks(entries: &[(&str, tar::EntryType, &[u8], &str)]) -> (tempfile::TempDir, Result<(), String>) {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("download");
        std::fs::write(&file, archive(entries)).unwrap();
        let into = dir.path().join("into");
        std::fs::create_dir(&into).unwrap();
        let result = untar(&file, &into);
        (dir, result)
    }

    #[test]
    fn unpacking_keeps_files_folders_and_the_programs_execute_bit() {
        use tar::EntryType::{Directory, Regular};
        let (dir, result) = unpacks(&[
            ("sherpa-onnx-v2.0.3/", Directory, b"", ""),
            ("./sherpa-onnx-v2.0.3/bin/sherpa-onnx-offline-tts", Regular, b"#!program", ""),
            ("sherpa-onnx-v2.0.3/lib/libonnxruntime.so", Regular, b"library", ""),
        ]);
        result.expect("unpacks");
        let into = dir.path().join("into").join("sherpa-onnx-v2.0.3");
        assert_eq!(std::fs::read(into.join("bin/sherpa-onnx-offline-tts")).unwrap(), b"#!program");
        assert_eq!(std::fs::read(into.join("lib/libonnxruntime.so")).unwrap(), b"library");
        assert!(!dir.path().join("download").exists(), "the archive goes once it's unpacked");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(std::fs::metadata(into.join("bin/sherpa-onnx-offline-tts")).unwrap().permissions().mode() & 0o7777, 0o755);
        }
    }

    #[test]
    fn unpacking_refuses_links_and_paths_outside_the_folder() {
        use tar::EntryType::{Block, Fifo, Link, Regular, Symlink};
        let hostile: [(&str, &[(&str, tar::EntryType, &[u8], &str)]); 7] = [
            ("a .. path", &[("runtime/../../escaped", Regular, b"x", "")]),
            ("a leading ..", &[("../escaped", Regular, b"x", "")]),
            ("an absolute path", &[("/tmp/escaped", Regular, b"x", "")]),
            ("a symbolic link", &[("runtime/lib", Symlink, b"", "/etc")]),
            ("a hard link", &[("runtime/passwd", Link, b"", "/etc/passwd")]),
            ("a device", &[("runtime/disk", Block, b"", "")]),
            ("a pipe", &[("runtime/pipe", Fifo, b"", "")]),
        ];
        for (what, entries) in hostile {
            let (dir, result) = unpacks(entries);
            assert!(result.is_err(), "{what} is refused");
            assert!(!dir.path().join("escaped").exists() && !dir.path().parent().unwrap().join("escaped").exists(), "{what} wrote nothing outside");
            assert!(std::fs::symlink_metadata(dir.path().join("into/runtime/lib")).is_err(), "{what} left no link");
        }
        // A link anywhere refuses the whole archive, even after good files.
        let (_dir, result) = unpacks(&[("runtime/ok", Regular, b"fine", ""), ("runtime/evil", Symlink, b"", "../../..")]);
        assert!(result.is_err());
    }
}
