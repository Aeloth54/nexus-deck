//! The waves of the desktop: each in a small see-through window inside the one of the widgets,
//! drawn here. A page that moves 30 times a second would keep a whole browser at work.

use std::f32::consts::{PI, TAU};
use std::sync::{Mutex, PoisonError};
use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, POINT, SIZE, WPARAM};
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::w;

/// What the page decided. Everything is in pixels.
#[derive(Debug, Clone, PartialEq, serde::Deserialize)]
pub struct Look {
    pub id: String,
    /// `sound` or `voice`.
    pub kind: String,
    /// The place of the widget inside the window: x, y, width and height.
    pub place: [i32; 4],
    /// Where the wave is inside the widget; the rest is for its shadow.
    pub wave: [i32; 4],
    pub style: Style,
    pub bars: usize,
    /// How much of its room a bar takes, from 0 to 100.
    pub thick: f32,
    pub gain: f32,
    pub flip: bool,
    /// `#rrggbb`, on the left and on the right.
    pub colors: [String; 2],
    pub shadow: Shadow,
    /// From 0 to 100.
    pub opacity: f32,
    /// How round the corners of the widget are.
    pub round: f32,
    pub scale: f32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Style {
    Bars,
    Rise,
    Blocks,
    Line,
    Ring,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Shadow {
    None,
    Soft,
    Glow,
}

/// To make, and to close with `close`, on the thread of the window it's in.
pub struct Wave {
    pub look: Look,
    window: isize,
    canvas: Mutex<Canvas>,
}

struct Canvas {
    painter: Painter,
    memory: isize,
    bitmap: isize,
    old: isize,
    /// The pixels of the bitmap, there as long as it is.
    bits: *mut u32,
}

// SAFETY: one thread at a time uses it, inside the mutex; GDI lets any thread draw.
unsafe impl Send for Canvas {}

impl Drop for Canvas {
    fn drop(&mut self) {
        let memory = HDC(self.memory as *mut _);
        // SAFETY: made in `open`, and nobody else has them.
        unsafe {
            SelectObject(memory, HGDIOBJ(self.old as *mut _));
            let _ = DeleteObject(HGDIOBJ(self.bitmap as *mut _));
            let _ = DeleteDC(memory);
        }
    }
}

impl Wave {
    /// Above the page, and the mouse goes through it.
    pub fn open(parent: isize, look: Look, heard: &[u8]) -> Option<Self> {
        let painter = Painter::new(&look)?;
        let [x, y, w, h] = look.place;
        let name = w!("NexusWave");
        // SAFETY: the texts are static and the destinations live as long as the calls; what is
        // made here is freed by `Canvas` and `close`.
        unsafe {
            let class = WNDCLASSW {
                lpfnWndProc: Some(hear),
                hInstance: GetModuleHandleW(None).ok()?.into(),
                lpszClassName: name,
                ..Default::default()
            };
            // From the second time on it's already there.
            RegisterClassW(&class);
            let memory = CreateCompatibleDC(None);
            let info = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: w,
                    biHeight: -h,
                    biPlanes: 1,
                    biBitCount: 32,
                    ..Default::default()
                },
                ..Default::default()
            };
            let mut bits = std::ptr::null_mut();
            let made = CreateDIBSection(Some(memory), &info, DIB_RGB_COLORS, &mut bits, None, 0);
            let Some(bitmap) = made.ok().filter(|_| !bits.is_null()) else {
                let _ = DeleteDC(memory);
                return None;
            };
            let old = SelectObject(memory, bitmap.into());
            let canvas = Canvas {
                painter,
                memory: memory.0 as isize,
                bitmap: bitmap.0 as isize,
                old: old.0 as isize,
                bits: bits.cast(),
            };
            let window = CreateWindowExW(
                WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_NOACTIVATE,
                name,
                None,
                WS_CHILD,
                x,
                y,
                w,
                h,
                Some(HWND(parent as *mut _)),
                None,
                None,
                None,
            )
            .inspect_err(|e| tracing::warn!("no window for the wave: {e}"))
            .ok()?;
            let wave = Self {
                look,
                window: window.0 as isize,
                canvas: Mutex::new(canvas),
            };
            if !wave.draw(heard) {
                wave.close();
                return None;
            }
            let flags = SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE | SWP_SHOWWINDOW;
            let _ = SetWindowPos(window, Some(HWND_TOP), 0, 0, 0, 0, flags);
            Some(wave)
        }
    }

    pub fn close(&self) {
        // SAFETY: no pointers; if it's gone with the window it was in, nothing happens.
        let _ = unsafe { DestroyWindow(HWND(self.window as *mut _)) };
    }

    /// From any thread. `false` if Windows doesn't show it.
    pub fn draw(&self, heard: &[u8]) -> bool {
        let mut canvas = self.canvas.lock().unwrap_or_else(PoisonError::into_inner);
        let [_, _, w, h] = self.look.place;
        // SAFETY: the bitmap has this many pixels and lives as long as `canvas`, held here.
        let pixels = unsafe { std::slice::from_raw_parts_mut(canvas.bits, (w * h) as usize) };
        if !canvas.painter.paint(heard, pixels) {
            return true;
        }
        let (size, from) = (SIZE { cx: w, cy: h }, POINT::default());
        let blend = BLENDFUNCTION {
            BlendOp: AC_SRC_OVER as u8,
            BlendFlags: 0,
            SourceConstantAlpha: (self.look.opacity.clamp(0.0, 100.0) * 2.55).round() as u8,
            AlphaFormat: AC_SRC_ALPHA as u8,
        };
        // SAFETY: the values live as long as the call.
        unsafe {
            UpdateLayeredWindow(
                HWND(self.window as *mut _),
                None,
                None,
                Some(&size),
                Some(HDC(canvas.memory as *mut _)),
                Some(&from),
                COLORREF(0),
                Some(&blend),
                ULW_ALPHA,
            )
        }
        .is_ok()
    }
}

unsafe extern "system" fn hear(window: HWND, what: u32, wide: WPARAM, long: LPARAM) -> LRESULT {
    if what == WM_NCHITTEST {
        return LRESULT(HTTRANSPARENT as isize);
    }
    // SAFETY: the values are the ones Windows just gave.
    unsafe { DefWindowProcW(window, what, wide, long) }
}

/// Bigger than any screen: a mistake of the page.
const TOO_BIG: i32 = 16_384;

/// Turns what is heard into pixels. First how much of each is covered, then the colors: they only
/// change from left to right.
struct Painter {
    look: Look,
    /// Of the wave, and of the whole widget.
    size: [usize; 2],
    all: [usize; 2],
    /// Red, green and blue for each column of the wave.
    colors: Vec<[u8; 3]>,
    /// How much of each pixel of the wave is covered.
    cover: Vec<u8>,
    /// The pixels cut by the round corners of the widget, and how much of them stays.
    corners: Vec<(usize, u8)>,
    ring: Vec<Spoke>,
    blur: Option<Blur>,
    /// The last heights: if they don't move by a pixel, or a block, nothing is drawn.
    drawn: Vec<u32>,
}

/// A pixel that a bar of the ring can reach.
struct Spoke {
    at: u32,
    bar: u32,
    /// From the center, along the bar, and sideways from its middle.
    along: f32,
    aside: f32,
}

impl Painter {
    fn new(look: &Look) -> Option<Self> {
        let [_, _, all_w, all_h] = look.place;
        let [x, y, w, h] = look.wave;
        let fits = |at: i32, long: i32, all: i32| at >= 0 && long > 0 && at + long <= all;
        if !(fits(x, w, all_w) && fits(y, h, all_h)) || all_w.max(all_h) > TOO_BIG {
            return None;
        }
        if look.bars == 0 || look.bars > TOO_BIG as usize {
            return None;
        }
        let ends = [color(&look.colors[0])?, color(&look.colors[1])?];
        let size = [w as usize, h as usize];
        let all = [all_w as usize, all_h as usize];
        let tint = |x: usize| {
            let part = (x as f32 + 0.5) / w as f32;
            std::array::from_fn(|i| {
                let (from, to) = (f32::from(ends[0][i]), f32::from(ends[1][i]));
                (from + (to - from) * part).round() as u8
            })
        };
        let scale = look.scale.clamp(0.5, 8.0);
        // As the styles of the page say.
        let blur = match look.shadow {
            Shadow::None => None,
            Shadow::Soft => Some(Blur::new(all, 4.0 * scale, scale, None, 0.45)),
            Shadow::Glow => Some(Blur::new(all, 6.0 * scale, 0.0, Some(ends[0]), 1.0)),
        };
        Some(Self {
            size,
            all,
            colors: (0..size[0]).map(tint).collect(),
            cover: vec![0; size[0] * size[1]],
            corners: corners(all, look.round),
            ring: match look.style {
                Style::Ring => spokes(size, look),
                _ => Vec::new(),
            },
            blur,
            drawn: Vec::new(),
            look: look.clone(),
        })
    }

    /// `false` if it would be the same as before.
    fn paint(&mut self, heard: &[u8], pixels: &mut [u32]) -> bool {
        let bars = spread(heard, self.look.bars, self.look.gain);
        let blocks = Blocks::new(self.size, &self.look);
        let steps = match self.look.style {
            Style::Blocks => blocks.most,
            _ => self.size[1] as f32,
        };
        let now: Vec<u32> = bars.iter().map(|b| (b * steps).round() as u32).collect();
        if now == self.drawn {
            return false;
        }
        self.drawn = now;
        self.cover.fill(0);
        match self.look.style {
            Style::Bars | Style::Rise => self.columns(&bars),
            Style::Blocks => self.blocks(&bars, &blocks),
            Style::Line => self.line(&bars),
            Style::Ring => self.rays(&bars),
        }
        self.color(pixels);
        true
    }

    /// The room of each bar and how wide it is.
    fn widths(&self) -> (f32, f32) {
        let each = self.size[0] as f32 / self.look.bars as f32;
        (each, (each * self.look.thick / 100.0).max(1.0))
    }

    /// Bars with round ends: from the middle, or standing.
    fn columns(&mut self, bars: &[f32]) {
        let [w, h] = self.size;
        let height = h as f32;
        let (each, thick) = self.widths();
        let rise = self.look.style == Style::Rise;
        for (i, bar) in bars.iter().enumerate() {
            let left = i as f32 * each + (each - thick) / 2.0;
            // In silence a thin line stays.
            let tall = (bar * height).max(thick.min(height));
            let top = if rise {
                height - tall
            } else {
                (height - tall) / 2.0
            };
            let bottom = top + tall;
            let round = (thick / 2.0).min(if rise { tall } else { tall / 2.0 });
            let middle = left + thick / 2.0;
            for x in cells(left, left + thick, w) {
                let side = share(x, left, left + thick);
                // The straight part between the two round ends.
                let far = ((x as f32 + 0.5 - middle).abs() - (thick / 2.0 - round)).max(0.0);
                for y in cells(top, bottom, h) {
                    let at = y as f32 + 0.5;
                    let past = if at < top + round {
                        top + round - at
                    } else if !rise && at > bottom - round {
                        at - (bottom - round)
                    } else {
                        0.0
                    };
                    let mut part = side * share(y, top, bottom);
                    if past > 0.0 {
                        part = part.min((round + 0.5 - far.hypot(past)).clamp(0.0, 1.0));
                    }
                    add(&mut self.cover[y * w + x], part);
                }
            }
        }
    }

    fn blocks(&mut self, bars: &[f32], blocks: &Blocks) {
        let [w, h] = self.size;
        let (each, thick) = self.widths();
        // Every row crosses the same one or two blocks, in all the columns.
        let row = |y: usize| {
            let up = (h - y) as f32;
            let first = ((up - 1.0) / blocks.pace).floor().max(0.0);
            [first, first + 1.0].map(|n| {
                let bottom = h as f32 - n * blocks.pace;
                (n, share(y, bottom - blocks.tall, bottom))
            })
        };
        let rows: Vec<_> = (0..h).map(row).collect();
        for (i, bar) in bars.iter().enumerate() {
            let left = i as f32 * each + (each - thick) / 2.0;
            let top = (bar * blocks.most).round().max(1.0);
            let highest = (h as f32 - top * blocks.pace).floor().max(0.0) as usize;
            for x in cells(left, left + thick, w) {
                let side = share(x, left, left + thick);
                for (y, row) in rows.iter().enumerate().skip(highest) {
                    let part: f32 = row.iter().filter(|(n, _)| *n < top).map(|(_, p)| p).sum();
                    add(&mut self.cover[y * w + x], side * part);
                }
            }
        }
    }

    /// Through the middle of each stretch, so without corners, and lighter below.
    fn line(&mut self, bars: &[f32]) {
        /// Points looked at for each pixel, from left to right.
        const FINE: usize = 4;
        const BELOW: f32 = 0.28;
        let [w, h] = self.size;
        let height = h as f32;
        let thick = (height * 0.004 * self.look.thick.sqrt()).max(2.0);
        let y = |i: usize| height - thick - bars[i] * (height - thick * 2.0);
        let last = bars.len() - 1;
        let step = w as f32 / last.max(1) as f32;
        let half = |i: usize| f32::midpoint(y(i), y(i + 1));
        let curve = |x: f32| {
            let at = x / step;
            if last == 0 {
                y(0)
            } else if at <= 0.5 {
                y(0) + (half(0) - y(0)) * at * 2.0
            } else if at >= last as f32 - 0.5 {
                let part = ((at - last as f32) * 2.0 + 1.0).min(1.0);
                half(last - 1) + (y(last) - half(last - 1)) * part
            } else {
                // From the half before a bar to the half after it.
                let i = (at + 0.5) as usize;
                let part = at + 0.5 - i as f32;
                let (a, b) = (
                    half(i - 1) + (y(i) - half(i - 1)) * part,
                    y(i) + (half(i) - y(i)) * part,
                );
                a + (b - a) * part
            }
        };
        let points: Vec<f32> = (0..w * FINE)
            .map(|i| curve((i as f32 + 0.5) / FINE as f32))
            .collect();
        // A round pen: how far up and down it reaches from a point beside.
        let reach: Vec<f32> = (0..)
            .map(|i| i as f32 / FINE as f32)
            .take_while(|side| *side < thick / 2.0)
            .map(|side| (thick * thick / 4.0 - side * side).sqrt())
            .collect();
        for x in 0..w {
            let mut parts = [(0f32, 0f32, 0f32); FINE];
            for (n, part) in parts.iter_mut().enumerate() {
                let at = x * FINE + n;
                let (mut top, mut bottom) = (f32::MAX, f32::MIN);
                for (side, up) in reach.iter().enumerate() {
                    for other in [at.checked_sub(side), Some(at + side)] {
                        if let Some(y) = other.and_then(|o| points.get(o)) {
                            top = top.min(y - up);
                            bottom = bottom.max(y + up);
                        }
                    }
                }
                *part = (top, bottom, points[at]);
            }
            let highest = parts.iter().fold(height, |y, p| y.min(p.0)).max(0.0) as usize;
            for y in highest..h {
                let (mut pen, mut below) = (0.0, 0.0);
                for (top, bottom, middle) in parts {
                    pen += share(y, top, bottom);
                    below += share(y, middle, height);
                }
                let (pen, below) = (pen / FINE as f32, below / FINE as f32);
                add(
                    &mut self.cover[y * w + x],
                    pen + (1.0 - pen) * below * BELOW,
                );
            }
        }
    }

    fn rays(&mut self, bars: &[f32]) {
        let ring = Ring::new(self.size, &self.look);
        let n = bars.len();
        // The same on both sides, so that it closes without a jump.
        let far = |i: usize| {
            let bar = bars[if i < n { i } else { n * 2 - 1 - i }];
            ring.inner + bar.max(0.01) * ring.room
        };
        let far: Vec<f32> = (0..n * 2).map(far).collect();
        for spoke in &self.ring {
            let far = far[spoke.bar as usize];
            let out = (ring.inner - spoke.along).max(spoke.along - far).max(0.0);
            if out <= ring.thick {
                let part = ring.thick / 2.0 + 0.5 - out.hypot(spoke.aside);
                add(&mut self.cover[spoke.at as usize], part.clamp(0.0, 1.0));
            }
        }
    }

    fn color(&mut self, pixels: &mut [u32]) {
        let [w, h] = self.size;
        let [x, y, ..] = self.look.wave.map(|n| n as usize);
        let turned = |row: usize| if self.look.flip { h - 1 - row } else { row };
        let covered = |row: usize| &self.cover[turned(row) * w..][..w];
        if let Some(blur) = &mut self.blur {
            blur.spread([x, y, w, h], covered);
            blur.color(self.all, pixels);
        } else {
            pixels.fill(0);
        }
        for row in 0..h {
            let line = &mut pixels[(y + row) * self.all[0] + x..][..w];
            for ((pixel, cover), color) in line.iter_mut().zip(covered(row)).zip(&self.colors) {
                match cover {
                    0 => {}
                    255 => *pixel = mix(*color, 255),
                    // With what is below, the shadow.
                    _ => *pixel = mix(*color, *cover) + fade(*pixel, 255 - *cover),
                }
            }
        }
        for (at, part) in &self.corners {
            pixels[*at] = fade(pixels[*at], *part);
        }
    }
}

/// A shadow: the wave at a lower size, blurred, then as big as before.
struct Blur {
    /// How many pixels become one.
    less: usize,
    size: [usize; 2],
    /// The weight of the pixels around: the middle, then the ones beside.
    weights: Vec<f32>,
    /// Down by this much.
    down: f32,
    /// The pixel for each strength.
    tint: Vec<u32>,
    small: Vec<f32>,
    turn: Vec<f32>,
}

impl Blur {
    fn new(all: [usize; 2], wide: f32, down: f32, tint: Option<[u8; 3]>, strength: f32) -> Self {
        let less = ((wide / 2.0) as usize).max(1);
        let size = all.map(|n| n.div_ceil(less) + 1);
        let wide = wide / less as f32;
        let mut weights: Vec<f32> = (0..=(wide * 3.0).ceil() as usize)
            .map(|i| (-((i * i) as f32) / (2.0 * wide * wide)).exp())
            .collect();
        let sum = weights[0] + weights[1..].iter().sum::<f32>() * 2.0;
        weights.iter_mut().for_each(|w| *w /= sum);
        Self {
            less,
            size,
            weights,
            down,
            tint: (0..=255u8)
                .map(|part| {
                    let part = (f32::from(part) * strength).round() as u8;
                    mix(tint.unwrap_or_default(), part)
                })
                .collect(),
            small: vec![0.0; size[0] * size[1]],
            turn: vec![0.0; size[0] * size[1]],
        }
    }

    fn spread<'a>(&mut self, [x, y, _, h]: [usize; 4], row: impl Fn(usize) -> &'a [u8]) {
        let [w, tall] = self.size;
        let part = 1.0 / (self.less * self.less) as f32;
        self.small.fill(0.0);
        // The first one may begin before the wave.
        let (skip, first) = (x / self.less, self.less - x % self.less);
        for line in 0..h {
            let small = &mut self.small[(y + line) / self.less * w + skip..][..w - skip];
            let (head, rest) = row(line).split_at(first.min(row(line).len()));
            let groups = std::iter::once(head).chain(rest.chunks(self.less));
            for (small, group) in small.iter_mut().zip(groups) {
                let sum: u32 = group.iter().map(|c| u32::from(*c)).sum();
                *small += sum as f32 * part;
            }
        }
        // Sideways, then up and down: whole rows at a time.
        let rows = self.small.chunks_exact(w);
        for (from, to) in rows.zip(self.turn.chunks_exact_mut(w)) {
            for (to, from) in to.iter_mut().zip(from) {
                *to = from * self.weights[0];
            }
            for (far, weight) in self.weights.iter().enumerate().skip(1).take(w - 1) {
                for (to, from) in to[far..].iter_mut().zip(from) {
                    *to += from * weight;
                }
                for (to, from) in to.iter_mut().zip(&from[far..]) {
                    *to += from * weight;
                }
            }
        }
        self.small.fill(0.0);
        for (y, to) in self.small.chunks_exact_mut(w).enumerate() {
            for (far, weight) in self.weights.iter().enumerate() {
                let others = if far == 0 {
                    [Some(y), None]
                } else {
                    [y.checked_sub(far), Some(y + far).filter(|y| *y < tall)]
                };
                for other in others.into_iter().flatten() {
                    for (to, from) in to.iter_mut().zip(&self.turn[other * w..][..w]) {
                        *to += from * weight;
                    }
                }
            }
        }
    }

    fn color(&self, [w, h]: [usize; 2], pixels: &mut [u32]) {
        let (small_w, small_h) = (self.size[0], self.size[1]);
        // The two small pixels around a big one, and how close it is to the second.
        let around = |at: f32, most: usize| {
            let at = ((at + 0.5) / self.less as f32 - 0.5).clamp(0.0, (most - 1) as f32);
            let first = (at as usize).min(most - 2);
            (first, at - first as f32)
        };
        // Whole numbers from here, with 8 more bits: there are many pixels.
        let column = |x| {
            let (first, near) = around(x as f32, small_w);
            (first, (near * 256.0) as u32)
        };
        let columns: Vec<_> = (0..w).map(column).collect();
        let mut line = vec![0u32; small_w];
        for y in 0..h {
            let row = &mut pixels[y * w..][..w];
            let (first, near) = around(y as f32 - self.down, small_h);
            let (a, b) = self.small[first * small_w..][..small_w * 2].split_at(small_w);
            for ((to, a), b) in line.iter_mut().zip(a).zip(b) {
                *to = ((a + (b - a) * near) * 256.0) as u32;
            }
            if line.iter().all(|v| *v < 128) {
                row.fill(0);
                continue;
            }
            for (pixel, (first, near)) in row.iter_mut().zip(&columns) {
                let part = line[*first] * (256 - near) + line[first + 1] * near;
                *pixel = self.tint[(part >> 16).min(255) as usize];
            }
        }
    }
}

struct Blocks {
    tall: f32,
    /// From a block to the next.
    pace: f32,
    most: f32,
}

impl Blocks {
    fn new(size: [usize; 2], look: &Look) -> Self {
        let [w, h] = size.map(|n| n as f32);
        let each = w / look.bars as f32;
        let thick = (each * look.thick / 100.0).max(1.0);
        let gap = (each - thick).max(1.0);
        let tall = (thick * 0.6).min(h / 8.0).max(2.0);
        let most = ((h + gap) / (tall + gap)).floor().max(1.0);
        Self {
            tall,
            pace: tall + gap,
            most,
        }
    }
}

struct Ring {
    inner: f32,
    room: f32,
    thick: f32,
}

impl Ring {
    fn new(size: [usize; 2], look: &Look) -> Self {
        let side = size[0].min(size[1]) as f32 / 2.0;
        let inner = side * 0.52;
        let thick = (TAU * inner / (look.bars * 2) as f32 * look.thick / 100.0).max(1.0);
        Self {
            inner,
            room: side - inner - thick,
            thick,
        }
    }
}

fn spokes(size: [usize; 2], look: &Look) -> Vec<Spoke> {
    let ring = Ring::new(size, look);
    let [w, h] = size;
    let count = look.bars * 2;
    let mut all = Vec::new();
    for at in 0..w * h {
        let x = (at % w) as f32 + 0.5 - w as f32 / 2.0;
        let y = (at / w) as f32 + 0.5 - h as f32 / 2.0;
        let from = x.hypot(y);
        if from < ring.inner - ring.thick || from > ring.inner + ring.room + ring.thick {
            continue;
        }
        // The first one is at the bottom.
        let turn = ((y.atan2(x) - PI / 2.0) / TAU).rem_euclid(1.0);
        let bar = ((turn * count as f32) as usize).min(count - 1);
        let (sin, cos) = ((bar as f32 + 0.5) / count as f32 * TAU + PI / 2.0).sin_cos();
        let aside = (y * cos - x * sin).abs();
        if aside < ring.thick / 2.0 + 0.5 {
            all.push(Spoke {
                at: at as u32,
                bar: bar as u32,
                along: x * cos + y * sin,
                aside,
            });
        }
    }
    all
}

/// The pixels a round corner cuts.
fn corners([w, h]: [usize; 2], round: f32) -> Vec<(usize, u8)> {
    let round = round.min(w as f32 / 2.0).min(h as f32 / 2.0).max(0.0);
    let long = round.ceil() as usize;
    let mut all = Vec::new();
    for (y, x) in (0..long).flat_map(|y| (0..long).map(move |x| (y, x))) {
        let far = (round - x as f32 - 0.5)
            .max(0.0)
            .hypot((round - y as f32 - 0.5).max(0.0));
        let part = ((round + 0.5 - far).clamp(0.0, 1.0) * 255.0).round() as u8;
        if part < 255 {
            for (x, y) in [
                (x, y),
                (w - 1 - x, y),
                (x, h - 1 - y),
                (w - 1 - x, h - 1 - y),
            ] {
                all.push((y * w + x, part));
            }
        }
    }
    all
}

/// What was heard, in as many bars as asked, from 0 to 1.
fn spread(all: &[u8], count: usize, gain: f32) -> Vec<f32> {
    let level = |i: usize| {
        if all.is_empty() {
            0.0
        } else if count > all.len() {
            let at = (i * (all.len() - 1)) as f32 / (count - 1) as f32;
            let low = at as usize;
            let (a, b) = (all[low], *all.get(low + 1).unwrap_or(&all[low]));
            f32::from(a) + (f32::from(b) - f32::from(a)) * at.fract()
        } else {
            let part = &all[i * all.len() / count..(i + 1) * all.len() / count];
            f32::from(part.iter().copied().max().unwrap_or(0))
        }
    };
    (0..count)
        .map(|i| (level(i) / 100.0 * gain / 100.0).clamp(0.0, 1.0))
        .collect()
}

fn color(text: &str) -> Option<[u8; 3]> {
    let text = text.strip_prefix('#').filter(|t| t.len() == 6)?;
    let all = u32::from_str_radix(text, 16).ok()?;
    Some([(all >> 16) as u8, (all >> 8) as u8, all as u8])
}

/// The pixels touched between two points, inside the picture.
fn cells(from: f32, to: f32, most: usize) -> std::ops::Range<usize> {
    (from.floor().max(0.0) as usize).min(most)..(to.ceil().max(0.0) as usize).min(most)
}

/// How much of that pixel is between the two points.
fn share(pixel: usize, from: f32, to: f32) -> f32 {
    let at = pixel as f32;
    (to.min(at + 1.0) - from.max(at)).max(0.0)
}

fn add(cover: &mut u8, part: f32) {
    *cover = cover.saturating_add((part * 255.0 + 0.5) as u8);
}

/// A color as Windows wants it, already weakened by how much it covers.
fn mix(color: [u8; 3], cover: u8) -> u32 {
    let [r, g, b] = color.map(|c| (u32::from(c) * u32::from(cover) + 127) / 255);
    u32::from(cover) << 24 | r << 16 | g << 8 | b
}

fn fade(pixel: u32, part: u8) -> u32 {
    let one = |at: u32| ((pixel >> at & 255) * u32::from(part) / 255) << at;
    one(24) | one(16) | one(8) | one(0)
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn look(style: Style) -> Look {
        Look {
            id: "1".into(),
            kind: "sound".into(),
            place: [0, 0, 120, 60],
            wave: [4, 4, 112, 52],
            style,
            bars: 10,
            thick: 55.0,
            gain: 100.0,
            flip: false,
            colors: ["#ffffff".into(), "#ff0000".into()],
            shadow: Shadow::None,
            opacity: 100.0,
            round: 0.0,
            scale: 1.0,
        }
    }

    const STYLES: [Style; 5] = [
        Style::Bars,
        Style::Rise,
        Style::Blocks,
        Style::Line,
        Style::Ring,
    ];

    fn painted(look: &Look, heard: &[u8]) -> Vec<u32> {
        let [_, _, w, h] = look.place;
        let mut pixels = vec![7; (w * h) as usize];
        assert!(Painter::new(look).unwrap().paint(heard, &mut pixels));
        pixels
    }

    fn sum(pixels: &[u32]) -> u64 {
        pixels.iter().map(|p| u64::from(p >> 24)).sum()
    }

    #[test]
    fn louder_is_bigger_and_never_out_of_its_place() {
        for style in STYLES {
            let look = look(style);
            let [quiet, loud] = [10, 100].map(|v| painted(&look, &[v; 384]));
            assert!(sum(&loud) > sum(&quiet) * 3 / 2, "{style:?}");
            for (i, p) in loud.iter().enumerate() {
                let (x, y) = (i % 120, i / 120);
                let inside = (4..116).contains(&x) && (4..56).contains(&y);
                assert!(inside || *p == 0, "{style:?} {x} {y}");
                // Windows wants no color stronger than how much it covers.
                assert!([16, 8, 0].iter().all(|c| p >> c & 255 <= p >> 24));
            }
        }
    }

    #[test]
    fn upside_down_is_a_mirror() {
        let heard: Vec<u8> = (0..384).map(|i| (i * 7 % 101) as u8).collect();
        for style in STYLES {
            let up = painted(&look(style), &heard);
            let flip = Look {
                flip: true,
                ..look(style)
            };
            let down: Vec<u32> = painted(&flip, &heard)
                .chunks(120)
                .rev()
                .flatten()
                .copied()
                .collect();
            assert!(up == down, "{style:?}");
        }
    }

    #[test]
    fn what_does_not_move_is_not_drawn_again() {
        let mut painter = Painter::new(&look(Style::Blocks)).unwrap();
        let mut pixels = vec![0; 120 * 60];
        assert!(painter.paint(&[50; 384], &mut pixels));
        assert!(!painter.paint(&[51; 384], &mut pixels));
        assert!(painter.paint(&[90; 384], &mut pixels));
    }

    #[test]
    fn a_wrong_place_is_refused() {
        for (place, wave) in [
            ([0, 0, 0, 0], [0, 0, 0, 0]),
            ([0, 0, 50, 50], [10, 0, 50, 50]),
            ([0, 0, 50, 50], [-1, 0, 50, 50]),
            ([0, 0, 99_999, 50], [0, 0, 50, 50]),
        ] {
            let bad = Look {
                place,
                wave,
                ..look(Style::Bars)
            };
            assert!(Painter::new(&bad).is_none(), "{place:?}");
        }
        let mut bad = look(Style::Line);
        bad.colors[0] = "red".into();
        assert!(Painter::new(&bad).is_none());
        // One bar, and a place of one pixel.
        for style in STYLES {
            let tiny = Look {
                bars: 1,
                place: [0, 0, 1, 1],
                wave: [0, 0, 1, 1],
                shadow: Shadow::Glow,
                round: 20.0,
                ..look(style)
            };
            painted(&tiny, &[60; 384]);
        }
    }

    /// The pictures of the waves in a file, to put beside the ones of the page:
    /// `NEXUS_WAVES=FILE cargo test --release -p nexus-bar pictures -- --ignored --nocapture`
    #[test]
    #[ignore = "needs a file"]
    #[allow(clippy::print_stdout)]
    fn pictures() {
        let file = std::path::PathBuf::from(std::env::var("NEXUS_WAVES").unwrap());
        let text = std::fs::read_to_string(&file).unwrap();
        let (looks, heard): (Vec<Look>, Vec<u8>) = serde_json::from_str(&text).unwrap();
        for look in looks {
            let [_, _, w, h] = look.place;
            let pixels = painted(&look, &heard);
            let clear = |p: &u32| {
                let part = |at: u32| ((p >> at & 255) * 255 / (p >> 24).max(1)) as u8;
                [part(16), part(8), part(0), (p >> 24) as u8]
            };
            let bytes: Vec<u8> = pixels.iter().flat_map(clear).collect();
            let picture = image::RgbaImage::from_raw(w as u32, h as u32, bytes).unwrap();
            picture
                .save(file.with_file_name(format!("wave-{}.png", look.id)))
                .unwrap();
            let mut painter = Painter::new(&look).unwrap();
            let mut pixels = vec![0; pixels.len()];
            let start = std::time::Instant::now();
            for i in 0..200 {
                let heard: Vec<u8> = heard.iter().map(|b| (b + i % 2 * 9).min(100)).collect();
                painter.paint(&heard, &mut pixels);
            }
            println!(
                "{} {:?} {w}x{h}: {:?}",
                look.id,
                look.style,
                start.elapsed() / 200
            );
        }
    }
}
