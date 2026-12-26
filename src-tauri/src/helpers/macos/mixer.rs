//! The Mischpult widget's helper: `DashledgeMixer` in the app's Helpers folder, built from
//! `src-tauri/mixer/mixer.swift`. It stays a program of its own because it carries other
//! apps' sound: if it stops, macOS gives each app its normal path to the speakers back, and
//! Dashledge keeps running.
//!
//! It gets its port and key on standard input, which it also watches: once Dashledge is
//! gone, however that happened, it ends too.
use super::super::Served;
use std::io::Write;
use std::net::{Ipv4Addr, SocketAddr, TcpListener, TcpStream};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
use std::sync::Mutex;
use std::time::{Duration, Instant};

static CHILD: Mutex<Option<Child>> = Mutex::new(None);
static ENDING: AtomicBool = AtomicBool::new(false);

fn launch(port: u16, key: &str) -> Result<Child, String> {
    let program = std::env::current_exe().map_err(|e| e.to_string())?.with_file_name("../Helpers/DashledgeMixer");
    let mut child = Command::new(program).stdin(Stdio::piped()).stdout(Stdio::null()).stderr(Stdio::null()).spawn().map_err(|e| e.to_string())?;
    // The pipe stays open in `child` for as long as Dashledge runs.
    let told = child.stdin.as_mut().ok_or("no input").and_then(|input| writeln!(input, "{port} {key}").map_err(|_| "it ended at once"));
    if let Err(why) = told {
        let _ = child.kill();
        let _ = child.wait();
        return Err(why.into());
    }
    Ok(child)
}
fn answers(port: u16) -> bool {
    TcpStream::connect_timeout(&SocketAddr::from((Ipv4Addr::LOCALHOST, port)), Duration::from_millis(200)).is_ok()
}

/// Starts the mixer and keeps it running. Two mixers would each take an app's sound, so a
/// separate helper that still runs at `old` keeps the job.
pub fn start(old: u16, key: String) -> Result<Served, String> {
    if answers(old) {
        return Err("the separate mixer helper is still running".into());
    }
    let port = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).and_then(|l| l.local_addr()).map_err(|e| e.to_string())?.port();
    *CHILD.lock().unwrap_or_else(|e| e.into_inner()) = Some(launch(port, &key)?);
    let served = Served { port, key: key.clone() };
    std::thread::spawn(move || {
        // It ends by itself when macOS restarts its sound system. One that keeps ending gets
        // a longer break each time.
        let (mut started, mut pause) = (Instant::now(), 1);
        while !ENDING.load(SeqCst) {
            std::thread::sleep(Duration::from_secs(1));
            let mut child = CHILD.lock().unwrap_or_else(|e| e.into_inner());
            if child.as_mut().is_some_and(|c| matches!(c.try_wait(), Ok(None))) {
                continue;
            }
            *child = None;
            drop(child);
            pause = if started.elapsed() > Duration::from_secs(60) { 1 } else { (pause * 2).min(60) };
            crate::log(&format!("helper mischpult: ended, starting again in {pause} s"));
            std::thread::sleep(Duration::from_secs(pause));
            let mut child = CHILD.lock().unwrap_or_else(|e| e.into_inner());
            if !ENDING.load(SeqCst) {
                *child = launch(port, &key).inspect_err(|why| crate::log(&format!("helper mischpult: {why}"))).ok();
                started = Instant::now();
            }
        }
    });
    let end = Instant::now() + Duration::from_secs(3);
    while !answers(port) && Instant::now() < end {
        std::thread::sleep(Duration::from_millis(50));
    }
    Ok(served)
}

pub fn stop() {
    ENDING.store(true, SeqCst);
    if let Some(mut child) = CHILD.lock().unwrap_or_else(|e| e.into_inner()).take() {
        drop(child.stdin.take());
        let _ = child.kill();
        let _ = child.wait();
    }
}
