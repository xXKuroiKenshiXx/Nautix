//! Procedural application logo, shared by the window icon, the About dialog and build.rs (exe icon).
//! Pure std so it can be included from the build script.

fn rrect(u: f32, v: f32, x0: f32, y0: f32, x1: f32, y1: f32, r: f32) -> bool {
    if u < x0 || u > x1 || v < y0 || v > y1 {
        return false;
    }
    let cx = u.clamp(x0 + r, x1 - r);
    let cy = v.clamp(y0 + r, y1 - r);
    (u - cx).powi(2) + (v - cy).powi(2) <= r * r
}

fn squircle(u: f32, v: f32) -> bool {
    let s = 0.86;
    let x = ((u - 0.5) * 2.0 / s).abs();
    let y = ((v - 0.5) * 2.0 / s).abs();
    x.powi(5) + y.powi(5) <= 1.0
}

fn lerp(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t]
}

/// One sample of the logo: Some(rgb) or None (transparent).
fn sample(u: f32, v: f32) -> Option<[f32; 3]> {
    if !squircle(u, v) {
        return None;
    }
    // Background: sky-to-azure gradient.
    let mut c = lerp([94.0, 205.0, 255.0], [10.0, 110.0, 245.0], ((v - 0.07) / 0.86).clamp(0.0, 1.0));
    // Folder back + tab
    let back = [205.0, 232.0, 255.0];
    if rrect(u, v, 0.23, 0.29, 0.47, 0.40, 0.035) || rrect(u, v, 0.23, 0.34, 0.77, 0.70, 0.05) {
        c = back;
    }
    // Front plate
    if rrect(u, v, 0.21, 0.43, 0.79, 0.73, 0.05) {
        c = lerp([255.0, 255.0, 255.0], [228.0, 242.0, 255.0], ((v - 0.43) / 0.30).clamp(0.0, 1.0));
        // Spiral-ish shell mark: two concentric arcs.
        let (dx, dy) = (u - 0.5, v - 0.585);
        let d = (dx * dx + dy * dy).sqrt();
        let ang = dy.atan2(dx);
        let ring = |r: f32| (d - r).abs() < 0.016;
        if (ring(0.085) && ang > -2.6) || (ring(0.045) && ang < 1.2 && ang > -2.0) {
            c = [40.0, 140.0, 245.0];
        }
    }
    Some(c)
}

/// RGBA8 pixels of the logo at `n`x`n`, 4x4 supersampled.
pub fn logo_rgba(n: usize) -> Vec<u8> {
    let mut out = vec![0u8; n * n * 4];
    const SS: usize = 4;
    for y in 0..n {
        for x in 0..n {
            let mut acc = [0.0f32; 3];
            let mut hits = 0.0;
            for sy in 0..SS {
                for sx in 0..SS {
                    let u = (x as f32 + (sx as f32 + 0.5) / SS as f32) / n as f32;
                    let v = (y as f32 + (sy as f32 + 0.5) / SS as f32) / n as f32;
                    if let Some(c) = sample(u, v) {
                        acc[0] += c[0];
                        acc[1] += c[1];
                        acc[2] += c[2];
                        hits += 1.0;
                    }
                }
            }
            if hits > 0.0 {
                let i = (y * n + x) * 4;
                out[i] = (acc[0] / hits) as u8;
                out[i + 1] = (acc[1] / hits) as u8;
                out[i + 2] = (acc[2] / hits) as u8;
                out[i + 3] = (hits / (SS * SS) as f32 * 255.0) as u8;
            }
        }
    }
    out
}
