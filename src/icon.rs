const LIGHT_GREEN: [u8; 4] = [188, 234, 171, 255];
const DARK_GREEN: [u8; 4] = [40, 64, 48, 255];

pub fn rgba(size: u32) -> Vec<u8> {
    let mut pixels = Vec::with_capacity((size * size * 4) as usize);
    for y in 0..size {
        for x in 0..size {
            let color = match (x * 8 / size, y * 8 / size) {
                (2 | 5, 3) | (3..=4, 5) => DARK_GREEN,
                (2..=5, 1) | (1..=6, 2..=6) => LIGHT_GREEN,
                _ => DARK_GREEN,
            };
            pixels.extend_from_slice(&color);
        }
    }
    pixels
}
