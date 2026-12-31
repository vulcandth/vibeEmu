use std::env;
use std::fs;
use std::path::{Path, PathBuf};

const README_ABOUT_EXCERPT_START: &str = "<!-- about-page-excerpt:start -->";
const README_ABOUT_EXCERPT_END: &str = "<!-- about-page-excerpt:end -->";

fn main() {
    println!("cargo:rerun-if-env-changed=VIBEEMU_APP_VERSION");
    println!("cargo:rerun-if-changed=../../gfx/vibeEmu.ico");
    println!("cargo:rerun-if-changed=../../README.md");
    println!("cargo:rerun-if-changed=LICENSE");
    println!("cargo:rerun-if-changed=THIRD_PARTY_LICENSES.md");

    // gilrs provides input but no force feedback on macOS. Keep the
    // Core Haptics framework optional on older Intel Macs.
    #[cfg(target_os = "macos")]
    if env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("macos") {
        let source = "src/gamepad/rumble/motor.m";
        println!("cargo:rerun-if-changed={source}");
        cc::Build::new()
            .file(source)
            .flag("-fobjc-arc")
            .flag("-fblocks")
            .compile("vibe_gamepad");
        println!("cargo:rustc-link-lib=framework=GameController");
        println!("cargo:rustc-link-arg=-Wl,-weak_framework,CoreHaptics");
    }

    // Build scripts run on the host. Only embed a Win32 resource when the
    // requested target is Windows as well.
    #[cfg(windows)]
    if env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let mut res = winres::WindowsResource::new();
        res.set_icon("../../gfx/vibeEmu.ico");
        res.set("ProductName", "vibeEmu");
        res.set("FileDescription", "vibeEmu");
        if let Ok(version) = env::var("VIBEEMU_APP_VERSION") {
            res.set("ProductVersion", &version);
            res.set("FileVersion", &version);
        }
        res.compile().expect("failed to embed Windows icon");
    }

    copy_legal_files_to_binary_output_dir();
    embed_author_statement();
}

fn embed_author_statement() {
    let manifest_dir = PathBuf::from(
        env::var_os("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR should be available"),
    );
    let out_dir =
        PathBuf::from(env::var_os("OUT_DIR").expect("OUT_DIR should be available during build"));
    let readme = fs::read_to_string(manifest_dir.join("../../README.md"))
        .expect("failed to read workspace README.md for about page excerpt");
    fs::write(out_dir.join("author.txt"), extract_about_excerpt(&readme))
        .expect("failed to write the author's statement");
}

fn copy_legal_files_to_binary_output_dir() {
    let manifest_dir = PathBuf::from(
        env::var_os("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR should be available"),
    );
    let out_dir =
        PathBuf::from(env::var_os("OUT_DIR").expect("OUT_DIR should be available during build"));
    let binary_dir = cargo_profile_output_dir(&out_dir)
        .expect("OUT_DIR should include target profile directory");

    copy_file(&manifest_dir.join("LICENSE"), &binary_dir.join("LICENSE"));

    let third_party_md_path = manifest_dir.join("THIRD_PARTY_LICENSES.md");
    let third_party_md = fs::read_to_string(&third_party_md_path)
        .expect("failed to read THIRD_PARTY_LICENSES.md from vibe-emu-ui crate");
    copy_file(
        &third_party_md_path,
        &binary_dir.join("THIRD_PARTY_LICENSES.md"),
    );
    fs::write(
        binary_dir.join("THIRD_PARTY_LICENSES.html"),
        markdown_html_document(&third_party_md),
    )
    .expect("failed to write THIRD_PARTY_LICENSES.html next to executable output");
}

fn copy_file(source: &Path, destination: &Path) {
    fs::copy(source, destination).unwrap_or_else(|error| {
        panic!(
            "failed to copy {} to {}: {error}",
            source.display(),
            destination.display()
        )
    });
}

fn markdown_html_document(markdown: &str) -> String {
    let escaped = markdown
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;");
    format!(
        "<!doctype html><html><head><meta charset=\"utf-8\"><title>Third-party licenses</title></head><body><pre>{escaped}</pre></body></html>"
    )
}

fn extract_about_excerpt(readme: &str) -> String {
    let excerpt = readme
        .split_once(README_ABOUT_EXCERPT_START)
        .and_then(|(_, rest)| {
            rest.split_once(README_ABOUT_EXCERPT_END)
                .map(|(excerpt, _)| excerpt)
        })
        .map(str::trim)
        .filter(|excerpt| !excerpt.is_empty())
        .expect("README about-page excerpt markers should contain content");

    // Undo Markdown line wrapping but preserve the author's paragraph breaks.
    let mut text = String::new();
    for line in excerpt.lines().map(str::trim) {
        let line = line.strip_prefix('>').unwrap_or(line).trim();
        if line.is_empty() {
            text.push_str("\n\n");
        } else {
            if !text.is_empty() && !text.ends_with('\n') {
                text.push(' ');
            }
            text.push_str(&line.replace(['*', '_'], ""));
        }
    }
    text
}

/// Cargo exposes `OUT_DIR` as a nested path under `target/<profile>/build/.../out`.
/// We climb to the `build` segment and use its parent so legal files are written
/// directly into the same profile directory where the executable is emitted.
fn cargo_profile_output_dir(out_dir: &Path) -> Option<&Path> {
    out_dir.ancestors().find_map(|ancestor| {
        if ancestor.file_name().is_some_and(|name| name == "build") {
            ancestor.parent()
        } else {
            None
        }
    })
}
