use image::{
    ExtendedColorType,
    codecs::ico::{IcoEncoder, IcoFrame},
    imageops::FilterType,
};
use std::{fs, path::Path};

const SIZES: [u32; 9] = [16, 20, 24, 32, 40, 48, 64, 128, 256];

pub fn generate() -> Result<(), Box<dyn std::error::Error>> {
    let logo = image::open("assets/Logo.png")?;
    if logo.width() != logo.height() || logo.width() < 256 {
        return Err("Use a square logo of at least 256 pixels.".into());
    }
    let mut frames = Vec::new();
    for n in SIZES {
        let rgba = logo.resize_exact(n, n, FilterType::Lanczos3).to_rgba8();
        if n == 128 {
            rgba.save("assets/window.png")?;
        }
        frames.push(IcoFrame::as_png(&rgba, n, n, ExtendedColorType::Rgba8)?);
    }
    let mut ico = Vec::new();
    IcoEncoder::new(&mut ico).encode_images(&frames)?;
    fs::write("assets/Numera Orchestrator.ico", ico)?;
    Ok(())
}

pub fn verify(path: &Path) -> Result<(), Box<dyn std::error::Error>> {
    let ico = fs::read("assets/Numera Orchestrator.ico")?;
    let bytes = fs::read(path)?;
    if !bytes.starts_with(b"MZ") || !ico.starts_with(&[0, 0, 1, 0, SIZES.len() as u8, 0]) {
        return Err("Missing Windows binary or multi-size icon".into());
    }
    for (i, dim) in SIZES.into_iter().enumerate() {
        let offset = 6 + 16 * i;
        let frame = ico
            .get(offset..offset + 16)
            .ok_or("Invalid icon directory")?;
        let len = u32::from_le_bytes(frame[8..12].try_into()?) as usize;
        let start = u32::from_le_bytes(frame[12..16].try_into()?) as usize;
        let png = ico.get(start..start + len).ok_or("Invalid icon frame")?;
        if png.len() < 24
            || image::load_from_memory(png)?.width() != dim
            || !bytes
                .windows(8)
                .enumerate()
                .any(|(index, tag)| tag == &png[..8] && bytes[index..].starts_with(png))
        {
            return Err(format!("Missing or invalid {dim}px icon resource.").into());
        }
    }
    Ok(())
}
