use std::env;
use std::fs;
use std::io;
use std::path::PathBuf;

#[path = "src/icon.rs"]
mod icon;

const RT_ICON: u16 = 3;
const RT_GROUP_ICON: u16 = 14;
const ICON_SIZES: [u32; 6] = [16, 32, 48, 64, 128, 256];

fn main() -> io::Result<()> {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=src/icon.rs");
    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows")
        || env::var("CARGO_CFG_TARGET_ENV").as_deref() != Ok("msvc")
    {
        return Ok(());
    }

    let path = PathBuf::from(env::var_os("OUT_DIR").expect("Cargo sets OUT_DIR"))
        .join("skin-presets-icon.res");
    fs::write(&path, icon_resources())?;
    println!("cargo:rustc-link-arg-bin=skin-presets={}", path.display());
    Ok(())
}

fn icon_resources() -> Vec<u8> {
    let mut resources = Vec::new();
    // A standalone .res starts with an empty resource header.
    append_resource(&mut resources, 0, 0, &[]);

    let mut group = Vec::new();
    append_words(&mut group, &[0, 1, ICON_SIZES.len() as u16]);
    for (index, size) in ICON_SIZES.into_iter().enumerate() {
        let id = (index + 1) as u16;
        let bitmap = icon_bitmap(size);
        append_resource(&mut resources, RT_ICON, id, &bitmap);

        // A zero dimension in the icon directory represents 256 pixels.
        group.extend_from_slice(&[size as u8, size as u8, 0, 0]);
        append_words(&mut group, &[1, 32]);
        append_dwords(&mut group, &[bitmap.len() as u32]);
        append_words(&mut group, &[id]);
    }
    append_resource(&mut resources, RT_GROUP_ICON, 1, &group);
    resources
}

fn icon_bitmap(size: u32) -> Vec<u8> {
    let mut bitmap = Vec::new();
    // BITMAPINFOHEADER stores the combined color and mask height.
    append_dwords(&mut bitmap, &[40, size, size * 2]);
    append_words(&mut bitmap, &[1, 32]);
    append_dwords(&mut bitmap, &[0; 6]);

    let rgba = icon::rgba(size);
    for row in rgba.chunks_exact(size as usize * 4).rev() {
        for pixel in row.chunks_exact(4) {
            bitmap.extend_from_slice(&[pixel[2], pixel[1], pixel[0], pixel[3]]);
        }
    }
    // The icon is opaque. Each row of the 1-bit AND mask is DWORD-aligned.
    let mask_bytes = (size.div_ceil(32) * 4 * size) as usize;
    bitmap.resize(bitmap.len() + mask_bytes, 0);
    bitmap
}

fn append_resource(output: &mut Vec<u8>, kind: u16, id: u16, data: &[u8]) {
    append_dwords(output, &[data.len() as u32, 32]);
    append_words(output, &[u16::MAX, kind, u16::MAX, id]);
    // Data version, memory flags and language, version, characteristics.
    append_dwords(output, &[0; 4]);
    output.extend_from_slice(data);
    output.resize(output.len().next_multiple_of(4), 0);
}

fn append_words(output: &mut Vec<u8>, words: &[u16]) {
    for word in words {
        output.extend_from_slice(&word.to_le_bytes());
    }
}

fn append_dwords(output: &mut Vec<u8>, words: &[u32]) {
    for word in words {
        output.extend_from_slice(&word.to_le_bytes());
    }
}
