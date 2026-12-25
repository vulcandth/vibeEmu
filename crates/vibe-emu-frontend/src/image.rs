//! Pixel captures shared by the player frontends.
use std::io;

/// An 8-bit unpremultiplied RGBA image for the platform's texture API.
pub struct RgbaImage {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

/// Decode a single icon. Reject oversized headers before allocating pixels.
/// Use the transformed color type so indexed and transparent PNGs work too.
pub fn read_icon(bytes: &[u8], max_edge: u32) -> Option<RgbaImage> {
    let cursor = io::Cursor::new(bytes);
    let mut decoder = png::Decoder::new(cursor);
    decoder.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
    decoder.set_limits(png::Limits {
        bytes: 4 * 1024 * 1024,
    });
    let header = decoder.read_header_info().ok()?;
    if header.width > max_edge || header.height > max_edge {
        return None;
    }
    let mut reader = decoder.read_info().ok()?;
    if reader.info().animation_control.is_some() {
        return None;
    }
    let buffer_size = reader.output_buffer_size()?;
    let mut buf = vec![0; buffer_size];
    let info = reader.next_frame(&mut buf).ok()?;
    let data = &buf[..info.buffer_size()];
    let pixel_count = info.width as usize * info.height as usize;
    let mut rgba = Vec::with_capacity(pixel_count * 4);
    match info.color_type {
        png::ColorType::Rgba => rgba.extend_from_slice(data),
        png::ColorType::Rgb => {
            for chunk in data.as_chunks::<3>().0 {
                rgba.extend_from_slice(&[chunk[0], chunk[1], chunk[2], 0xFF]);
            }
        }
        png::ColorType::Grayscale => {
            for &g in data {
                rgba.extend_from_slice(&[g, g, g, 0xFF]);
            }
        }
        png::ColorType::GrayscaleAlpha => {
            for chunk in data.as_chunks::<2>().0 {
                rgba.extend_from_slice(&[chunk[0], chunk[0], chunk[0], chunk[1]]);
            }
        }
        _ => return None,
    }
    Some(RgbaImage {
        rgba,
        width: info.width,
        height: info.height,
    })
}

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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decode_icons_with_transparency_and_bounds() {
        let mut bytes = vec![];
        {
            let mut enc = png::Encoder::new(&mut bytes, 2, 1);
            enc.set_color(png::ColorType::Indexed);
            enc.set_palette(vec![18, 25, 32, 244, 208, 101]);
            enc.set_trns(vec![0, 255]);
            let mut out = enc.write_header().unwrap();
            out.write_image_data(&[0, 1]).unwrap();
            out.finish().unwrap();
        }
        let icon = read_icon(&bytes, 2).unwrap();
        assert_eq!((icon.width, icon.height), (2, 1));
        assert_eq!(icon.rgba, [18, 25, 32, 0, 244, 208, 101, 255]);
        assert!(read_icon(&bytes, 1).is_none());
        assert!(read_icon(&bytes[..30], 192).is_none());
        assert!(read_icon(b"<html>offline</html>", 192).is_none());
    }

    #[test]
    fn decode_all_direct_color_formats() {
        use png::ColorType::*;
        for (color, source, expected) in [
            (Grayscale, &[13][..], [13, 13, 13, 255]),
            (GrayscaleAlpha, &[42, 64], [42, 42, 42, 64]),
            (Rgb, &[1, 21, 35], [1, 21, 35, 255]),
            (Rgba, &[6, 7, 8, 9], [6, 7, 8, 9]),
        ] {
            let mut bytes = vec![];
            write_png(&mut bytes, 1, 1, color, source).unwrap();
            assert_eq!(read_icon(&bytes, 1).unwrap().rgba, expected);
        }
    }
}
