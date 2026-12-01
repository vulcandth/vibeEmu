mod benchmark;
#[cfg(target_os = "horizon")]
mod console;
#[cfg(target_os = "horizon")]
mod frontend_ctru;

#[cfg(target_os = "horizon")]
fn main() {
    console::run();
}

#[cfg(not(target_os = "horizon"))]
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<_> = std::env::args().collect();
    if args.get(1).map(String::as_str) == Some("--release-data") {
        let root = std::path::Path::new(args.get(2).ok_or("missing object root")?);
        let release =
            serde_json::from_slice(&std::fs::read(args.get(3).ok_or("missing release JSON")?)?)?;
        let bundle = vibe_emu_3ds::protocol::Bundle::load(root, release)?;
        let mut session = benchmark::Session::new(
            &bundle.rom,
            &bundle.config.workload,
            bundle.config.frames,
            bundle.config.warmup,
        );
        while !session.complete() {
            session.step_with_buttons(bundle.input[session.frame as usize]);
        }
        println!("{}", serde_json::to_string(&session.report())?);
        return Ok(());
    }
    let path = args
        .get(1)
        .ok_or("usage: vibe-emu-3ds ROM [intro|room] [frames] [warmup]")?;
    let workload = args.get(2).map_or("intro", String::as_str);
    if !["intro", "room"].contains(&workload) {
        return Err("unknown workload".into());
    }
    let frames = args.get(3).map_or(Ok(600), |s| s.parse())?;
    let warmup = args
        .get(4)
        .map_or(Ok(if workload == "room" { 6600 } else { 300 }), |s| {
            s.parse()
        })?;
    if frames == 0 {
        return Err("frames must be positive".into());
    }
    let rom = std::fs::read(path)?;
    let mut session = benchmark::Session::new(&rom, workload, frames, warmup);
    while !session.complete() {
        session.step();
    }
    println!("{}", serde_json::to_string(&session.report())?);
    Ok(())
}
