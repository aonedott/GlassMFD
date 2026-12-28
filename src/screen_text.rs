//! Text recognition with the engine built into Windows 10 and 11. Nothing leaves the PC.
use std::cell::OnceCell;
use windows::Globalization::Language;
use windows::Graphics::Imaging::{BitmapPixelFormat, SoftwareBitmap};
use windows::Media::Ocr::OcrEngine;
use windows::Security::Cryptography::CryptographicBuffer;
use windows::Win32::Graphics::Gdi::*;
use windows::core::h;

pub fn engine() -> Option<OcrEngine> {
    thread_local!(static ENGINE: OnceCell<Option<OcrEngine>> = const { OnceCell::new() });
    let english = |tag| OcrEngine::TryCreateFromLanguage(&Language::CreateLanguage(tag)?);
    let find = || english(h!("en-US")).or_else(|_| english(h!("en-GB"))).or_else(|_| OcrEngine::TryCreateFromUserProfileLanguages()).ok();
    ENGINE.with(|e| e.get_or_init(find).clone())
}

/// A picture as brightness only.
pub struct Shot {
    pub width: usize,
    pub height: usize,
    pub light: Vec<u8>,
}

/// Draws into a bitmap in memory and keeps its brightness.
pub fn draw(width: i32, height: i32, paint: impl FnOnce(HDC)) -> Option<Shot> {
    unsafe {
        let (dc, mut bits) = (CreateCompatibleDC(None), std::ptr::null_mut());
        let head = BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: width, biHeight: -height, biPlanes: 1, biBitCount: 32, ..Default::default() };
        let mut shot = None;
        if let Ok(bmp) = CreateDIBSection(Some(dc), &BITMAPINFO { bmiHeader: head, ..Default::default() }, DIB_RGB_COLORS, &mut bits, None, 0) {
            let old = SelectObject(dc, bmp.into());
            paint(dc);
            let _ = GdiFlush();
            let dots = std::slice::from_raw_parts(bits.cast::<[u8; 4]>(), (width * height) as usize);
            let light = dots.iter().map(|[b, g, r, _]| ((*b as u32 * 29 + *g as u32 * 150 + *r as u32 * 77) >> 8) as u8).collect();
            shot = Some(Shot { width: width as usize, height: height as usize, light });
            SelectObject(dc, old);
            let _ = DeleteObject(bmp.into());
        }
        let _ = DeleteDC(dc);
        shot
    }
}

pub fn capture(x: i32, y: i32, width: i32, height: i32) -> Option<Shot> {
    draw(width, height, |dc| unsafe {
        let screen = GetDC(None);
        let _ = BitBlt(dc, 0, 0, width, height, Some(screen), x, y, SRCCOPY);
        ReleaseDC(None, screen);
    })
}

/// Several times the size, with a smooth curve through the dots.
fn enlarge(s: &Shot, zoom: usize) -> Shot {
    // For each new dot between two old ones: how much the four old dots around it count.
    let weights: Vec<(isize, [f32; 4])> = (0..zoom)
        .map(|i| {
            let at = (i as f32 + 0.5) / zoom as f32 - 0.5;
            let t = at.rem_euclid(1.0);
            let near = |d: f32| (1.5 * d - 2.5) * d * d + 1.0;
            let far = |d: f32| ((-0.5 * d + 2.5) * d - 4.0) * d + 2.0;
            (at.floor() as isize - 1, [far(1.0 + t), near(t), near(1.0 - t), far(2.0 - t)])
        })
        .collect();
    let line = |from: &[f32], to: &mut Vec<f32>| {
        let last = from.len() as isize - 1;
        for i in 0..=last {
            to.extend(weights.iter().map(|(first, w)| (0..4).map(|k| w[k as usize] * from[(i + first + k).clamp(0, last) as usize]).sum::<f32>()));
        }
    };
    let (w, h) = (s.width * zoom, s.height * zoom);
    let mut wide = Vec::with_capacity(w * s.height);
    for row in s.light.chunks_exact(s.width) {
        line(&row.iter().map(|v| *v as f32).collect::<Vec<_>>(), &mut wide);
    }
    let (mut light, mut tall) = (vec![0; w * h], Vec::with_capacity(h));
    for x in 0..w {
        tall.clear();
        line(&wide[x..].iter().step_by(w).copied().collect::<Vec<_>>(), &mut tall);
        for (y, v) in tall.iter().enumerate() {
            light[y * w + x] = v.round() as u8;
        }
    }
    Shot { width: w, height: h, light }
}

/// Dark text on white, by how much brighter each dot is than what surrounds it, so a bright planet behind the text doesn't matter.
fn clean(s: &mut Shot, reach: usize) {
    let (w, h) = (s.width, s.height);
    let mut sum = vec![0u32; (w + 1) * (h + 1)];
    for y in 0..h {
        let mut row = 0;
        for x in 0..w {
            row += s.light[y * w + x] as u32;
            sum[(y + 1) * (w + 1) + x + 1] = sum[y * (w + 1) + x + 1] + row;
        }
    }
    for y in 0..h {
        let (t, b) = (y.saturating_sub(reach) * (w + 1), h.min(y + reach + 1) * (w + 1));
        for x in 0..w {
            let (l, r) = (x.saturating_sub(reach), w.min(x + reach + 1));
            let mean = (sum[b + r] + sum[t + l] - sum[t + r] - sum[b + l]) / ((r - l) * (b - t) / (w + 1)) as u32;
            let v = &mut s.light[y * w + x];
            *v = 255 - ((*v as i32 - mean as i32 - 12) * 4).clamp(0, 255) as u8;
        }
    }
}

pub fn read(engine: &OcrEngine, shot: &Shot) -> Vec<String> {
    words(engine, shot).map(rows).unwrap_or_default()
}

struct Word {
    x: f32,
    middle: f32,
    height: f32,
    text: String,
}

fn words(engine: &OcrEngine, shot: &Shot) -> windows::core::Result<Vec<Word>> {
    let zoom = if shot.height > 700 { 1 } else { 2 };
    let mut big = if zoom == 1 { Shot { width: shot.width, height: shot.height, light: shot.light.clone() } } else { enlarge(shot, zoom) };
    clean(&mut big, 14 * zoom);
    let dots = CryptographicBuffer::CreateFromByteArray(&big.light)?;
    let picture = SoftwareBitmap::CreateCopyFromBuffer(&dots, BitmapPixelFormat::Gray8, big.width as i32, big.height as i32)?;
    let result = engine.RecognizeAsync(&picture)?.join()?;
    let _ = picture.Close();
    let mut words = Vec::new();
    for l in result.Lines()? {
        for o in l.Words()? {
            let r = o.BoundingRect()?;
            words.push(Word { x: r.X, middle: r.Y + r.Height / 2.0, height: r.Height, text: o.Text()?.to_string_lossy() });
        }
    }
    Ok(words)
}

/// The engine splits wide lines at the gaps, so put words that share a height back on one line.
fn rows(mut words: Vec<Word>) -> Vec<String> {
    words.sort_by(|a, b| a.middle.total_cmp(&b.middle));
    let mut lines = Vec::new();
    let mut rest = words.as_mut_slice();
    while let Some(first) = rest.first() {
        let end = first.middle + first.height.max(8.0) * 0.6;
        let n = rest.partition_point(|w| w.middle < end);
        let (row, more) = rest.split_at_mut(n);
        row.sort_by(|a, b| a.x.total_cmp(&b.x));
        lines.push(row.iter().map(|w| w.text.as_str()).collect::<Vec<_>>().join(" "));
        rest = more;
    }
    lines
}
