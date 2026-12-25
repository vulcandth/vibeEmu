//! Compare the curated captures after rendering the complete gallery, so a
//! failure still leaves all of the new previews available for review.
use super::*;
use std::path::Path;

const CURATED: &[&str] = &[
    "welcome",
    "play",
    "play-dmg",
    "play-sgb",
    "play-sgb-color",
    "picture-only",
    "speed-menu",
    "game-menu",
    "develop",
    "develop-running",
    "game-preview",
    "debugger",
    "debugger-columns",
    "symbol-suggestions",
    "condition",
    "event-compact",
    "profiler-compact",
    "event-scroll",
    "event-interval",
    "event-break",
    "profiler",
    "routine",
    "call-tree",
    "timing",
    "video-map",
    "video-tiles",
    "video-sprites",
    "video-palettes",
    "watchpoints",
    "sound",
    "sound-compact",
    "sound-frozen",
    "exceptions",
    "settings",
    "system-boot",
    "mobile-adapter",
    "link-cable",
    "four-player",
    "save-states",
    "print-gallery",
    "achievement-login",
    "achievement-unlock",
    "achievements",
    "updates",
    "help-search",
    "about",
];

/// Vulkan rasterization and font coverage differ slightly across adapters.
/// Ignore tiny channel rounding errors. Report the bounds of visible changes.
fn changes(reference: &[u8], rendered: &[u8], width: usize) -> Option<String> {
    assert_eq!(reference.len(), rendered.len());
    let mut x0 = width;
    let mut y0 = usize::MAX;
    let (mut x1, mut y1) = (0, 0);
    let mut changed = 0;
    for (i, (before, after)) in reference
        .as_chunks::<4>()
        .0
        .iter()
        .zip(rendered.as_chunks::<4>().0)
        .enumerate()
    {
        if before.iter().zip(after).any(|(&a, &b)| a.abs_diff(b) > 3) {
            changed += 1;
            let (x, y) = (i % width, i / width);
            x0 = x0.min(x);
            x1 = x1.max(x);
            y0 = y0.min(y);
            y1 = y1.max(y);
        }
    }
    // Allow a few pixels at triangle edges. A displaced label, row, menu
    // boundary or change in the game's position should always be reviewed.
    let allowance = (reference.len() / 4 / 10_000).max(12);
    (changed > allowance).then(|| format!("{changed} pixels in ({x0}, {y0})–({x1}, {y1})"))
}

fn read_image(path: &Path) -> ([u32; 2], Vec<u8>) {
    let file = std::fs::File::open(path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    let mut decoder = png::Decoder::new(std::io::BufReader::new(file))
        .read_info()
        .unwrap();
    let mut buf = vec![0; decoder.output_buffer_size().unwrap()];
    let info = decoder.next_frame(&mut buf).unwrap();
    assert_eq!(info.color_type, png::ColorType::Rgba, "{}", path.display());
    assert_eq!(info.bit_depth, png::BitDepth::Eight);
    buf.truncate(info.buffer_size());
    ([info.width, info.height], buf)
}

pub(super) fn compare(dir: &Path) {
    let reference = workspace().join("docs/screenshots");
    let mut issues = Vec::new();
    for &name in CURATED {
        // The modal follows the desktop's button order. Compare the entire
        // dialog in both layouts, including the two button labels.
        let expected_name = match name {
            "condition" if cfg!(windows) => "condition-windows",
            _ => name,
        };
        let (size, expected) = read_image(&reference.join(format!("{expected_name}.png")));
        let (actual, pixels) = read_image(&dir.join(format!("{name}.png")));
        if size != actual {
            issues.push(format!("{name}: expected {size:?}, got {actual:?}"));
        } else if let Some(detail) = changes(&expected, &pixels, size[0] as usize) {
            issues.push(format!("{name}: {detail}"));
        }
    }
    assert!(
        issues.is_empty(),
        "Review changed previews in {} and update the approved captures in docs/screenshots if intentional.\n{}",
        dir.display(),
        issues.join("\n")
    );
}

#[test]
fn comparison_ignores_rounding_and_locates_a_moved_control() {
    let before = vec![100; 64 * 4];
    let mut after = vec![102; 64 * 4];
    assert!(changes(&before, &after, 8).is_none());
    after[8 * 4..24 * 4].fill(210);
    assert_eq!(
        changes(&before, &after, 8).as_deref(),
        Some("16 pixels in (0, 1)–(7, 2)")
    );
}
