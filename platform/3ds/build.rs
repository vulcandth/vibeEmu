use std::{env, fs, path::PathBuf};
fn main() {
    for key in [
        "VIBE3DS_ROM",
        "VIBE3DS_SERVER",
        "VIBE3DS_TOKEN",
        "VIBE3DS_BUILD",
    ] {
        println!("cargo:rerun-if-env-changed={key}");
    }
    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("horizon") {
        return;
    }
    println!("cargo:rerun-if-changed=src/network_ctru.c");
    println!("cargo:rerun-if-env-changed=DEVKITPRO");
    println!("cargo:rerun-if-env-changed=DEVKITARM");
    println!("cargo:rerun-if-changed=src/loader_ctru.c");
    println!("cargo:rerun-if-changed=src/audio_ctru.c");
    println!("cargo:rerun-if-changed=src/present_ctru.c");
    let sdk = env::var("DEVKITPRO").expect("DEVKITPRO");
    let compiler = env::var("DEVKITARM").expect("DEVKITARM");
    cc::Build::new()
        .compiler(format!("{compiler}/bin/arm-none-eabi-gcc"))
        .archiver(format!("{compiler}/bin/arm-none-eabi-ar"))
        .include(format!("{sdk}/libctru/include"))
        .flag("-march=armv6k")
        .flag("-mfloat-abi=hard")
        .flag("-mfpu=vfp")
        .warnings_into_errors(true)
        .file("src/network_ctru.c")
        .file("src/loader_ctru.c")
        .file("src/audio_ctru.c")
        .file("src/present_ctru.c")
        .compile("vibe_network");
    let rom =
        env::var("VIBE3DS_ROM").expect("Set VIBE3DS_ROM to your own ROM; it is never committed");
    println!("cargo:rerun-if-changed={rom}");
    fs::copy(
        rom,
        PathBuf::from(env::var_os("OUT_DIR").unwrap()).join("benchmark.gbc"),
    )
    .unwrap();
    for (key, default) in [
        ("VIBE3DS_SERVER", "10.0.0.38:8765"),
        ("VIBE3DS_TOKEN", "offline"),
        ("VIBE3DS_BUILD", "development"),
    ] {
        println!(
            "cargo:rustc-env={key}={}",
            env::var(key).unwrap_or_else(|_| default.into())
        );
    }
}
