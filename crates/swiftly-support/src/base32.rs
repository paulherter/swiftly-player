//! RFC 4648 Base32 as the shop writes its keys.

/// Decodes without padding; skips dashes and whitespace, refuses non-zero trailing bits.
pub fn decode(text: &[u8]) -> Option<Vec<u8>> {
    let mut out = Vec::new();
    let (mut buffer, mut bits) = (0u32, 0u32);
    for &b in text {
        if matches!(b, b'-' | b' ' | b'\n' | b'\r' | b'\t') {
            continue;
        }
        let value = match b.to_ascii_uppercase() {
            u @ b'A'..=b'Z' => u - b'A',
            u @ b'2'..=b'7' => u - b'2' + 26,
            _ => return None,
        } as u32;
        buffer = (buffer << 5) | value;
        bits += 5;
        if bits >= 8 {
            bits -= 8;
            out.push((buffer >> bits) as u8);
        }
        buffer &= (1 << bits) - 1;
    }
    if bits >= 5 || buffer != 0 {
        return None;
    }
    Some(out)
}
