//! A fully transparent icon file, used in place of the shortcut arrow and the UAC shield overlays. Also a test target (std only).

/// A 32x32, 32-bit .ico with every pixel transparent.
pub(crate) fn blank_ico() -> Vec<u8> {
    const SIDE: usize = 32;
    let pixels = SIDE * SIDE * 4;
    let mask = SIDE * 4; // 1 bit per pixel, rows padded to 4 bytes
    let image = 40 + pixels + mask;
    let mut b = Vec::with_capacity(22 + image);
    b.extend([0, 0, 1, 0, 1, 0]); // ICONDIR: reserved, type = icon, one image
    b.extend([SIDE as u8, SIDE as u8, 0, 0]); // width, height, no palette, reserved
    b.extend(1u16.to_le_bytes()); // planes
    b.extend(32u16.to_le_bytes()); // bits per pixel
    b.extend((image as u32).to_le_bytes());
    b.extend(22u32.to_le_bytes()); // the image follows the 6 + 16 byte headers
    b.extend(40u32.to_le_bytes()); // BITMAPINFOHEADER
    b.extend((SIDE as i32).to_le_bytes());
    b.extend((SIDE as i32 * 2).to_le_bytes()); // XOR bitmap and AND mask are stacked
    b.extend(1u16.to_le_bytes());
    b.extend(32u16.to_le_bytes());
    b.extend([0; 24]); // no compression, sizes, resolution and palette
    b.resize(22 + image, 0);
    b
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn header_matches_the_image_size() {
        let b = blank_ico();
        assert_eq!(&b[..6], &[0, 0, 1, 0, 1, 0]);
        let size = u32::from_le_bytes(b[14..18].try_into().unwrap()) as usize;
        let offset = u32::from_le_bytes(b[18..22].try_into().unwrap()) as usize;
        assert_eq!(offset + size, b.len());
        assert_eq!(u32::from_le_bytes(b[22..26].try_into().unwrap()), 40);
    }
    #[test]
    fn every_pixel_is_transparent() {
        assert!(blank_ico()[62..].iter().all(|&x| x == 0));
    }
}
