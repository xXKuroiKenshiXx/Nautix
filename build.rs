#[path = "src/logo.rs"]
#[allow(dead_code)]
mod logo;

use std::io::Write;

/// Writes a multi-size .ico using 32-bit BMP (DIB) entries.
fn write_ico(path: &std::path::Path) -> std::io::Result<()> {
    let sizes = [256usize, 64, 48, 32, 16];
    let mut images = Vec::new();
    for &n in &sizes {
        let rgba = logo::logo_rgba(n);
        let mut dib = Vec::new();
        // BITMAPINFOHEADER (height doubled for XOR+AND masks)
        dib.extend(&40u32.to_le_bytes());
        dib.extend(&(n as i32).to_le_bytes());
        dib.extend(&((n * 2) as i32).to_le_bytes());
        dib.extend(&1u16.to_le_bytes());
        dib.extend(&32u16.to_le_bytes());
        dib.extend(&[0u8; 24]);
        for y in (0..n).rev() {
            for x in 0..n {
                let i = (y * n + x) * 4;
                dib.extend(&[rgba[i + 2], rgba[i + 1], rgba[i], rgba[i + 3]]);
            }
        }
        let mask_row = n.div_ceil(32) * 4;
        dib.extend(vec![0u8; mask_row * n]);
        images.push((n, dib));
    }
    let mut f = std::fs::File::create(path)?;
    f.write_all(&[0, 0, 1, 0])?;
    f.write_all(&(images.len() as u16).to_le_bytes())?;
    let mut offset = 6 + 16 * images.len() as u32;
    for (n, dib) in &images {
        let b = if *n >= 256 { 0 } else { *n as u8 };
        f.write_all(&[b, b, 0, 0])?;
        f.write_all(&1u16.to_le_bytes())?;
        f.write_all(&32u16.to_le_bytes())?;
        f.write_all(&(dib.len() as u32).to_le_bytes())?;
        f.write_all(&offset.to_le_bytes())?;
        offset += dib.len() as u32;
    }
    for (_, dib) in &images {
        f.write_all(dib)?;
    }
    Ok(())
}

fn main() {
    println!("cargo:rerun-if-changed=src/logo.rs");
    println!("cargo:rerun-if-changed=build.rs");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let out = std::path::PathBuf::from(std::env::var("OUT_DIR").unwrap()).join("nautix.ico");
    if write_ico(&out).is_err() {
        return;
    }
    let mut res = winresource::WindowsResource::new();
    res.set_icon(out.to_str().unwrap());
    res.set("FileDescription", "Nautix");
    res.set("ProductName", "Nautix");
    if let Err(e) = res.compile() {
        println!("cargo:warning=could not embed icon: {e}");
    }
}
