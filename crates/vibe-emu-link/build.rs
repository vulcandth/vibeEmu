fn main() {
    println!("cargo:rerun-if-changed=src/horizon.c");
    println!("cargo:rerun-if-env-changed=DEVKITPRO");
    println!("cargo:rerun-if-env-changed=DEVKITARM");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("horizon") {
        return;
    }
    let sdk = std::env::var("DEVKITPRO").expect("DEVKITPRO");
    let compiler = std::env::var("DEVKITARM").expect("DEVKITARM");
    cc::Build::new()
        .compiler(format!("{compiler}/bin/arm-none-eabi-gcc"))
        .archiver(format!("{compiler}/bin/arm-none-eabi-ar"))
        .include(format!("{sdk}/libctru/include"))
        .flag("-march=armv6k")
        .flag("-mfloat-abi=hard")
        .flag("-mfpu=vfp")
        .warnings_into_errors(true)
        .file("src/horizon.c")
        .compile("vibe_link_socket");
}
