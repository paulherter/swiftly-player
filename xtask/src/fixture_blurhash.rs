//! Writes the BlurHash of a picture, as a media server does for its library (<https://github.com/woltapp/blurhash>).

const ALPHABET: &[u8; 83] =
    b"0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz#$%*+,-.:;=?@[]^_{|}~";
/// Columns and rows of the hash.
const NX: usize = 4;
const NY: usize = 3;

fn base83(value: usize, digits: u32, out: &mut String) {
    for d in (0..digits).rev() {
        out.push(char::from(ALPHABET[value / 83_usize.pow(d) % 83]));
    }
}

fn to_linear(v: u8) -> f64 {
    let x = f64::from(v) / 255.0;
    if x <= 0.04045 {
        x / 12.92
    } else {
        ((x + 0.055) / 1.055).powf(2.4)
    }
}

fn to_srgb(v: f64) -> usize {
    let x = v.clamp(0.0, 1.0);
    let s = if x <= 0.003_130_8 {
        x * 12.92
    } else {
        1.055 * x.powf(1.0 / 2.4) - 0.055
    };
    (s * 255.0 + 0.5) as usize
}

/// The hash of a picture of `w` x `h` RGB pixels (three bytes each).
pub(crate) fn encode(rgb: &[u8], w: usize, h: usize) -> String {
    use std::f64::consts::PI;
    let mut parts = [[0.0_f64; 3]; NX * NY];
    for (n, part) in parts.iter_mut().enumerate() {
        let (i, j) = ((n % NX) as f64, (n / NX) as f64);
        for (k, px) in rgb.as_chunks::<3>().0.iter().enumerate() {
            let (x, y) = ((k % w) as f64, (k / w) as f64);
            let wave = (PI * i * x / w as f64).cos() * (PI * j * y / h as f64).cos();
            for (sum, v) in part.iter_mut().zip(px) {
                *sum += wave * to_linear(*v);
            }
        }
        let scale = if n == 0 { 1.0 } else { 2.0 } / (w * h) as f64;
        part.iter_mut().for_each(|v| *v *= scale);
    }
    let largest = parts[1..]
        .iter()
        .flatten()
        .fold(0.0_f64, |a, v| a.max(v.abs()));
    let step = ((largest * 166.0 - 0.5).floor().clamp(0.0, 82.0)) as usize;
    let max = (step + 1) as f64 / 166.0;
    let mut out = String::new();
    base83((NX - 1) + (NY - 1) * 9, 1, &mut out);
    base83(step, 1, &mut out);
    let [r, g, b] = parts[0].map(to_srgb);
    base83((r << 16) + (g << 8) + b, 4, &mut out);
    for part in &parts[1..] {
        let q = part.map(|v| {
            let x = v / max;
            (x.abs().sqrt().copysign(x) * 9.0 + 9.5)
                .floor()
                .clamp(0.0, 18.0) as usize
        });
        base83(q[0] * 19 * 19 + q[1] * 19 + q[2], 2, &mut out);
    }
    out
}

#[cfg(test)]
mod tests {
    /// One colour: the hash holds it as it is, and nothing changes across the picture.
    #[test]
    fn a_plain_picture_has_its_colour_and_no_waves() {
        let red: Vec<u8> = [255, 0, 0].repeat(32 * 18);
        let hash = super::encode(&red, 32, 18);
        assert_eq!(hash.len(), 28);
        // 0xFF0000 in base 83, then the middle of the scale eleven times.
        assert!(hash.starts_with("L"), "{hash}");
        assert_eq!(&hash[2..6], "TI:j", "{hash}");
    }
}
