//! Embedded application icon decoded from `assets/openrawmhub.ico`.
//!
//! Decoding the 32-bpp BMP-format `.ico` entry in pure Rust avoids pulling a
//! full image decoder crate into the daemon and UI binaries.

const ICON_BYTES: &[u8] = include_bytes!("../../../assets/openrawmhub.ico");

/// Decodes the embedded `.ico` into top-down RGBA pixels `(rgba, width, height)`.
#[must_use]
pub fn app_icon_rgba() -> Option<(Vec<u8>, u32, u32)> {
    decode_ico(ICON_BYTES)
}

/// Resizes an RGBA image to `dst_w × dst_h` using bilinear filtering.
#[must_use]
pub fn resize_rgba(src: &[u8], src_w: u32, src_h: u32, dst_w: u32, dst_h: u32) -> Vec<u8> {
    if src_w == 0 || src_h == 0 || dst_w == 0 || dst_h == 0 {
        return Vec::new();
    }
    if src_w == dst_w && src_h == dst_h {
        return src.to_vec();
    }
    let mut out = vec![0u8; (dst_w * dst_h * 4) as usize];
    for y in 0..dst_h {
        let sy = (y as f32 + 0.5) * (src_h as f32 / dst_h as f32) - 0.5;
        let y0 = (sy.floor().max(0.0) as u32).min(src_h - 1);
        let y1 = (y0 + 1).min(src_h - 1);
        let fy = (sy - y0 as f32).clamp(0.0, 1.0);
        for x in 0..dst_w {
            let sx = (x as f32 + 0.5) * (src_w as f32 / dst_w as f32) - 0.5;
            let x0 = (sx.floor().max(0.0) as u32).min(src_w - 1);
            let x1 = (x0 + 1).min(src_w - 1);
            let fx = (sx - x0 as f32).clamp(0.0, 1.0);

            let p00 = ((y0 * src_w + x0) * 4) as usize;
            let p10 = ((y0 * src_w + x1) * 4) as usize;
            let p01 = ((y1 * src_w + x0) * 4) as usize;
            let p11 = ((y1 * src_w + x1) * 4) as usize;
            let dst = ((y * dst_w + x) * 4) as usize;

            for c in 0..4 {
                let top = src[p00 + c] as f32 * (1.0 - fx) + src[p10 + c] as f32 * fx;
                let bot = src[p01 + c] as f32 * (1.0 - fx) + src[p11 + c] as f32 * fx;
                out[dst + c] = (top * (1.0 - fy) + bot * fy).round().clamp(0.0, 255.0) as u8;
            }
        }
    }
    out
}

fn decode_ico(bytes: &[u8]) -> Option<(Vec<u8>, u32, u32)> {
    if bytes.len() < 22 {
        return None;
    }
    let count = u16::from_le_bytes([bytes[4], bytes[5]]);
    if count == 0 {
        return None;
    }
    let w = if bytes[6] == 0 {
        256
    } else {
        u32::from(bytes[6])
    };
    let h = if bytes[7] == 0 {
        256
    } else {
        u32::from(bytes[7])
    };
    let size = u32::from_le_bytes([bytes[14], bytes[15], bytes[16], bytes[17]]) as usize;
    let offset = u32::from_le_bytes([bytes[18], bytes[19], bytes[20], bytes[21]]) as usize;
    let entry = bytes.get(offset..offset.checked_add(size)?)?;
    if entry.len() < 40 {
        return None;
    }
    let header_size = u32::from_le_bytes([entry[0], entry[1], entry[2], entry[3]]) as usize;
    let bpp = u16::from_le_bytes([entry[14], entry[15]]);
    if header_size < 40 || bpp != 32 {
        return None;
    }
    let pixel_bytes = (w * h * 4) as usize;
    let pixels = entry.get(header_size..header_size.checked_add(pixel_bytes)?)?;
    let mut rgba = vec![0u8; pixel_bytes];
    // BMP-in-ICO stores rows bottom-up in BGRA order.
    for row in 0..h {
        let src_row = (h - 1 - row) as usize;
        for col in 0..w as usize {
            let s = (src_row * w as usize + col) * 4;
            let d = (row as usize * w as usize + col) * 4;
            rgba[d] = pixels[s + 2];
            rgba[d + 1] = pixels[s + 1];
            rgba[d + 2] = pixels[s];
            rgba[d + 3] = pixels[s + 3];
        }
    }
    Some((rgba, w, h))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn embedded_ico_decodes_to_64x64_rgba() {
        let (rgba, w, h) = app_icon_rgba().expect("embedded ico decodes");
        assert_eq!((w, h), (64, 64));
        assert_eq!(rgba.len(), 64 * 64 * 4);
        assert!(rgba.as_chunks::<4>().0.iter().any(|px| px[3] > 0));
    }
}
