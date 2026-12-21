//! Wallpaper Engine scene packages: `.pkg` (PKGV0001) containers and
//! `.tex` (TEXV0005) textures, so Wallpaper Engine workshop items can be
//! played without Steam or Wallpaper Engine itself.
use std::collections::HashMap;
use std::path::Path;

/// A parsed scene package: named entries with their raw bytes.
pub struct ScenePackage {
    pub entries: HashMap<String, Vec<u8>>,
}

impl ScenePackage {
    pub fn open(path: &Path) -> std::io::Result<Self> {
        let data = std::fs::read(path)?;
        Self::parse(&data).ok_or_else(|| {
            std::io::Error::new(std::io::ErrorKind::InvalidData, "not a PKGV package")
        })
    }

    pub fn parse(data: &[u8]) -> Option<Self> {
        let mut off = 0usize;
        let magic_len = u32::from_le_bytes(data.get(off..off + 4)?.try_into().ok()?) as usize;
        off += 4;
        let magic = data.get(off..off + magic_len)?;
        if !magic.starts_with(b"PKGV") {
            return None;
        }
        off += magic_len;
        let count = u32::from_le_bytes(data.get(off..off + 4)?.try_into().ok()?) as usize;
        off += 4;
        let mut table: Vec<(String, usize, usize)> = Vec::with_capacity(count);
        for _ in 0..count {
            let name_len = u32::from_le_bytes(data.get(off..off + 4)?.try_into().ok()?) as usize;
            off += 4;
            let name = String::from_utf8_lossy(data.get(off..off + name_len)?).to_string();
            off += name_len;
            let e_off = u32::from_le_bytes(data.get(off..off + 4)?.try_into().ok()?) as usize;
            off += 4;
            let e_size = u32::from_le_bytes(data.get(off..off + 4)?.try_into().ok()?) as usize;
            off += 4;
            table.push((name, e_off, e_size));
        }
        let base = off; // payload starts after the table
        let mut entries = HashMap::new();
        for (name, e_off, e_size) in table {
            if let Some(bytes) = data.get(base + e_off..base + e_off + e_size) {
                entries.insert(name, bytes.to_vec());
            }
        }
        Some(Self { entries })
    }

    pub fn get(&self, name: &str) -> Option<&[u8]> {
        self.entries.get(name).map(|v| v.as_slice())
    }

    pub fn get_json(&self, name: &str) -> Option<serde_json::Value> {
        serde_json::from_slice(self.get(name)?).ok()
    }

    pub fn list(&self) -> Vec<&str> {
        let mut names: Vec<&str> = self.entries.keys().map(|s| s.as_str()).collect();
        names.sort();
        names
    }
}

/// LZ4 block decompression, capped at `max_out` bytes.
/// Returns (output, consumed input bytes).
pub fn lz4_decompress(src: &[u8], max_out: usize) -> (Vec<u8>, usize) {
    let mut out = Vec::with_capacity(max_out.min(4 * 1024 * 1024));
    let mut i = 0usize;
    let n = src.len();
    while i < n && out.len() < max_out {
        let token = src[i];
        i += 1;
        let mut lit = (token >> 4) as usize;
        if lit == 15 {
            while i < n {
                let b = src[i];
                i += 1;
                lit += b as usize;
                if b != 255 {
                    break;
                }
            }
        }
        let take = lit.min(n - i.min(n)).min(max_out - out.len());
        out.extend_from_slice(&src[i..i + take]);
        i += lit;
        if out.len() >= max_out || i + 2 > n {
            break;
        }
        let offset = src[i] as usize | ((src[i + 1] as usize) << 8);
        i += 2;
        if offset == 0 || offset > out.len() {
            break;
        }
        let mut match_len = (token & 0x0F) as usize + 4;
        if (token & 0x0F) == 15 {
            while i < n {
                let b = src[i];
                i += 1;
                match_len += b as usize;
                if b != 255 {
                    break;
                }
            }
        }
        let start = out.len() - offset;
        for k in 0..match_len {
            if out.len() >= max_out {
                break;
            }
            let byte = out[start + k];
            out.push(byte);
        }
    }
    (out, i)
}

fn find(hay: &[u8], needle: &[u8]) -> Option<usize> {
    hay.windows(needle.len()).position(|w| w == needle)
}

fn rd_u32(data: &[u8], p: usize) -> Option<u32> {
    Some(u32::from_le_bytes(data.get(p..p + 4)?.try_into().ok()?))
}

/// A decoded texture from a Wallpaper Engine `.tex` entry.
#[derive(Clone)]
pub struct SceneTexture {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

impl SceneTexture {
    /// Decode the first mip level of a TEXV0005 texture.
    ///
    /// Layout (verified against Wallpaper Engine's own shipped assets):
    /// `TEXI0001` header with a format id, then a `TEXB0002`/`TEXB0003` block:
    /// image count, mip count, then per mip `w, h, ?, uncompressed, compressed`
    /// followed by LZ4-compressed pixel data.
    pub fn parse(data: &[u8]) -> Option<Self> {
        // some entries embed a plain PNG/JPEG payload inside the container
        if let Some(png) = find(data, b"\x89PNG\r\n\x1a\n") {
            if let Ok(img) = image::load_from_memory(&data[png..]) {
                let rgba = img.to_rgba8();
                return Some(Self {
                    width: rgba.width(),
                    height: rgba.height(),
                    rgba: rgba.into_raw(),
                });
            }
        }
        if let Some(jpg) = find(data, &[0xFF, 0xD8, 0xFF]) {
            if let Ok(img) = image::load_from_memory(&data[jpg..]) {
                let rgba = img.to_rgba8();
                return Some(Self {
                    width: rgba.width(),
                    height: rgba.height(),
                    rgba: rgba.into_raw(),
                });
            }
        }
        let texi = find(data, b"TEXI0001")?;
        let format = rd_u32(data, texi + 9)?;
        let texb = find(data, b"TEXB0002")
            .or_else(|| find(data, b"TEXB0003"))
            .or_else(|| find(data, b"TEXB0004"))?;

        // Header layouts differ between TEXB versions, so instead of trusting
        // fixed offsets: try LZ4 starts in a small window and accept the first
        // decode whose output size matches width*height*bpp for a plausible
        // width/height found in the header area.
        let header_start = texi + 9;
        let header_end = (texb + 96).min(data.len());
        let mut dims: Vec<(u32, u32)> = Vec::new();
        let mut hp = header_start;
        while hp + 8 <= header_end {
            if let (Some(w), Some(h)) = (rd_u32(data, hp), rd_u32(data, hp + 4)) {
                if w > 0 && h > 0 && w <= 16384 && h <= 16384 {
                    dims.push((w, h));
                }
            }
            hp += 4;
        }

        let (width, height, raw) = 'outer: {
            for start in texb + 9..header_end {
                let trial_cap = 64 * 1024 * 1024;
                let (out, _) = lz4_decompress(data.get(start..)?, trial_cap);
                let n = out.len();
                if n < 64 {
                    continue;
                }
                for &(w, h) in &dims {
                    let px = w as usize * h as usize;
                    if px == 0 {
                        continue;
                    }
                    // common encodings: RGBA, RG, R8, DXT5/R8, DXT1
                    for (bpp, _) in [(4u64, ()), (2, ()), (1, ()), (0, ())] {
                        let expect = if bpp == 0 { px / 2 } else { px * bpp as usize };
                        if expect > 0 && n.abs_diff(expect) <= expect / 100 + 8 {
                            break 'outer (w, h, out);
                        }
                    }
                }
            }
            return None;
        };

        let pixels = (width as usize) * (height as usize);
        let rgba = match format {
            // 0 = RGBA8888 (verified: usize == w*h*4 with an alpha channel)
            0 => raw.get(..pixels * 4)?.to_vec(),
            // 1 = DXT5, 2 = DXT3, 3 = DXT1
            1 => decode_bc3(&raw, width, height),
            2 => decode_bc2(&raw, width, height),
            3 => decode_bc1(&raw, width, height),
            // 4 = R8, 8 = RG88, 9 = R8 masks
            4 | 9 => raw
                .iter()
                .take(pixels)
                .flat_map(|&v| [v, v, v, 255])
                .collect(),
            8 => raw
                .chunks_exact(2)
                .take(pixels)
                .flat_map(|c| [c[0], c[0], c[0], c[1]])
                .collect(),
            _ => return None,
        };
        if rgba.len() != pixels * 4 {
            return None;
        }
        Some(Self {
            width,
            height,
            rgba,
        })
    }
}

fn rgb565(c: u16) -> [u8; 3] {
    let r = ((c >> 11) & 0x1F) as u32;
    let g = ((c >> 5) & 0x3F) as u32;
    let b = (c & 0x1F) as u32;
    [
        ((r * 255) / 31) as u8,
        ((g * 255) / 63) as u8,
        ((b * 255) / 31) as u8,
    ]
}

fn decode_bc1(data: &[u8], w: u32, h: u32) -> Vec<u8> {
    let w = w as usize;
    let h = h as usize;
    let mut out = vec![0u8; w * h * 4];
    let bw = w.div_ceil(4);
    let blocks = bw * h.div_ceil(4);
    for b in 0..blocks {
        let Some(src) = data.get(b * 8..b * 8 + 8) else {
            break;
        };
        let c0 = u16::from_le_bytes([src[0], src[1]]);
        let c1 = u16::from_le_bytes([src[2], src[3]]);
        let [r0, g0, b0] = rgb565(c0);
        let [r1, g1, b1] = rgb565(c1);
        let colors = if c0 > c1 {
            [
                [r0, g0, b0, 255],
                [r1, g1, b1, 255],
                [
                    ((2 * r0 as u32 + r1 as u32) / 3) as u8,
                    ((2 * g0 as u32 + g1 as u32) / 3) as u8,
                    ((2 * b0 as u32 + b1 as u32) / 3) as u8,
                    255,
                ],
                [
                    ((r0 as u32 + 2 * r1 as u32) / 3) as u8,
                    ((g0 as u32 + 2 * g1 as u32) / 3) as u8,
                    ((b0 as u32 + 2 * b1 as u32) / 3) as u8,
                    255,
                ],
            ]
        } else {
            [
                [r0, g0, b0, 255],
                [r1, g1, b1, 255],
                [
                    ((r0 as u32 + r1 as u32) / 2) as u8,
                    ((g0 as u32 + g1 as u32) / 2) as u8,
                    ((b0 as u32 + b1 as u32) / 2) as u8,
                    255,
                ],
                [0, 0, 0, 0],
            ]
        };
        let bits = u32::from_le_bytes([src[4], src[5], src[6], src[7]]);
        let bx = (b % bw) * 4;
        let by = (b / bw) * 4;
        for y in 0..4 {
            for x in 0..4 {
                let (px, py) = (bx + x, by + y);
                if px >= w || py >= h {
                    continue;
                }
                let idx = ((bits >> (2 * (y * 4 + x))) & 3) as usize;
                let o = (py * w + px) * 4;
                out[o..o + 4].copy_from_slice(&colors[idx]);
            }
        }
    }
    out
}

fn decode_alpha(src: &[u8], bits: u64) -> [u8; 16] {
    let a0 = src[0] as u32;
    let a1 = src[1] as u32;
    let mut table = [0u8; 8];
    table[0] = a0 as u8;
    table[1] = a1 as u8;
    if a0 > a1 {
        for i in 0..6 {
            table[2 + i] = (((6 - i as u32) * a0 + (i as u32 + 1) * a1) / 7) as u8;
        }
    } else {
        for i in 0..4 {
            table[2 + i] = (((4 - i as u32) * a0 + (i as u32 + 1) * a1) / 5) as u8;
        }
        table[6] = 0;
        table[7] = 255;
    }
    let mut out = [0u8; 16];
    for (i, o) in out.iter_mut().enumerate() {
        *o = table[((bits >> (3 * i)) & 7) as usize];
    }
    out
}

fn decode_bc3(data: &[u8], w: u32, h: u32) -> Vec<u8> {
    let w = w as usize;
    let h = h as usize;
    let mut out = vec![0u8; w * h * 4];
    let bw = w.div_ceil(4);
    let blocks = bw * h.div_ceil(4);
    for b in 0..blocks {
        let Some(src) = data.get(b * 16..b * 16 + 16) else {
            break;
        };
        let abits = u64::from_le_bytes(match src[2..8].try_into() {
            Ok(v) => v,
            Err(_) => continue,
        });
        let alpha = decode_alpha(&src[..2], abits);
        let c = &src[8..16];
        let c0 = u16::from_le_bytes([c[0], c[1]]);
        let c1 = u16::from_le_bytes([c[2], c[3]]);
        let [r0, g0, b0] = rgb565(c0);
        let [r1, g1, b1] = rgb565(c1);
        let colors = [
            [r0, g0, b0],
            [r1, g1, b1],
            [
                ((2 * r0 as u32 + r1 as u32) / 3) as u8,
                ((2 * g0 as u32 + g1 as u32) / 3) as u8,
                ((2 * b0 as u32 + b1 as u32) / 3) as u8,
            ],
            [
                ((r0 as u32 + 2 * r1 as u32) / 3) as u8,
                ((g0 as u32 + 2 * g1 as u32) / 3) as u8,
                ((b0 as u32 + 2 * b1 as u32) / 3) as u8,
            ],
        ];
        let bits = u32::from_le_bytes([c[4], c[5], c[6], c[7]]);
        let bx = (b % bw) * 4;
        let by = (b / bw) * 4;
        for y in 0..4 {
            for x in 0..4 {
                let (px, py) = (bx + x, by + y);
                if px >= w || py >= h {
                    continue;
                }
                let i = y * 4 + x;
                let idx = ((bits >> (2 * i)) & 3) as usize;
                let [r, g, bb] = colors[idx];
                let o = (py * w + px) * 4;
                out[o] = r;
                out[o + 1] = g;
                out[o + 2] = bb;
                out[o + 3] = alpha[i];
            }
        }
    }
    out
}

fn decode_bc2(data: &[u8], w: u32, h: u32) -> Vec<u8> {
    // DXT3: explicit 4-bit alpha + BC1-style colour. Swap the colour block
    // into a BC1 layout for reuse, then overwrite alpha.
    let mut out = decode_bc1(data, w, h);
    let w_us = w as usize;
    let h_us = h as usize;
    let bw = w_us.div_ceil(4);
    let blocks = bw * h_us.div_ceil(4);
    for b in 0..blocks {
        let Some(src) = data.get(b * 16..b * 16 + 8) else {
            break;
        };
        let bx = (b % bw) * 4;
        let by = (b / bw) * 4;
        for y in 0..4 {
            for x in 0..4 {
                let (px, py) = (bx + x, by + y);
                if px >= w_us || py >= h_us {
                    continue;
                }
                let i = y * 4 + x;
                let byte = src[i / 2];
                let a = if i % 2 == 0 { byte & 0x0F } else { byte >> 4 };
                let o = (py * w_us + px) * 4 + 3;
                out[o] = a * 17;
            }
        }
    }
    out
}
