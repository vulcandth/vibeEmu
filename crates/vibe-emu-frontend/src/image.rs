//! Pixel captures shared by the player frontends.
use std::io;

/// Encode a single native-resolution image with 8 bits per channel.
pub fn write_png(
    output: impl io::Write,
    width: u32,
    height: u32,
    color: png::ColorType,
    bytes: &[u8],
) -> io::Result<()> {
    let mut encoder = png::Encoder::new(output, width, height);
    encoder.set_color(color);
    encoder.set_depth(png::BitDepth::Eight);
    let mut writer = encoder.write_header()?;
    writer.write_image_data(bytes)?;
    // Dropping the writer would discard errors flushing the final chunk.
    writer.finish()?;
    Ok(())
}
