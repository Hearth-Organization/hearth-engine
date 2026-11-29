//! DDS files: the standard container for compressed textures (every texture tool opens them), with all mipmaps.

use hearth_texture::Bc;

pub fn fourcc(bc: Bc) -> &'static [u8; 4] {
    match bc {
        Bc::Bc1 | Bc::Bc1a => b"DXT1",
        Bc::Bc3 => b"DXT5",
        Bc::Bc4 => b"ATI1",
        Bc::Bc5 => b"ATI2",
    }
}

fn u32le(v: u32, out: &mut Vec<u8>) {
    out.extend_from_slice(&v.to_le_bytes());
}

/// A DDS file: the picture's full size, then each mip's compressed blocks, largest first.
pub fn write(width: u32, height: u32, bc: Bc, levels: &[Vec<u8>]) -> Vec<u8> {
    let mut out = Vec::with_capacity(128 + levels.iter().map(Vec::len).sum::<usize>());
    out.extend_from_slice(b"DDS ");
    u32le(124, &mut out);
    // caps, height, width, pixel format, mipmap count, linear size
    u32le(0x1 | 0x2 | 0x4 | 0x1000 | 0x20000 | 0x80000, &mut out);
    u32le(height, &mut out);
    u32le(width, &mut out);
    u32le(levels.first().map(|l| l.len() as u32).unwrap_or(0), &mut out);
    u32le(0, &mut out);
    u32le(levels.len() as u32, &mut out);
    for _ in 0..11 {
        u32le(0, &mut out);
    }
    // the pixel format: compressed, named by its four letters
    u32le(32, &mut out);
    u32le(0x4, &mut out);
    out.extend_from_slice(fourcc(bc));
    for _ in 0..5 {
        u32le(0, &mut out);
    }
    // texture, complex, mipmaps
    u32le(0x1000 | 0x8 | 0x40_0000, &mut out);
    for _ in 0..4 {
        u32le(0, &mut out);
    }
    for l in levels {
        out.extend_from_slice(l);
    }
    out
}

/// What a DDS file holds (read back by `read`).
pub struct Dds<'a> {
    pub width: u32,
    pub height: u32,
    pub fourcc: [u8; 4],
    pub mips: u32,
    /// Every mip's blocks, after the header.
    pub data: &'a [u8],
}

/// Reads back what `write` made.
pub fn read(bytes: &[u8]) -> Result<Dds<'_>, String> {
    if bytes.len() < 128 || &bytes[0..4] != b"DDS " {
        return Err("not a DDS file".into());
    }
    let at = |i: usize| u32::from_le_bytes(bytes[i..i + 4].try_into().unwrap());
    let mut fourcc = [0u8; 4];
    fourcc.copy_from_slice(&bytes[84..88]);
    Ok(Dds { width: at(16), height: at(12), fourcc, mips: at(28), data: &bytes[128..] })
}
