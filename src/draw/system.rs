//! Letters from Windows' own fonts, for the Plain style and for signs that the styles' fonts don't have.
#[cfg(not(windows))]
mod here {
    use tiny_skia::{Path, PathBuilder, Rect};
    pub const HAS: bool = false;
    pub fn width(_: u8, c: char, size: f32) -> f32 {
        if c.is_whitespace() { size * 0.25 } else { size * 0.6 }
    }
    /// A box in place of the letter.
    pub fn outline(_: u8, c: char, size: f32) -> Option<Path> {
        if c.is_whitespace() { None } else { Some(PathBuilder::from_rect(Rect::from_xywh(size * 0.05, -size * 0.6, size * 0.5, size * 0.6)?)) }
    }
}
pub use here::*;
#[cfg(windows)]
mod here {
    use std::cell::RefCell;
    use std::collections::HashMap;
    use tiny_skia::{Path, PathBuilder};
    use windows::Win32::Graphics::Gdi::*;
    use windows::core::HSTRING;

    pub const HAS: bool = true;
    const SIZE: i32 = 1000; // letters are asked for this large, and made smaller here
    type Letter = Option<(f32, Option<Path>)>;

    struct System {
        dc: HDC,
        fonts: [HFONT; 3],
        letters: HashMap<(u8, char), Letter>,
        digit: [f32; 2],
    }
    thread_local!(static SYSTEM: RefCell<Option<System>> = const { RefCell::new(None) });

    fn letter(font: u8, c: char) -> Letter {
        SYSTEM.with_borrow_mut(|s| {
            let s = s.get_or_insert_with(System::new);
            if let Some(l) = s.letters.get(&(font, c)) {
                return l.clone();
            }
            let bold = (font == 253) as usize;
            // The other styles' fonts miss some signs; Segoe UI Symbol has nearly all.
            let mut l = if font >= 253 { s.read(bold, c) } else { None };
            if l.is_none() {
                l = s.read(2, c);
            }
            if c.is_ascii_digit() && font >= 253 {
                // All digits get one width, so that numbers don't jump about.
                if s.digit[bold] == 0. {
                    s.digit[bold] = ('0'..='9').filter_map(|d| s.read(bold, d)).map(|d| d.0).fold(0., f32::max);
                }
                let wide = s.digit[bold];
                l = l.map(|(w, p)| (wide, p.and_then(|p| p.transform(tiny_skia::Transform::from_translate((wide - w) / 2., 0.)))));
            }
            s.letters.insert((font, c), l.clone());
            l
        })
    }

    pub fn width(font: u8, c: char, size: f32) -> f32 {
        letter(font, c).map_or(size * 0.5, |l| l.0 * size / SIZE as f32)
    }
    pub fn outline(font: u8, c: char, size: f32) -> Option<Path> {
        let k = size / SIZE as f32;
        letter(font, c)?.1?.transform(tiny_skia::Transform::from_scale(k, k))
    }

    impl System {
        fn new() -> System {
            let font = |name: &HSTRING, weight| unsafe { CreateFontW(-SIZE, 0, 0, 0, weight, 0, 0, 0, DEFAULT_CHARSET, OUT_TT_ONLY_PRECIS, CLIP_DEFAULT_PRECIS, DEFAULT_QUALITY, 0, name) };
            let plain = HSTRING::from("Bahnschrift");
            System { dc: unsafe { CreateCompatibleDC(None) }, fonts: [font(&plain, 400), font(&plain, 600), font(&HSTRING::from("Segoe UI Symbol"), 400)], letters: HashMap::new(), digit: [0.; 2] }
        }

        fn read(&self, font: usize, c: char) -> Letter {
            let mut b = [0u16; 2];
            let text = c.encode_utf16(&mut b);
            let mut index = [0u16; 2];
            let flat = FIXED { fract: 0, value: 1 };
            let same = MAT2 { eM11: flat, eM22: flat, ..Default::default() };
            let mut m = GLYPHMETRICS::default();
            unsafe {
                SelectObject(self.dc, self.fonts[font].into());
                let n = GetGlyphIndicesW(self.dc, windows::core::PCWSTR(text.as_ptr()), text.len() as i32, index.as_mut_ptr(), GGI_MARK_NONEXISTING_GLYPHS);
                if n != 1 || index[0] == 0xffff {
                    return None;
                }
                let how = GET_GLYPH_OUTLINE_FORMAT(GGO_NATIVE.0 | GGO_GLYPH_INDEX.0 | GGO_UNHINTED.0);
                let size = GetGlyphOutlineW(self.dc, index[0] as u32, how, &mut m, 0, None, &same);
                if size == u32::MAX {
                    return None;
                }
                let mut data = vec![0u8; size as usize];
                if size > 0 {
                    GetGlyphOutlineW(self.dc, index[0] as u32, how, &mut m, size, Some(data.as_mut_ptr().cast()), &same);
                }
                Some((m.gmCellIncX as f32, lines(&data)))
            }
        }
    }

    /// Reads Windows' own way of writing outlines: for each closed line a start and then straight and curved parts.
    fn lines(d: &[u8]) -> Option<Path> {
        let short = |at: usize| u16::from_le_bytes([d[at], d[at + 1]]);
        let long = |at: usize| short(at) as usize | (short(at + 2) as usize) << 16;
        let point = |at: usize| (long(at) as u32 as i32 as f32 / 65536., -(long(at + 4) as u32 as i32 as f32) / 65536.);
        let mut p = PathBuilder::new();
        let mut at = 0;
        while at + 16 <= d.len() {
            let end = at + long(at);
            let start = point(at + 8);
            p.move_to(start.0, start.1);
            at += 16;
            while at < end {
                let (kind, n) = (short(at), short(at + 2) as usize);
                let list: Vec<(f32, f32)> = (0..n).map(|i| point(at + 4 + i * 8)).collect();
                match kind {
                    // Between two points that steer a curve lies one that is on it.
                    2 => (0..n - 1).for_each(|i| {
                        let (c, next) = (list[i], list[i + 1]);
                        let to = if i + 2 == n { next } else { ((c.0 + next.0) / 2., (c.1 + next.1) / 2.) };
                        p.quad_to(c.0, c.1, to.0, to.1);
                    }),
                    3 => list.chunks_exact(3).for_each(|c| p.cubic_to(c[0].0, c[0].1, c[1].0, c[1].1, c[2].0, c[2].1)),
                    _ => list.iter().for_each(|c| p.line_to(c.0, c.1)),
                }
                at += 4 + n * 8;
            }
            p.close();
        }
        p.finish()
    }
}
