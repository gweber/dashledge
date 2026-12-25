fn main() {
    // The native code is the Mac's own: Apple Music, Photos, EventKit, speech, windows
    // and Spaces. Other systems build without it.
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("macos") {
        macos();
    }
    tauri_build::build()
}

fn macos() {
    let out = std::env::var("OUT_DIR").unwrap();
    let dictionary = "/System/Applications/Music.app/Contents/Resources/com.apple.Music.sdef";
    let status = std::process::Command::new("xcrun")
        .args(["sdp", "-fh", "--basename", "Music", dictionary])
        .current_dir(&out).status().expect("generate Music scripting interface");
    assert!(status.success(), "could not generate the Music scripting interface");
    println!("cargo:rerun-if-changed={dictionary}");
    cc::Build::new()
        .include(&out)
        .file("photos.m")
        .file("desk_calendar.m")
        .file("reminders.m")
        .file("speech.m")
        .file("apple_music.m")
        .file("native.m")
        .file("spotify_spectrum.m")
        .file("access.m")
        .file("web_view.m")
        .file("ddc.m")
        .file("edge_slider.m")
        .flag("-fobjc-arc")
        .compile("edge_native");
    println!("cargo:rerun-if-changed=photos.m");
    println!("cargo:rerun-if-changed=desk_calendar.m");
    println!("cargo:rerun-if-changed=reminders.m");
    println!("cargo:rerun-if-changed=speech.m");
    println!("cargo:rerun-if-changed=native.m");
    println!("cargo:rerun-if-changed=spotify_spectrum.m");
    println!("cargo:rerun-if-changed=apple_music.m");
    println!("cargo:rerun-if-changed=access.m");
    println!("cargo:rerun-if-changed=web_view.m");
    println!("cargo:rerun-if-changed=ddc.m");
    println!("cargo:rerun-if-changed=edge_slider.m");
    for name in ["Photos", "Vision", "EventKit", "AVFoundation", "Foundation", "AppKit", "IOKit", "Metal", "CoreAudio", "Accelerate", "ScriptingBridge", "ImageIO", "LinkPresentation", "CoreServices"] {
        println!("cargo:rustc-link-lib=framework={name}");
    }
}
