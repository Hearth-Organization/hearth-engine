//! DDS files: the standard container for compressed textures (every texture tool opens them), with all mipmaps.

use hearth_texture::Bc;

/// The four letters older formats are named by (BC7 has none: it needs the DX10 header, `dxgi`).
pub fn fourcc(bc: Bc) -> Option<&'static [u8; 4]> {
    Some(match bc {
        Bc::Bc1 | Bc::Bc1a => b"DXT1",
        Bc::Bc3 => b"DXT5",
        Bc::Bc4 => b"ATI1",
        Bc::Bc5 => b"ATI2",
        Bc::Bc7 => return None,
    })
}

/// DXGI's numbers for the formats (the DX10 header's).
pub const BC6H_UF16: u32 = 95;
pub fn dxgi(bc: Bc, srgb: bool) -> u32 {
    match (bc, srgb) {
        (Bc::Bc1 | Bc::Bc1a, false) => 71,
        (Bc::Bc1 | Bc::Bc1a, true) => 72,
        (Bc::Bc3, false) => 77,
        (Bc::Bc3, true) => 78,
        (Bc::Bc4, _) => 80,
        (Bc::Bc5, _) => 83,
        (Bc::Bc7, false) => 98,
        (Bc::Bc7, true) => 99,
    }
}

fn u32le(v: u32, out: &mut Vec<u8>) {
    out.extend_from_slice(&v.to_le_bytes());
}

/// A DDS file: the picture's full size, then each mip's compressed blocks, largest first. BC7 goes in the DX10
/// header (`write_dx10`), as linear numbers here.
pub fn write(width: u32, height: u32, bc: Bc, levels: &[Vec<u8>]) -> Vec<u8> {
    match fourcc(bc) {
        Some(f) => header(width, height, levels.len() as u32, levels.first().map(|l| l.len() as u32).unwrap_or(0), Some(f), None, levels),
        None => write_dx10(width, height, dxgi(bc, false), false, levels.len() as u32, levels),
    }
}

/// A DDS file with the DX10 header (BC6H, BC7, sRGB formats, cube maps). For a cube map, `data` is each face
/// (+X, -X, +Y, -Y, +Z, -Z) with all its `mips`, one face after another.
pub fn write_dx10(width: u32, height: u32, format: u32, cube: bool, mips: u32, data: &[Vec<u8>]) -> Vec<u8> {
    header(width, height, mips, data.first().map(|l| l.len() as u32).unwrap_or(0), None, Some((format, cube)), data)
}

fn header(width: u32, height: u32, mips: u32, first: u32, four: Option<&[u8; 4]>, dx10: Option<(u32, bool)>, data: &[Vec<u8>]) -> Vec<u8> {
    let mut out = Vec::with_capacity(148 + data.iter().map(Vec::len).sum::<usize>());
    out.extend_from_slice(b"DDS ");
    u32le(124, &mut out);
    // caps, height, width, pixel format, mipmap count, linear size
    u32le(0x1 | 0x2 | 0x4 | 0x1000 | 0x20000 | 0x80000, &mut out);
    u32le(height, &mut out);
    u32le(width, &mut out);
    u32le(first, &mut out);
    u32le(0, &mut out);
    u32le(mips, &mut out);
    for _ in 0..11 {
        u32le(0, &mut out);
    }
    // the pixel format: compressed, named by its four letters (or DX10: the header after says)
    u32le(32, &mut out);
    u32le(0x4, &mut out);
    out.extend_from_slice(four.unwrap_or(b"DX10"));
    for _ in 0..5 {
        u32le(0, &mut out);
    }
    // texture, complex, mipmaps; a cube map's six faces
    let cube = dx10.is_some_and(|(_, c)| c);
    u32le(0x1000 | 0x8 | 0x40_0000, &mut out);
    u32le(if cube { 0x200 | 0xfc00 } else { 0 }, &mut out);
    for _ in 0..3 {
        u32le(0, &mut out);
    }
    if let Some((format, cube)) = dx10 {
        u32le(format, &mut out);
        u32le(3, &mut out); // a 2D texture
        u32le(if cube { 0x4 } else { 0 }, &mut out);
        u32le(1, &mut out);
        u32le(0, &mut out);
    }
    for l in data {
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
    /// The DX10 header's format, when it has one.
    pub dxgi: Option<u32>,
    /// A cube map (six faces).
    pub cube: bool,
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
    let cube = at(112) & 0x200 != 0;
    if &fourcc == b"DX10" {
        if bytes.len() < 148 {
            return Err("the DDS file's DX10 header is cut short".into());
        }
        return Ok(Dds { width: at(16), height: at(12), fourcc, mips: at(28), dxgi: Some(at(128)), cube, data: &bytes[148..] });
    }
    Ok(Dds { width: at(16), height: at(12), fourcc, mips: at(28), dxgi: None, cube, data: &bytes[128..] })
}
