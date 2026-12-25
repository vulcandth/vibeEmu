use std::path::Path;

fn main() {
    // This is the client and its runtime. There is no integration DLL,
    // editor, disc reader or archive decoder in the player.
    let root = Path::new("vendor/rcheevos-12.5.0");
    let sources = [
        "src/rapi/rc_api_common.c",
        "src/rapi/rc_api_info.c",
        "src/rapi/rc_api_runtime.c",
        "src/rapi/rc_api_user.c",
        "src/rc_client.c",
        "src/rc_compat.c",
        "src/rc_util.c",
        "src/rc_version.c",
        "src/rcheevos/alloc.c",
        "src/rcheevos/condition.c",
        "src/rcheevos/condset.c",
        "src/rcheevos/consoleinfo.c",
        "src/rcheevos/format.c",
        "src/rcheevos/lboard.c",
        "src/rcheevos/memref.c",
        "src/rcheevos/operand.c",
        "src/rcheevos/rc_validate.c",
        "src/rcheevos/richpresence.c",
        "src/rcheevos/runtime.c",
        "src/rcheevos/runtime_progress.c",
        "src/rcheevos/trigger.c",
        "src/rcheevos/value.c",
        "src/rhash/md5.c",
    ];
    println!("cargo:rerun-if-changed={}", root.display());
    println!("cargo:rerun-if-changed=src/client.c");
    let mut native = cc::Build::new();
    native
        .include(root.join("include"))
        .include(root.join("src"))
        .define("RC_STATIC", None)
        .define("_CRT_SECURE_NO_WARNINGS", None);
    native
        .clone()
        .warnings(false)
        .files(sources.map(|file| root.join(file)))
        .compile("rcheevos");
    native.file("src/client.c").compile("vibe_ra");
}
