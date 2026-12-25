// Run the packaged executable on the native host. eframe keeps the window
// hidden until it paints its first frame. Check its owner and size without
// recording the screen or asking for Accessibility access.
import CoreGraphics
import Foundation

func showsPlayer(_ pid: pid_t) -> Bool {
    let windows = CGWindowListCopyWindowInfo(.optionOnScreenOnly, kCGNullWindowID)
    return (windows as? [[String: Any]] ?? []).contains { window in
        guard (window[kCGWindowOwnerPID as String] as? NSNumber)?.int32Value == pid,
              (window[kCGWindowLayer as String] as? Int) == 0,
              let bounds = window[kCGWindowBounds as String] as? [String: NSNumber]
        else { return false }
        return (bounds["Width"]?.intValue ?? 0) >= 160 && (bounds["Height"]?.intValue ?? 0) >= 144
    }
}

func checkLaunch(_ bundle: URL, rom: URL?, debug: Bool) throws -> Bool {
    let files = FileManager.default
    let root = files.temporaryDirectory.appendingPathComponent(UUID().uuidString)
    try files.createDirectory(at: root, withIntermediateDirectories: false)
    defer { try? files.removeItem(at: root) }

    let app = Process()
    app.executableURL = bundle.appendingPathComponent("Contents/MacOS/vibeEmu")
    app.currentDirectoryURL = root
    app.environment = ["HOME": root.path, "XDG_CONFIG_HOME": root.path, "XDG_DATA_HOME": root.path]
    var args = ["--log-level", "info"]
    if let rom {
        let copy = root.appendingPathComponent(rom.lastPathComponent)
        try files.copyItem(at: rom, to: copy)
        args += ["--skip-boot", copy.path]
    }
    if debug { args.append("--debug") }
    app.arguments = args

    // Check the context created by the player, not just the presence of
    // any window (which could be a native error alert).
    let log = root.appendingPathComponent("player.log")
    try Data().write(to: log)
    let output = try FileHandle(forWritingTo: log)
    app.standardError = output
    defer {
        output.closeFile()
        if let text = try? String(contentsOf: log, encoding: .utf8) { print(text) }
    }
    try app.run()
    defer {
        if app.isRunning {
            app.terminate()
            app.waitUntilExit()
        }
    }

    let deadline = ProcessInfo.processInfo.systemUptime + 30
    while app.isRunning && ProcessInfo.processInfo.systemUptime < deadline {
        if showsPlayer(app.processIdentifier) {
            // A crash during the first few swaps must fail the check too.
            Thread.sleep(forTimeInterval: 2)
            let text = try String(contentsOf: log, encoding: .utf8)
            guard text.contains("Player initialized with ") else { return false }
            #if arch(x86_64)
            guard text.contains("Player initialized with OpenGL"),
                  !text.contains("Selected wgpu adapter") else { return false }
            #endif
            return app.isRunning && showsPlayer(app.processIdentifier)
        }
        Thread.sleep(forTimeInterval: 0.1)
    }
    return false
}

let bundle = URL(fileURLWithPath: CommandLine.arguments[1])
let demo = URL(fileURLWithPath: CommandLine.arguments[2])
let launches: [(String, URL?, Bool)] = [
    ("no cartridge", nil, false), ("Play", demo, false), ("Develop", demo, true)
]
for (name, game, debug) in launches {
    guard try checkLaunch(bundle, rom: game, debug: debug) else {
        print("No stable player window (\(name))")
        exit(1)
    }
    print("Player window visible (\(name))")
}
