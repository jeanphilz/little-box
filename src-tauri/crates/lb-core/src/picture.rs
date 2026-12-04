//! Clipboard images: the Windows DIB format (a bitmap image without a file
//! header) and PNG, in both directions.

use std::io::Cursor;

/// Image kept: at most 10 MB once in PNG.
pub const MAX_PNG: usize = 10 * 1024 * 1024;
/// Raw image accepted for conversion (a 4K screen weighs 33 MB).
pub const MAX_DIB: usize = 64 * 1024 * 1024;

const MAX_SIDE: u32 = 16_384;
const MAX_PIXELS: u64 = 40_000_000;
const HEADER: usize = 40;
const BITFIELDS: u32 = 3;

pub struct Png {
    pub data: Vec<u8>,
    pub width: u32,
    pub height: u32,
}

fn fits(width: u32, height: u32) -> bool {
    width > 0
        && height > 0
        && width <= MAX_SIDE
        && height <= MAX_SIDE
        && u64::from(width) * u64::from(height) <= MAX_PIXELS
}

fn u32_at(bytes: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(bytes.get(at..at + 4)?.try_into().ok()?))
}

/// Pixel component selected by its mask, scaled to 8 bits.
fn channel(pixel: u32, mask: u32) -> u8 {
    if mask == 0 {
        return 0;
    }
    let largest = u64::from(mask >> mask.trailing_zeros());
    let value = u64::from((pixel & mask) >> mask.trailing_zeros());
    (value * 255 / largest) as u8
}

/// DIB with 24 or 32 bits per pixel, as the clipboard provides it.
pub fn dib_to_png(dib: &[u8]) -> Option<Png> {
    let header = u32_at(dib, 0)? as usize;
    let width = u32_at(dib, 4)?;
    let signed_height = u32_at(dib, 8)? as i32;
    let height = signed_height.unsigned_abs();
    let bits = u32::from(u16::from_le_bytes(dib.get(14..16)?.try_into().ok()?));
    let compression = u32_at(dib, 16)?;
    let colors = u32_at(dib, 32)? as usize;
    let bitfields = compression == BITFIELDS && bits == 32;
    if header < HEADER
        || header > dib.len()
        || !fits(width, height)
        || !matches!(bits, 24 | 32)
        || !(compression == 0 || bitfields)
        || colors > 256
    {
        return None;
    }

    let mut masks = [0x00FF_0000, 0x0000_FF00, 0x0000_00FF, 0xFF00_0000];
    if bitfields {
        for (index, mask) in masks.iter_mut().take(3).enumerate() {
            *mask = u32_at(dib, HEADER + index * 4)?;
        }
        if header >= 56 {
            masks[3] = u32_at(dib, HEADER + 12)?;
        }
    }
    // With the short header, the masks follow it instead of being part of it.
    let extra = if bitfields && header == HEADER { 12 } else { 0 };
    let start = header + extra + colors * 4;
    let (width_px, height_px) = (width as usize, height as usize);
    let stride = (width_px * bits as usize).div_ceil(32) * 4;
    let pixels = dib.get(start..start + stride * height_px)?;

    let step = bits as usize / 8;
    let mut rgba = Vec::with_capacity(width_px * height_px * 4);
    for row in 0..height_px {
        // Positive height: the first stored row is the bottom one.
        let line = if signed_height < 0 {
            row
        } else {
            height_px - 1 - row
        };
        let source = &pixels[line * stride..line * stride + width_px * step];
        for point in source.chunks_exact(step) {
            if step == 4 {
                let value = u32::from_le_bytes([point[0], point[1], point[2], point[3]]);
                rgba.extend(masks.map(|mask| channel(value, mask)));
            } else {
                rgba.extend([point[2], point[1], point[0], 255]);
            }
        }
    }

    // Many programs leave the alpha at zero: without this fix, the image would
    // be invisible.
    if rgba.as_chunks::<4>().0.iter().all(|p| p[3] == 0) {
        rgba.as_chunks_mut::<4>()
            .0
            .iter_mut()
            .for_each(|p| p[3] = 255);
    }
    rgba_to_png(width, height, &rgba)
}

/// PNG from red, green, blue, alpha pixels, row by row from the top.
pub fn rgba_to_png(width: u32, height: u32, rgba: &[u8]) -> Option<Png> {
    if !fits(width, height) || rgba.len() != width as usize * height as usize * 4 {
        return None;
    }
    let opaque = rgba.as_chunks::<4>().0.iter().all(|p| p[3] == 255);
    let data: Vec<u8> = if opaque {
        rgba.as_chunks::<4>()
            .0
            .iter()
            .flat_map(|p| [p[0], p[1], p[2]])
            .collect()
    } else {
        rgba.to_vec()
    };

    let mut out = Vec::new();
    let mut encoder = png::Encoder::new(&mut out, width, height);
    encoder.set_color(if opaque {
        png::ColorType::Rgb
    } else {
        png::ColorType::Rgba
    });
    encoder.set_depth(png::BitDepth::Eight);
    encoder.set_compression(png::Compression::Fast);
    let mut writer = encoder.write_header().ok()?;
    writer.write_image_data(&data).ok()?;
    writer.finish().ok()?;
    Some(Png {
        data: out,
        width,
        height,
    })
}

/// The PNG without what follows its end: the clipboard rounds up block sizes,
/// and two copies of the same image must be identical.
pub fn trim_png(data: &[u8]) -> Option<&[u8]> {
    png_size(data)?;
    let mut at = 8;
    loop {
        let length = u32::from_be_bytes(data.get(at..at + 4)?.try_into().ok()?) as usize;
        let kind = data.get(at + 4..at + 8)?;
        // Length, type, data, then checksum.
        at = at.checked_add(length)?.checked_add(12)?;
        if kind == b"IEND" {
            return data.get(..at);
        }
    }
}

/// Dimensions read from the header, without decoding the image.
pub fn png_size(data: &[u8]) -> Option<(u32, u32)> {
    if !data.starts_with(b"\x89PNG\r\n\x1a\n") || data.get(12..16)? != b"IHDR" {
        return None;
    }
    let width = u32::from_be_bytes(data.get(16..20)?.try_into().ok()?);
    let height = u32::from_be_bytes(data.get(20..24)?.try_into().ok()?);
    fits(width, height).then_some((width, height))
}

/// (width, height, red, green, blue, alpha pixels).
pub fn png_to_rgba(data: &[u8]) -> Option<(u32, u32, Vec<u8>)> {
    let (width, height) = png_size(data)?;
    let mut decoder = png::Decoder::new(Cursor::new(data));
    decoder.set_transformations(
        png::Transformations::EXPAND | png::Transformations::STRIP_16 | png::Transformations::ALPHA,
    );
    let mut reader = decoder.read_info().ok()?;
    let mut buffer = vec![0; reader.output_buffer_size()?];
    let info = reader.next_frame(&mut buffer).ok()?;
    let step = match info.color_type {
        png::ColorType::Rgba => 4,
        png::ColorType::GrayscaleAlpha => 2,
        _ => return None,
    };
    let mut rgba = Vec::with_capacity(width as usize * height as usize * 4);
    for line in buffer[..info.buffer_size()].chunks_exact(info.line_size) {
        for point in line[..width as usize * step].chunks_exact(step) {
            if step == 4 {
                rgba.extend_from_slice(point);
            } else {
                rgba.extend([point[0], point[0], point[0], point[1]]);
            }
        }
    }
    Some((width, height, rgba))
}

/// 32-bit DIB, for programs that do not read PNG.
pub fn png_to_dib(data: &[u8]) -> Option<Vec<u8>> {
    let (width, height, rgba) = png_to_rgba(data)?;
    let size = rgba.len();
    let mut dib = Vec::with_capacity(HEADER + size);
    for value in [HEADER as u32, width, height] {
        dib.extend(value.to_le_bytes());
    }
    dib.extend(1u16.to_le_bytes());
    dib.extend(32u16.to_le_bytes());
    dib.extend(0u32.to_le_bytes());
    dib.extend((size as u32).to_le_bytes());
    dib.resize(HEADER, 0);
    for line in rgba.chunks_exact(width as usize * 4).rev() {
        for &[r, g, b, a] in line.as_chunks::<4>().0 {
            dib.extend([b, g, r, a]);
        }
    }
    Some(dib)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 2 × 2 32-bit DIB, rows from bottom to top.
    fn dib(alpha: u8, compression: u32) -> Vec<u8> {
        let mut dib = Vec::new();
        for value in [40u32, 2, 2] {
            dib.extend(value.to_le_bytes());
        }
        dib.extend(1u16.to_le_bytes());
        dib.extend(32u16.to_le_bytes());
        dib.extend(compression.to_le_bytes());
        dib.resize(40, 0);
        if compression == BITFIELDS {
            for mask in [0x00FF_0000u32, 0x0000_FF00, 0x0000_00FF] {
                dib.extend(mask.to_le_bytes());
            }
        }
        // Bottom: blue, blue. Top: red, green. (bytes: B, G, R, A)
        for [b, g, r] in [[255, 0, 0], [255, 0, 0], [0, 0, 255], [0, 255, 0]] {
            dib.extend([b, g, r, alpha]);
        }
        dib
    }

    /// The four pixels of the rebuilt DIB, from bottom to top.
    fn points(png: &Png) -> Vec<[u8; 4]> {
        png_to_dib(&png.data).unwrap()[40..]
            .as_chunks::<4>()
            .0
            .to_vec()
    }

    #[test]
    fn round_trip_keeps_colours_and_orientation() {
        for compression in [0, BITFIELDS] {
            let png = dib_to_png(&dib(255, compression)).unwrap();
            assert_eq!((png.width, png.height), (2, 2));
            assert_eq!(png_size(&png.data), Some((2, 2)));
            assert_eq!(
                points(&png),
                [
                    [255, 0, 0, 255],
                    [255, 0, 0, 255],
                    [0, 0, 255, 255],
                    [0, 255, 0, 255]
                ]
            );
        }
    }

    #[test]
    fn empty_alpha_becomes_opaque_and_real_alpha_is_kept() {
        assert_eq!(points(&dib_to_png(&dib(0, 0)).unwrap())[0][3], 255);
        assert_eq!(points(&dib_to_png(&dib(128, 0)).unwrap())[0][3], 128);
    }

    #[test]
    fn padding_after_the_end_is_removed() {
        let png = dib_to_png(&dib(255, 0)).unwrap().data;
        let mut padded = png.clone();
        padded.extend([0; 13]);
        assert_eq!(trim_png(&padded), Some(png.as_slice()));
        assert!(trim_png(&png[..png.len() - 4]).is_none());
    }

    #[test]
    fn raw_points_survive_a_round_trip() {
        let points = [255, 0, 0, 255, 0, 255, 0, 128];
        let png = rgba_to_png(2, 1, &points).unwrap();
        assert_eq!(png_to_rgba(&png.data), Some((2, 1, points.to_vec())));
        assert!(rgba_to_png(2, 2, &points).is_none(), "inconsistent size");
    }

    #[test]
    fn broken_input_is_refused() {
        let whole = dib(255, 0);
        assert!(dib_to_png(&whole[..whole.len() - 1]).is_none());
        assert!(dib_to_png(&[0; 10]).is_none());
        let mut huge = whole.clone();
        huge[4..8].copy_from_slice(&100_000u32.to_le_bytes());
        assert!(dib_to_png(&huge).is_none());
        assert!(png_size(b"not a png at all, really not").is_none());
        assert!(png_to_dib(b"\x89PNG\r\n\x1a\n").is_none());
    }
}
