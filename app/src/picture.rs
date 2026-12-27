//! Cropping photos and converting them to the display's image format.
use crate::model::Profile;
use image::{DynamicImage, ImageDecoder, ImageReader};
use std::collections::HashSet;
use std::io::Cursor;

/// Size and color type of the connected display.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Format { pub w: usize, pub h: usize, pub mono: bool }

impl Default for Format { fn default() -> Self { Format { w: 240, h: 135, mono: false } } }

/// RGBA, 8 bits per channel.
pub struct Image { pub w: usize, pub h: usize, pub px: Vec<u8> }

impl Image {
    fn from_dynamic(img: DynamicImage) -> Self {
        let img = if img.width().max(img.height()) > 1600 { img.resize(1600, 1600, image::imageops::FilterType::Triangle) } else { img };
        let img = img.into_rgba8();
        Image { w: img.width() as usize, h: img.height() as usize, px: img.into_raw() }
    }

    /// Rotate 90° clockwise.
    pub fn rotated(&self) -> Self {
        let mut px = Vec::with_capacity(self.px.len());
        for y in 0..self.w { for x in 0..self.h {
            let at = ((self.h - 1 - x) * self.w + y) * 4;
            px.extend_from_slice(&self.px[at..at + 4]);
        } }
        Image { w: self.h, h: self.w, px }
    }
}

pub fn decode(data: &[u8]) -> Option<Image> {
    let native = || -> image::ImageResult<DynamicImage> {
        let mut decoder = ImageReader::new(Cursor::new(data)).with_guessed_format()?.into_decoder()?;
        let turn = decoder.orientation()?;
        let mut img = DynamicImage::from_decoder(decoder)?;
        img.apply_orientation(turn);
        Ok(img)
    };
    native().ok().or_else(|| wic::decode(data)).filter(|i| i.width() > 0 && i.height() > 0).map(Image::from_dynamic)
}

/// Windows opens formats like HEIC and AVIF if the right codec is installed.
mod wic {
    use image::{DynamicImage, RgbaImage};
    use windows::core::{w, Result};
    use windows::Win32::Graphics::Imaging::*;
    use windows::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED};

    pub fn decode(data: &[u8]) -> Option<DynamicImage> { unsafe { load(data) }.ok().flatten() }

    unsafe fn load(data: &[u8]) -> Result<Option<DynamicImage>> {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED); // an error means: already initialized
        let factory: IWICImagingFactory = CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?;
        let stream = factory.CreateStream()?;
        stream.InitializeFromMemory(data)?;
        let frame = factory.CreateDecoderFromStream(&stream, std::ptr::null(), WICDecodeMetadataCacheOnDemand)?.GetFrame(0)?;
        let convert = factory.CreateFormatConverter()?;
        convert.Initialize(&frame, &GUID_WICPixelFormat32bppRGBA, WICBitmapDitherTypeNone, None, 0.0, WICBitmapPaletteTypeCustom)?;
        let (mut w, mut h) = (0, 0);
        convert.GetSize(&mut w, &mut h)?;
        let mut px = vec![0u8; w as usize * h as usize * 4];
        convert.CopyPixels(std::ptr::null(), w * 4, &mut px)?;
        let turn = frame.GetMetadataQueryReader().ok().and_then(|m| {
            let mut v = Default::default();
            m.GetMetadataByName(w!("System.Photo.Orientation"), &mut v).ok()?;
            u16::try_from(&v).ok()
        });
        let img = RgbaImage::from_raw(w, h, px).map(DynamicImage::ImageRgba8);
        Ok(img.map(|i| match turn { Some(6) => i.rotate90(), Some(3) => i.rotate180(), Some(8) => i.rotate270(), _ => i }))
    }
}

/// A small, strongly blurred copy that fills w × h, as the background behind the image.
pub fn backdrop(img: &Image, w: usize, h: usize) -> Image {
    // Black bars around the image must not darken the background.
    let lit = |x: usize, y: usize| { let at = (y * img.w + x) * 4; img.px[at + 3] > 24 && img.px[at..at + 3].iter().any(|c| *c > 12) };
    let rows: Vec<usize> = (0..img.h).filter(|y| (0..img.w).any(|x| lit(x, *y))).collect();
    let cols: Vec<usize> = (0..img.w).filter(|x| (0..img.h).any(|y| lit(*x, y))).collect();
    let span = |v: &[usize], all: usize| match v { [] => (0.0, all as f32), _ => (v[0] as f32, (v[v.len() - 1] + 1 - v[0]) as f32) };
    let ((x0, iw), (y0, ih)) = (span(&cols, img.w), span(&rows, img.h));
    let step = (iw / w as f32).min(ih / h as f32); // fill the area, cut off the rest
    let (x0, y0) = (x0 + (iw - step * w as f32) / 2.0, y0 + (ih - step * h as f32) / 2.0);
    const N: usize = 6; // samples per pixel and direction
    let small = image::RgbaImage::from_fn(w as u32, h as u32, |x, y| {
        let mut sum = [0f32; 3];
        for i in 0..N * N {
            let at = |start: f32, k: u32, part: usize, max: usize| ((start + (k as f32 + (part as f32 + 0.5) / N as f32) * step) as usize).min(max - 1);
            let p = (at(y0, y, i / N, img.h) * img.w + at(x0, x, i % N, img.w)) * 4;
            for k in 0..3 { sum[k] += img.px[p + k] as f32 * img.px[p + 3] as f32 / 255.0; }
        }
        let [r, g, b] = sum.map(|v| (v / (N * N) as f32 * 0.85) as u8); // a little darker, so the image stands out
        image::Rgba([r, g, b, 255])
    });
    Image { w, h, px: image::imageops::blur(&small, w as f32 / 16.0).into_raw() }
}

pub fn cover_scale(f: Format, s: &Image) -> f64 { (f.w as f64 / s.w as f64).max(f.h as f64 / s.h as f64) }
pub fn fit_zoom(f: Format, s: &Image) -> f64 { (f.w as f64 / s.w as f64).min(f.h as f64 / s.h as f64) / cover_scale(f, s) }

/// The source pixels with their weight for each target pixel.
fn weights(target: usize, source: usize, scale: f64, offset: f64) -> Vec<Vec<(usize, f32)>> {
    let radius = (1.0 / scale).max(1.0);
    (0..target).map(|i| {
        let c = (i as f64 + 0.5 - offset) / scale;
        if c < 0.0 || c > source as f64 { return vec![]; }
        let (lo, hi) = ((c - radius - 0.5).floor() as i64, (c + radius + 0.5).ceil() as i64);
        let mut w: Vec<(usize, f32)> = (lo..=hi).filter_map(|s| {
            let v = 1.0 - ((s as f64 + 0.5 - c) / radius).abs();
            (v > 1e-9).then_some((s.clamp(0, source as i64 - 1) as usize, v as f32))
        }).collect();
        let sum: f32 = w.iter().map(|x| x.1).sum();
        w.iter_mut().for_each(|x| x.1 /= sum);
        w
    }).collect()
}

/// Crops to the chosen section and stores the finished BMP file in the profile.
pub fn render(f: Format, p: &mut Profile) {
    let Some(src) = p.source.clone() else { return };
    let scale = cover_scale(f, &src) * p.zoom;
    let (w, h) = (src.w as f64 * scale, src.h as f64 * scale);
    let (mx, my) = (((w - f.w as f64) / 2.0).max(0.0), ((h - f.h as f64) / 2.0).max(0.0));
    p.offset = (p.offset.0.clamp(-mx, mx), p.offset.1.clamp(-my, my));

    let cols = weights(f.w, src.w, scale, (f.w as f64 - w) / 2.0 + p.offset.0);
    let rows = weights(f.h, src.h, scale, (f.h as f64 - h) / 2.0 + p.offset.1);
    let mut lines: Vec<Option<Vec<[f32; 3]>>> = vec![None; src.h];
    let mut px = vec![[0f32; 3]; f.w * f.h];
    for (y, row) in rows.iter().enumerate() {
        for (sy, wy) in row {
            let line = lines[*sy].get_or_insert_with(|| cols.iter().map(|col| {
                let mut sum = [0f32; 3];
                for (sx, wx) in col {
                    let at = (sy * src.w + sx) * 4;
                    let a = src.px[at + 3] as f32 / 255.0 * wx; // transparent becomes black
                    for k in 0..3 { sum[k] += src.px[at + k] as f32 * a; }
                }
                sum
            }).collect());
            for (out, c) in px[y * f.w..(y + 1) * f.w].iter_mut().zip(line) { for k in 0..3 { out[k] += c[k] * wy; } }
        }
    }
    let px: Vec<[u8; 3]> = px.iter().map(|c| c.map(|v| v.round().clamp(0.0, 255.0) as u8)).collect();
    p.set_bmp(Some(encode(f, &px)));
}

fn i32_at(b: &[u8], at: usize) -> i32 { i32::from_le_bytes([b[at], b[at + 1], b[at + 2], b[at + 3]]) }

pub fn is_device_format(f: Format, b: &[u8]) -> bool {
    b.len() > 1078 && b.starts_with(b"BM") && i32_at(b, 18) == f.w as i32 && i32_at(b, 22) == f.h as i32
        && b[28] == 8 && b[29] == 0 && i32_at(b, 30) == 0
        && (!f.mono || b[1078..].iter().all(|i| {
            let c = 54 + *i as usize * 4;
            matches!(b[c] as u32 + b[c + 1] as u32 + b[c + 2] as u32, 0 | 765)
        }))
}

struct Part { start: usize, end: usize, channel: usize, range: i32 }

fn measure(c: &[[u8; 3]], start: usize, end: usize) -> Part {
    let (mut lo, mut hi) = ([255u8; 3], [0u8; 3]);
    for p in &c[start..end] { for k in 0..3 { lo[k] = lo[k].min(p[k]); hi[k] = hi[k].max(p[k]); } }
    let range = |k: usize| hi[k] as i32 - lo[k] as i32;
    let channel = (1..3).fold(0, |best, k| if range(k) > range(best) { k } else { best });
    Part { start, end, channel, range: range(channel) }
}

/// Median cut: split the color space so that every palette color covers
/// about the same amount of image content.
fn palette(f: Format, px: &[[u8; 3]]) -> Vec<[u8; 3]> {
    if f.mono { return vec![[0; 3], [255; 3]]; }
    let mut exact = HashSet::new();
    for c in px { exact.insert(*c); if exact.len() > 256 { break; } }
    if exact.len() <= 256 { let mut v: Vec<_> = exact.into_iter().collect(); v.sort(); return v; }

    let mut colors = px.to_vec();
    let mut parts = vec![measure(&colors, 0, colors.len())];
    while parts.len() < 256 {
        let score = |p: &Part| p.range as f64 * ((p.end - p.start) as f64).sqrt();
        let Some(i) = (0..parts.len()).filter(|i| parts[*i].range > 0).max_by(|a, b| score(&parts[*a]).total_cmp(&score(&parts[*b]))) else { break };
        let p = parts.swap_remove(i);
        colors[p.start..p.end].sort_unstable_by_key(|c| c[p.channel]);
        let mid = (p.start + p.end) / 2;
        parts.push(measure(&colors, p.start, mid));
        parts.push(measure(&colors, mid, p.end));
    }
    parts.iter().map(|p| {
        let n = (p.end - p.start) as u32;
        [0, 1, 2].map(|k| (colors[p.start..p.end].iter().map(|c| c[k] as u32).sum::<u32>() / n) as u8)
    }).collect()
}

/// BMP with 8 bits and up to 256 matching colors, uncompressed.
fn encode(f: Format, px: &[[u8; 3]]) -> Vec<u8> {
    let pal = palette(f, px);
    let stride = (f.w + 3) & !3; // BMP rows are divisible by 4
    let mut out = vec![0u8; 1078 + stride * f.h];
    let total = out.len();
    out[..2].copy_from_slice(b"BM");
    for (at, v) in [(2, total), (10, 1078), (14, 40), (18, f.w), (22, f.h), (34, stride * f.h), (38, 2835), (42, 2835), (46, 256)] {
        out[at..at + 4].copy_from_slice(&(v as u32).to_le_bytes());
    }
    out[26] = 1;
    out[28] = 8;
    for (i, c) in pal.iter().enumerate() { out[54 + i * 4..57 + i * 4].copy_from_slice(&[c[2], c[1], c[0]]); }

    // Floyd-Steinberg spreads the color error so that gradients stay smooth.
    let colors: Vec<[f32; 3]> = pal.iter().map(|c| c.map(f32::from)).collect();
    let row = f.w + 2;
    let mut err = vec![[0f32; 3]; row * (f.h + 1)];
    for y in 0..f.h { for x in 0..f.w {
        let e = y * row + x + 1;
        let c: [f32; 3] = std::array::from_fn(|k| (px[y * f.w + x][k] as f32 + err[e][k]).clamp(0.0, 255.0));
        let (mut best, mut distance) = (0, f32::MAX);
        for (i, p) in colors.iter().enumerate() {
            let (r, g, b) = (c[0] - p[0], c[1] - p[1], c[2] - p[2]);
            let d = r * r * 3.0 + g * g * 4.0 + b * b * 2.0;
            if d < distance { distance = d; best = i; if d == 0.0 { break; } }
        }
        out[1078 + (f.h - 1 - y) * stride + x] = best as u8;
        for k in 0..3 {
            let q = (c[k] - colors[best][k]) / 16.0;
            err[e + 1][k] += q * 7.0;
            err[e + row - 1][k] += q * 3.0;
            err[e + row][k] += q * 5.0;
            err[e + row + 1][k] += q;
        }
    } }
    out
}
