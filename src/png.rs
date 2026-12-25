use std::fs::File;
use std::io::{BufReader, BufWriter, Read, Write};
use std::path::Path;

use flate2::read::ZlibDecoder;
use flate2::write::ZlibEncoder;
use flate2::Compression;

const PNG_SIG: [u8; 8] = [137, 80, 78, 71, 13, 10, 26, 10];

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RgbaImage {
    pub width: u32,
    pub height: u32,
    pub data: Vec<u8>,
}

impl RgbaImage {
    pub fn new(width: u32, height: u32) -> Self {
        Self {
            width,
            height,
            data: vec![0; (width as usize) * (height as usize) * 4],
        }
    }

    pub fn filled(width: u32, height: u32, rgba: [u8; 4]) -> Self {
        let mut data = Vec::with_capacity((width as usize) * (height as usize) * 4);
        for _ in 0..(width as usize * height as usize) {
            data.extend_from_slice(&rgba);
        }
        Self {
            width,
            height,
            data,
        }
    }

    #[inline]
    pub fn get_pixel(&self, x: u32, y: u32) -> [u8; 4] {
        let i = ((y as usize) * (self.width as usize) + (x as usize)) * 4;
        [
            self.data[i],
            self.data[i + 1],
            self.data[i + 2],
            self.data[i + 3],
        ]
    }

    #[inline]
    pub fn set_pixel(&mut self, x: u32, y: u32, rgba: [u8; 4]) {
        if x >= self.width || y >= self.height {
            return;
        }
        let i = ((y as usize) * (self.width as usize) + (x as usize)) * 4;
        self.data[i..i + 4].copy_from_slice(&rgba);
    }

    #[inline]
    pub fn blend_pixel(&mut self, x: u32, y: u32, src: [u8; 4]) {
        if x >= self.width || y >= self.height || src[3] == 0 {
            return;
        }
        let i = ((y as usize) * (self.width as usize) + (x as usize)) * 4;
        if src[3] == 255 {
            self.data[i..i + 4].copy_from_slice(&src);
            return;
        }
        let sa = src[3] as f32 / 255.0;
        let da = self.data[i + 3] as f32 / 255.0;
        let out_a = sa + da * (1.0 - sa);
        if out_a <= 1e-6 {
            return;
        }
        for c in 0..3 {
            let sc = src[c] as f32 / 255.0;
            let dc = self.data[i + c] as f32 / 255.0;
            let oc = (sc * sa + dc * da * (1.0 - sa)) / out_a;
            self.data[i + c] = (oc.clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
        }
        self.data[i + 3] = (out_a.clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
    }
}

fn crc32(bytes: &[u8]) -> u32 {
    let mut crc: u32 = 0xFFFF_FFFF;
    for &b in bytes {
        crc ^= b as u32;
        for _ in 0..8 {
            let mask = (crc & 1).wrapping_neg();
            crc = (crc >> 1) ^ (0xEDB8_8320 & mask);
        }
    }
    !crc
}

fn write_chunk<W: Write>(w: &mut W, chunk_type: &[u8; 4], payload: &[u8]) -> Result<(), String> {
    let len = payload.len() as u32;
    w.write_all(&len.to_be_bytes()).map_err(|e| e.to_string())?;
    w.write_all(chunk_type).map_err(|e| e.to_string())?;
    w.write_all(payload).map_err(|e| e.to_string())?;
    let mut crc_buf = Vec::with_capacity(4 + payload.len());
    crc_buf.extend_from_slice(chunk_type);
    crc_buf.extend_from_slice(payload);
    let crc = crc32(&crc_buf);
    w.write_all(&crc.to_be_bytes()).map_err(|e| e.to_string())?;
    Ok(())
}

#[inline]
fn paeth_predictor(a: u8, b: u8, c: u8) -> u8 {
    let a = a as i32;
    let b = b as i32;
    let c = c as i32;
    let p = a + b - c;
    let pa = (p - a).abs();
    let pb = (p - b).abs();
    let pc = (p - c).abs();
    if pa <= pb && pa <= pc {
        a as u8
    } else if pb <= pc {
        b as u8
    } else {
        c as u8
    }
}

pub fn encode_png(img: &RgbaImage) -> Result<Vec<u8>, String> {
    let expected = (img.width as usize) * (img.height as usize) * 4;
    if img.data.len() != expected {
        return Err(format!(
            "Invalid RGBA buffer length: expected {}, got {}",
            expected,
            img.data.len()
        ));
    }
    if img.width == 0 || img.height == 0 {
        return Err("Image dimensions must be non-zero".to_string());
    }

    let stride = (img.width as usize) * 4;
    let mut raw = Vec::with_capacity((stride + 1) * (img.height as usize));
    let zero_row = vec![0u8; stride];

    for y in 0..(img.height as usize) {
        let row = &img.data[y * stride..(y + 1) * stride];
        let prev = if y == 0 {
            &zero_row[..]
        } else {
            &img.data[(y - 1) * stride..y * stride]
        };
        // Use Paeth filter (4) for compact PNG compression
        raw.push(4u8);
        for x in 0..stride {
            let left = if x >= 4 { row[x - 4] } else { 0 };
            let up = prev[x];
            let up_left = if x >= 4 { prev[x - 4] } else { 0 };
            let pred = paeth_predictor(left, up, up_left);
            raw.push(row[x].wrapping_sub(pred));
        }
    }

    let mut encoder = ZlibEncoder::new(Vec::new(), Compression::default());
    encoder.write_all(&raw).map_err(|e| e.to_string())?;
    let compressed = encoder.finish().map_err(|e| e.to_string())?;

    let mut out = Vec::with_capacity(64 + compressed.len());
    out.extend_from_slice(&PNG_SIG);

    let mut ihdr = [0u8; 13];
    ihdr[0..4].copy_from_slice(&img.width.to_be_bytes());
    ihdr[4..8].copy_from_slice(&img.height.to_be_bytes());
    ihdr[8] = 8; // bit depth
    ihdr[9] = 6; // RGBA
    ihdr[10] = 0; // deflate
    ihdr[11] = 0; // adaptive filter
    ihdr[12] = 0; // non-interlaced
    write_chunk(&mut out, b"IHDR", &ihdr)?;
    write_chunk(&mut out, b"IDAT", &compressed)?;
    write_chunk(&mut out, b"IEND", &[])?;

    Ok(out)
}

pub fn write_png_file(path: &Path, img: &RgbaImage) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent)
                .map_err(|e| format!("Failed to create directory {}: {}", parent.display(), e))?;
        }
    }
    let bytes = encode_png(img)?;
    let file = File::create(path)
        .map_err(|e| format!("Failed to create {}: {}", path.display(), e))?;
    let mut writer = BufWriter::new(file);
    writer
        .write_all(&bytes)
        .map_err(|e| format!("Failed to write {}: {}", path.display(), e))?;
    writer.flush().map_err(|e| e.to_string())?;
    Ok(())
}

pub fn decode_png(bytes: &[u8]) -> Result<RgbaImage, String> {
    if bytes.len() < 8 || bytes[0..8] != PNG_SIG {
        return Err("Not a valid PNG file (bad signature)".to_string());
    }

    let mut pos = 8usize;
    let mut width = 0u32;
    let mut height = 0u32;
    let mut color_type = 0u8;
    let mut got_ihdr = false;
    let mut idat = Vec::new();
    let mut palette: Vec<[u8; 3]> = Vec::new();
    let mut trns: Vec<u8> = Vec::new();

    while pos + 12 <= bytes.len() {
        let len = u32::from_be_bytes([bytes[pos], bytes[pos + 1], bytes[pos + 2], bytes[pos + 3]])
            as usize;
        let ctype = &bytes[pos + 4..pos + 8];
        let data_start = pos + 8;
        let data_end = data_start.checked_add(len).ok_or("PNG chunk overflow")?;
        if data_end + 4 > bytes.len() {
            return Err("Truncated PNG chunk".to_string());
        }
        let payload = &bytes[data_start..data_end];
        let expected_crc = u32::from_be_bytes([
            bytes[data_end],
            bytes[data_end + 1],
            bytes[data_end + 2],
            bytes[data_end + 3],
        ]);
        let mut crc_check = Vec::with_capacity(4 + len);
        crc_check.extend_from_slice(ctype);
        crc_check.extend_from_slice(payload);
        if crc32(&crc_check) != expected_crc {
            return Err("PNG CRC mismatch".to_string());
        }

        match ctype {
            b"IHDR" => {
                if payload.len() != 13 {
                    return Err("Invalid IHDR length".to_string());
                }
                width = u32::from_be_bytes([payload[0], payload[1], payload[2], payload[3]]);
                height = u32::from_be_bytes([payload[4], payload[5], payload[6], payload[7]]);
                let bit_depth = payload[8];
                color_type = payload[9];
                if payload[12] != 0 {
                    return Err("Interlaced PNGs are not supported".to_string());
                }
                if bit_depth != 8 {
                    return Err(format!("Unsupported PNG bit depth: {}", bit_depth));
                }
                got_ihdr = true;
            }
            b"PLTE" => {
                for chunk in payload.chunks_exact(3) {
                    palette.push([chunk[0], chunk[1], chunk[2]]);
                }
            }
            b"tRNS" => {
                trns.extend_from_slice(payload);
            }
            b"IDAT" => {
                idat.extend_from_slice(payload);
            }
            b"IEND" => break,
            _ => {}
        }

        pos = data_end + 4;
    }

    if !got_ihdr || width == 0 || height == 0 {
        return Err("Missing or invalid IHDR chunk".to_string());
    }

    let bpp: usize = match color_type {
        0 => 1, // Grayscale
        2 => 3, // RGB
        3 => 1, // Indexed
        4 => 2, // Gray + Alpha
        6 => 4, // RGBA
        _ => return Err(format!("Unsupported PNG color type: {}", color_type)),
    };

    let mut decoder = ZlibDecoder::new(&idat[..]);
    let mut raw = Vec::new();
    decoder
        .read_to_end(&mut raw)
        .map_err(|e| format!("PNG zlib decode error: {}", e))?;

    let stride = (width as usize) * bpp;
    let expected_raw = (stride + 1) * (height as usize);
    if raw.len() < expected_raw {
        return Err(format!(
            "Incomplete PNG scanline data: expected {}, got {}",
            expected_raw,
            raw.len()
        ));
    }

    let mut recon = vec![0u8; stride * (height as usize)];
    for y in 0..(height as usize) {
        let filter = raw[y * (stride + 1)];
        let src_row = &raw[y * (stride + 1) + 1..(y + 1) * (stride + 1)];
        let row_start = y * stride;
        for x in 0..stride {
            let raw_b = src_row[x];
            let left = if x >= bpp {
                recon[row_start + x - bpp]
            } else {
                0
            };
            let up = if y > 0 {
                recon[(y - 1) * stride + x]
            } else {
                0
            };
            let up_left = if y > 0 && x >= bpp {
                recon[(y - 1) * stride + x - bpp]
            } else {
                0
            };
            let val = match filter {
                0 => raw_b,
                1 => raw_b.wrapping_add(left),
                2 => raw_b.wrapping_add(up),
                3 => raw_b.wrapping_add((((left as u16) + (up as u16)) / 2) as u8),
                4 => raw_b.wrapping_add(paeth_predictor(left, up, up_left)),
                f => return Err(format!("Invalid PNG filter type: {}", f)),
            };
            recon[row_start + x] = val;
        }
    }

    let mut rgba = vec![0u8; (width as usize) * (height as usize) * 4];
    let npix = (width as usize) * (height as usize);
    match color_type {
        6 => rgba.copy_from_slice(&recon),
        2 => {
            for i in 0..npix {
                rgba[i * 4] = recon[i * 3];
                rgba[i * 4 + 1] = recon[i * 3 + 1];
                rgba[i * 4 + 2] = recon[i * 3 + 2];
                rgba[i * 4 + 3] = 255;
            }
        }
        0 => {
            for i in 0..npix {
                let g = recon[i];
                rgba[i * 4] = g;
                rgba[i * 4 + 1] = g;
                rgba[i * 4 + 2] = g;
                rgba[i * 4 + 3] = 255;
            }
        }
        4 => {
            for i in 0..npix {
                let g = recon[i * 2];
                let a = recon[i * 2 + 1];
                rgba[i * 4] = g;
                rgba[i * 4 + 1] = g;
                rgba[i * 4 + 2] = g;
                rgba[i * 4 + 3] = a;
            }
        }
        3 => {
            for i in 0..npix {
                let idx = recon[i] as usize;
                let rgb = palette.get(idx).copied().unwrap_or([0, 0, 0]);
                let a = trns.get(idx).copied().unwrap_or(255);
                rgba[i * 4] = rgb[0];
                rgba[i * 4 + 1] = rgb[1];
                rgba[i * 4 + 2] = rgb[2];
                rgba[i * 4 + 3] = a;
            }
        }
        _ => unreachable!(),
    }

    Ok(RgbaImage {
        width,
        height,
        data: rgba,
    })
}

pub fn read_png_file(path: &Path) -> Result<RgbaImage, String> {
    let file = File::open(path).map_err(|e| format!("Failed to open {}: {}", path.display(), e))?;
    let mut reader = BufReader::new(file);
    let mut bytes = Vec::new();
    reader
        .read_to_end(&mut bytes)
        .map_err(|e| format!("Failed to read {}: {}", path.display(), e))?;
    decode_png(&bytes)
}
