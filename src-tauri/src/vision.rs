use crate::tiles::{Grid, Tile, MINOR_PX};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Deserialize, Serialize)]
pub struct Point(pub f64, pub f64);

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq)]
pub struct Rect(pub f64, pub f64, pub f64, pub f64);

impl Rect {
    pub fn at(self, x: f64, y: f64) -> Point {
        Point(
            self.0 + (self.2 - self.0) * x,
            self.1 + (self.3 - self.1) * y,
        )
    }

    pub fn inset(self, x0: f64, y0: f64, x1: f64, y1: f64) -> Self {
        let Point(left, top) = self.at(x0, y0);
        let Point(right, bottom) = self.at(x1, y1);
        Self(left, top, right, bottom)
    }
}

pub struct Frame<'a> {
    bytes: &'a [u8],
    pub width: usize,
    pub height: usize,
    stride: usize,
    pixel_stride: usize,
    bgra: bool,
    #[cfg(target_os = "android")]
    debug_mask: bool,
}

impl<'a> Frame<'a> {
    pub(crate) fn from_snapshot(bytes: &[u8]) -> Option<Frame<'_>> {
        let width = u32::from_le_bytes(bytes.get(..4)?.try_into().ok()?) as usize;
        let height = u32::from_le_bytes(bytes.get(4..8)?.try_into().ok()?) as usize;
        Frame::new(
            bytes.get(8..)?,
            width,
            height,
            width.checked_mul(4)?,
            4,
            false,
        )
    }
    pub fn new(
        bytes: &'a [u8],
        width: usize,
        height: usize,
        stride: usize,
        pixel_stride: usize,
        bgra: bool,
    ) -> Option<Self> {
        let row = width
            .checked_sub(1)?
            .checked_mul(pixel_stride)?
            .checked_add(3)?;
        let len = height
            .checked_sub(1)?
            .checked_mul(stride)?
            .checked_add(row)?;
        (pixel_stride >= 3 && stride >= row && bytes.len() >= len).then_some(Self {
            bytes,
            width,
            height,
            stride,
            pixel_stride,
            bgra,
            #[cfg(target_os = "android")]
            debug_mask: false,
        })
    }

    pub(crate) fn pixel(&self, x: usize, y: usize) -> [u8; 3] {
        let color = self.raw_pixel(x, y);
        #[cfg(target_os = "android")]
        if self.debug_mask && color == [255, 13, 197] {
            return [
                (x.saturating_sub(3), y),
                ((x + 3).min(self.width - 1), y),
                (x, y.saturating_sub(3)),
                (x, (y + 3).min(self.height - 1)),
            ]
            .into_iter()
            .map(|(x, y)| self.raw_pixel(x, y))
            .find(|color| *color != [255, 13, 197])
            .unwrap_or([0; 3]);
        }
        color
    }

    #[cfg(target_os = "android")]
    pub(crate) fn set_debug_mask(&mut self, enabled: bool) {
        self.debug_mask = enabled;
    }

    fn raw_pixel(&self, x: usize, y: usize) -> [u8; 3] {
        let p = y * self.stride + x * self.pixel_stride;
        let [r, g, b] = [self.bytes[p], self.bytes[p + 1], self.bytes[p + 2]];
        if self.bgra {
            [b, g, r]
        } else {
            [r, g, b]
        }
    }

    pub fn position(&self, point: Point) -> (usize, usize) {
        let x = ((point.0 * self.width as f64) as usize).min(self.width - 1);
        let y = ((point.1 * self.height as f64) as usize).min(self.height - 1);
        (x, y)
    }

    pub(crate) fn bounds(&self, rect: Rect) -> (usize, usize, usize, usize) {
        let x = |v: f64| ((v * self.width as f64) as usize).min(self.width);
        let y = |v: f64| ((v * self.height as f64) as usize).min(self.height);
        (x(rect.0), y(rect.1), x(rect.2), y(rect.3))
    }

    pub(crate) fn centered(point: Point, width: f64, height: f64) -> Rect {
        Rect(
            point.0 - width / 2.0,
            point.1 - height / 2.0,
            point.0 + width / 2.0,
            point.1 + height / 2.0,
        )
    }

    pub fn sale_color(&self, point: Point, green: bool) -> f64 {
        let width = (self.height as f64 / self.width as f64) * 0.08;
        let (left, top, right, bottom) = self.bounds(Self::centered(point, width, 0.04));
        let mut count = 0;
        for y in top..bottom {
            for x in left..right {
                let [r, g, b] = self.pixel(x, y).map(i16::from);
                let matches = if green {
                    g > 120 && g > r + 30 && g > b + 30
                } else {
                    b > 100 && b > r + 35 && b > g + 15
                };
                count += usize::from(matches);
            }
        }
        count as f64 / ((right - left) * (bottom - top)).max(1) as f64
    }

    pub fn grid(&self) -> Grid {
        Grid {
            width: self.width,
            height: self.height,
        }
    }

    #[cfg(not(target_os = "android"))]
    pub fn button(&self, point: Point) -> Option<Button> {
        self.button_target(point, None).map(|hit| hit.kind)
    }

    pub fn button_target(&self, point: Point, preferred: Option<Tile>) -> Option<ButtonTarget> {
        // A manually selected tile has no measured panel or diamond.
        self.label_target(Self::centered(point, 0.045, 0.035), preferred, false)
    }

    pub(crate) fn panel_target(
        &self,
        panel: Rect,
        preferred: Option<Tile>,
    ) -> Option<ButtonTarget> {
        // Keep the label separate from the blue/red outline, even on tablets
        // and small windows where the old screen-sized probe crossed it.
        let area = Self::centered(
            panel.at(0.2494, 0.8264),
            ((panel.2 - panel.0) * 0.16).min(0.045),
            ((panel.3 - panel.1) * 0.12).min(0.035),
        );
        self.label_target(area, preferred, true)
    }

    fn label_target(
        &self,
        area: Rect,
        preferred: Option<Tile>,
        automatic: bool,
    ) -> Option<ButtonTarget> {
        let (left, top, right, bottom) = self.bounds(area);
        if left >= right || top >= bottom {
            return None;
        }
        let total = (right - left) * (bottom - top);
        let (mut dark, mut blue, mut red) = (0, 0, 0);
        let (mut shaded, mut bright_blue) = (0, 0);
        let mut center_rows = 0;
        let margin = (right - left) / 3;
        for y in top..bottom {
            let mut center = false;
            for x in left..right {
                let pixel = self.pixel(x, y);
                let peak = max(pixel);
                if peak < 70 {
                    dark += 1;
                } else if automatic && peak < 100 {
                    // Water lifts the blue channel behind the translucent panel.
                    let [r, g, b] = pixel.map(u16::from);
                    shaded += usize::from(b > r.max(g) && r + 2 * g + b < 4 * 70);
                }
                match Button::ink(pixel) {
                    Some(Button::Fish) => {
                        blue += 1;
                        bright_blue += usize::from(pixel[2] >= 190);
                        center |= x >= left + margin && x < right - margin;
                    }
                    Some(Button::Exit) => red += 1,
                    None => {}
                }
            }
            center_rows += usize::from(center);
        }
        if blue.max(red) * 100 < total {
            return None;
        }
        let kind = if blue >= red {
            Button::Fish
        } else {
            Button::Exit
        };
        // Side strokes of a dialogue or a single line are not Fish lettering.
        if automatic && kind == Button::Fish && center_rows < 2 {
            return None;
        }
        if dark * 100 < total * 45
            && (kind != Button::Fish
                || (dark + shaded) * 100 < total * 45
                || bright_blue * 100 < total)
        {
            return None;
        }
        let grid = self.grid();
        let mut best = None;
        let mut best_rank = None;
        for row in top / MINOR_PX..bottom.div_ceil(MINOR_PX) {
            for col in left / MINOR_PX..right.div_ceil(MINOR_PX) {
                let tile = grid.at(col * MINOR_PX, row * MINOR_PX)?;
                if kind == Button::Fish && preferred.is_some_and(|id| id != tile) {
                    continue;
                }
                let (xs, ys) = grid.bounds(tile)?;
                let mut count = 0usize;
                let mut nearest = None;
                for y in ys.start.max(top)..ys.end.min(bottom) {
                    for x in xs.start.max(left)..xs.end.min(right) {
                        if Button::ink(self.pixel(x, y)) != Some(kind) {
                            continue;
                        }
                        count += 1;
                        // Doubled distances to the nominal cell center also handle even sizes.
                        let dx = (2 * (x - xs.start) + 1).abs_diff(MINOR_PX);
                        let dy = (2 * (y - ys.start) + 1).abs_diff(MINOR_PX);
                        let rank = (dx * dx + dy * dy, y, x);
                        if nearest.is_none_or(|old| rank < old) {
                            nearest = Some(rank);
                        }
                    }
                }
                if let Some((_, y, x)) = nearest {
                    let rank = (std::cmp::Reverse(count), tile);
                    if best_rank.is_none_or(|old| rank < old) {
                        best_rank = Some(rank);
                        best = Some(ButtonTarget { kind, tile, x, y });
                    }
                }
            }
        }
        best
    }

    /// The idle panel has a white diamond at the right end of the Fish/Exit row.
    /// Nameplates can have identical corners and blue lettering, but lack its outline.
    pub(crate) fn idle_panel_diamond(&self, panel: Rect) -> bool {
        let (left, _, right, _) = self.bounds(panel);
        let width = right.saturating_sub(left);
        let (x, y) = self.position(panel.at(0.9268, 0.8264));
        let radius = (width as f64 * 0.023).round() as isize;
        let tolerance = (radius / 3).max(1);
        let bright = |x: isize, y: isize| {
            x >= 0
                && y >= 0
                && (x as usize) < self.width
                && (y as usize) < self.height
                && min(self.pixel(x as usize, y as usize)) > 150
        };
        for cy in y as isize - tolerance..=y as isize + tolerance {
            for cx in x as isize - tolerance..=x as isize + tolerance {
                for r in (radius - tolerance).max(2)..=radius + tolerance {
                    // Check the four sides independently so a single bright label is insufficient.
                    if !bright(cx, cy - r) || bright(cx, cy - r / 2) {
                        continue;
                    }
                    if [(-1, -1), (1, -1), (-1, 1), (1, 1)]
                        .iter()
                        .all(|&(dx, dy)| {
                            (1..r)
                                .filter(|&i| bright(cx + dx * i, cy + dy * (r - i)))
                                .count()
                                * 3
                                >= (r - 1) as usize * 2
                        })
                    {
                        return true;
                    }
                }
            }
        }
        false
    }

    pub fn diamond(&self, point: Point, radius: usize) -> bool {
        let (cx, cy) = self.position(point);
        let (left, right) = (cx.saturating_sub(radius), (cx + radius).min(self.width - 1));
        let (top, bottom) = (
            cy.saturating_sub(radius),
            (cy + radius).min(self.height - 1),
        );
        let mut peak = 0;
        for y in top..=bottom {
            for x in left..=right {
                peak = peak.max(min(self.pixel(x, y)));
            }
        }
        let threshold = peak.saturating_sub(25).clamp(150, 200);
        let mut count = 0;
        for y in top..=bottom {
            for x in left..=right {
                count += usize::from(min(self.pixel(x, y)) > threshold);
                if count >= 6 {
                    return true;
                }
            }
        }
        false
    }

    pub fn title(&self, point: Point) -> Option<Catch> {
        let (x0, y0, x1, y1) = self.bounds(Self::centered(point, 0.12, 0.05));
        let (w, h) = (x1 - x0, y1 - y0);
        for (kind, count) in [(Catch::Fail, 12), (Catch::Success, 12), (Catch::Junk, 20)] {
            let mut pixels = 0;
            let mut cols = 0;
            let mut rows = 0u64;
            for x in x0..x1 {
                let mut found = false;
                // At most 64 representative rows, including the title's thin strokes.
                let stride = h.div_ceil(64).max(1);
                for y in (y0..y1).step_by(stride) {
                    let p = self.pixel(x, y);
                    let is_fail = distance(p, [255, 65, 65]) <= 8;
                    let matches = match kind {
                        Catch::Fail => is_fail,
                        Catch::Junk => distance(p, [186; 3]) <= 8,
                        Catch::Success => {
                            !is_fail && (min(p) >= 232 || (max(p) >= 220 && max(p) - min(p) >= 50))
                        }
                    };
                    if matches {
                        pixels += stride;
                        rows |= 1 << ((y - y0) / stride);
                        found = true;
                    }
                }
                cols += usize::from(found);
            }
            let density = if kind == Catch::Junk { 0.02 } else { 0.006 };
            if pixels >= count
                && pixels as f64 >= (w * h) as f64 * density
                && cols * 10 >= w * 3
                && rows.count_ones() as usize * h.div_ceil(64).max(1) >= 4.max(h * 15 / 100)
            {
                return Some(kind);
            }
        }
        None
    }

    pub fn detect_result_close(&self, window: Rect) -> Option<Point> {
        // The title can contain a brighter X than the actual button.
        // Limit both the search work and the allowed displacement.
        let expected = window.at(0.9222, 0.0579);
        let found = self.find_close(window.inset(0.74, -0.08, 1.05, 0.21), expected)?;
        ((found.0 - expected.0).abs() <= 0.15 * (window.2 - window.0)
            && (found.1 - expected.1).abs() <= 0.12 * (window.3 - window.1))
            .then_some(found)
    }

    pub(crate) fn find_close(&self, region: Rect, expected: Point) -> Option<Point> {
        let (cx, cy) = self.position(expected);
        let (left, top, right, bottom) = self.bounds(region);
        let (w, h) = (right - left, bottom - top);
        let lower = (self.height * 4 / 1000).max(3);
        let upper = (self.height * 35 / 1000).max(lower);
        let mut labels = vec![0u32; w * h];
        let mut queue = Vec::new();
        let mut id = 0;
        let mut best = None;
        for y in 0..h {
            for x in 0..w {
                if labels[y * w + x] != 0 || min(self.pixel(left + x, top + y)) <= 150 {
                    continue;
                }
                id += 1;
                queue.clear();
                queue.push((x, y));
                labels[y * w + x] = id;
                let (mut x0, mut y0, mut x1, mut y1) = (x, y, x, y);
                let mut index = 0;
                while index < queue.len() {
                    let (x, y) = queue[index];
                    index += 1;
                    x0 = x0.min(x);
                    y0 = y0.min(y);
                    x1 = x1.max(x);
                    y1 = y1.max(y);
                    for yy in y.saturating_sub(1)..=(y + 1).min(h - 1) {
                        for xx in x.saturating_sub(1)..=(x + 1).min(w - 1) {
                            let i = yy * w + xx;
                            if labels[i] == 0 && min(self.pixel(left + xx, top + yy)) > 150 {
                                labels[i] = id;
                                queue.push((xx, yy));
                            }
                        }
                    }
                }
                let (bw, bh) = (x1 - x0 + 1, y1 - y0 + 1);
                if !(lower..=upper).contains(&bw)
                    || !(lower..=upper).contains(&bh)
                    || !(0.7..=1.4).contains(&(bw as f64 / bh as f64))
                    || !(0.15..=0.65).contains(&(queue.len() as f64 / (bw * bh) as f64))
                {
                    continue;
                }
                let diagonal = |reverse| {
                    (1..9)
                        .filter(|&i| {
                            let y = y0 + i * (bh - 1) / 9;
                            let x = x0 + (if reverse { 9 - i } else { i }) * (bw - 1) / 9;
                            (y.saturating_sub(1)..=(y + 1).min(y1)).any(|yy| {
                                (x.saturating_sub(1)..=(x + 1).min(x1))
                                    .any(|xx| labels[yy * w + xx] == id)
                            })
                        })
                        .count()
                        >= 7
                };
                if diagonal(false) && diagonal(true) {
                    let (x, y) = (left + (x0 + x1) / 2, top + (y0 + y1) / 2);
                    let distance = x.abs_diff(cx).pow(2) + y.abs_diff(cy).pow(2);
                    if best.is_none_or(|(nearest, _, _)| distance < nearest) {
                        best = Some((distance, x, y));
                    }
                }
            }
        }
        best.map(|(_, x, y)| {
            Point(
                (x as f64 + 0.5) / self.width as f64,
                (y as f64 + 0.5) / self.height as f64,
            )
        })
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Button {
    Fish,
    Exit,
}

impl Button {
    fn ink(pixel: [u8; 3]) -> Option<Self> {
        let [r, g, b] = pixel.map(i16::from);
        if b > 140 && b > r + 45 && b > g + 20 {
            Some(Self::Fish)
        } else if r > 150 && r > g + 60 && r > b + 40 {
            Some(Self::Exit)
        } else {
            None
        }
    }
}

#[derive(Clone, Copy)]
pub(crate) struct ButtonTarget {
    pub kind: Button,
    pub tile: Tile,
    pub x: usize,
    pub y: usize,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Catch {
    Success,
    Junk,
    Fail,
}

fn max(p: [u8; 3]) -> u8 {
    p[0].max(p[1]).max(p[2])
}
fn min(p: [u8; 3]) -> u8 {
    p[0].min(p[1]).min(p[2])
}
fn distance(a: [u8; 3], b: [u8; 3]) -> u8 {
    a[0].abs_diff(b[0])
        .max(a[1].abs_diff(b[1]))
        .max(a[2].abs_diff(b[2]))
}

fn colored(p: [u8; 3]) -> bool {
    max(p) > 90 && max(p) - min(p) > 50
}
fn fill(p: [u8; 3]) -> bool {
    let [r, g, b] = p.map(i16::from);
    r < 100
        && (-15..=85).contains(&(b - g))
        && ((g >= 80 && b >= 140) || (g >= 55 && b >= 95 && b - r >= 60))
}

#[derive(Default)]
pub struct Bar {
    band: Vec<[u8; 3]>,
    samples: [Vec<u8>; 3],
    counts: Vec<usize>,
    zones: Vec<(f64, f64)>,
    fill: Option<[u8; 3]>,
}

impl Bar {
    pub fn reset(&mut self) {
        self.fill = None;
    }

    pub fn read(&mut self, frame: &Frame<'_>, area: Rect) -> bool {
        let (x0, y0, x1, y1) = frame.bounds(area.inset(0.0, 0.35, 1.0, 0.65));
        let w = x1.saturating_sub(x0);
        if w < 8 || y1 <= y0 {
            self.band.clear();
            return false;
        }
        self.band.resize(w, [0; 3]);
        let [red, green, blue] = &mut self.samples;
        let height = y1 - y0;
        red.resize(height, 0);
        green.resize(height, 0);
        blue.resize(height, 0);
        let mid = height / 2;
        for (x, color) in self.band.iter_mut().enumerate() {
            for y in 0..height {
                [red[y], green[y], blue[y]] = frame.pixel(x0 + x, y0 + y);
            }
            *color = [
                *red.select_nth_unstable(mid).1,
                *green.select_nth_unstable(mid).1,
                *blue.select_nth_unstable(mid).1,
            ];
        }
        let dark_or_fill = |p| max(p) < 45 || fill(p);
        let head = (w * 4 / 100).max(3);
        let colored_count = self.band.iter().filter(|&&p| colored(p)).count();
        let dark_count = self.band.iter().filter(|&&p| max(p) < 45).count();
        colored_count >= 4.max(w.div_ceil(34))
            && (self.band[..head]
                .iter()
                .filter(|&&p| dark_or_fill(p))
                .count()
                * 2
                >= head
                || dark_count * 100 >= w * 8)
    }

    pub fn track(&mut self, frame: &Frame<'_>, area: Rect) -> (Option<f64>, &[(f64, f64)], f64) {
        let w = self.band.len();
        self.zones.clear();
        if w == 0 {
            return (None, &self.zones, 0.0);
        }
        if self.fill.is_none() {
            let head = &self.band[1..(w * 15 / 100).max(3)];
            let reference = head[head.len() / 2];
            if fill(reference)
                && head
                    .iter()
                    .filter(|&&p| fill(p) && distance(p, reference) <= 12)
                    .count()
                    * 10
                    >= head.len() * 9
            {
                self.fill = Some(reference);
            }
        }
        let mut segment = None;
        let mut fill_end = None;
        for (x, &p) in self.band.iter().enumerate() {
            let is_fill = self.fill.map_or_else(
                || colored(p) && fill(p),
                |reference| max(p) > 75 && distance(p, reference) <= 22,
            );
            let text = if self.fill.is_some() {
                self.band[x.saturating_sub(2)..=(x + 2).min(w - 1)]
                    .iter()
                    .any(|&p| min(p) > 185)
            } else {
                max(p) > 90 && !colored(p)
            };
            let zone = !is_fill
                && !text
                && if self.fill.is_some() {
                    max(p) > 75
                } else {
                    colored(p)
                };
            if is_fill {
                fill_end = Some(x);
            }
            if zone {
                let (start, _, _) = segment.unwrap_or((x, x, 0));
                segment = Some((start, x, 0));
            } else if let Some((start, end, gap)) = segment.filter(|_| !text) {
                if gap == 4 {
                    if end - start >= 3 {
                        self.zones.push((start as f64, end as f64));
                    }
                    segment = None;
                } else {
                    segment = Some((start, end, gap + 1));
                }
            }
        }
        if let Some((start, end, _)) = segment.filter(|(start, end, _)| end - start >= 3) {
            self.zones.push((start as f64, end as f64));
        }

        let (left, top, _, bottom) = frame.bounds(area.inset(0.0, -1.7, 1.0, 0.0));
        let rows = bottom - top;
        self.counts.resize(w, 0);
        self.counts.fill(0);
        let mut peak = 0;
        'peak: for y in top..bottom.saturating_sub(1) {
            for x in 0..w {
                peak = peak.max(min(frame.pixel(left + x, y)));
                // Higher peaks all yield the same clamped threshold below.
                if peak >= 210 {
                    break 'peak;
                }
            }
        }
        let threshold = peak.saturating_sub(25).clamp(140, 185);
        for y in top..bottom.saturating_sub(1) {
            for x in 0..w {
                self.counts[x] += usize::from(min(frame.pixel(left + x, y)) > threshold);
            }
        }
        let radius = (w * 5 / 100).max(5) / 2;
        let count = |x: usize| {
            let n = self.counts[x];
            let neighbor =
                |i: Option<usize>| i.and_then(|i| self.counts.get(i)).copied().unwrap_or(0);
            let side = neighbor(x.checked_sub(2)).max(neighbor(x.checked_add(2)));
            if n * 10 >= rows * 8 && side * 10 < n * 3 {
                0
            } else {
                n
            }
        };
        let mut sum: usize = (0..=radius).map(count).sum();
        let mut best = (sum, 0);
        for x in 1..w {
            if x > radius {
                sum -= count(x - radius - 1);
            }
            if x + radius < w {
                sum += count(x + radius);
            }
            if sum > best.0 {
                best = (sum, x);
            }
        }
        let lo = best.1.saturating_sub(radius * 2);
        let hi = (best.1 + radius * 2 + 1).min(w);
        let (mass, weighted) = (lo..hi).fold((0, 0), |(mass, weighted), x| {
            let c = count(x);
            (mass + c, weighted + x * c)
        });
        let marker = (mass >= 6).then(|| weighted as f64 / mass as f64);
        // Missing colour is common under biome lighting. Only a visible fill
        // edge can override the white marker or supply a missing position.
        let fill_marker = fill_end.and_then(|end| {
            let on_zone = self
                .zones
                .iter()
                .any(|&(a, b)| a - 3.0 <= end as f64 && end as f64 <= b + 2.0);
            let gap = &self.band[end + 1..(end + 1 + (w / 40).max(8)).min(w)];
            (!on_zone && !gap.is_empty() && gap.iter().all(|&p| !colored(p) && max(p) <= 90))
                .then_some(end as f64)
        });
        let marker = match (marker, fill_marker) {
            (Some(m), Some(f)) if (m - f).abs() > (w as f64 * 0.04).max(12.0) => Some(f),
            (m, f) => m.or(f),
        };
        (marker, &self.zones, w as f64)
    }
}

#[test]
fn reel_missing_blue_fill_does_not_invent_a_marker_at_the_left_edge() {
    const W: usize = 256;
    const H: usize = 100;
    let mut px = vec![0; W * H * 4];
    let area = Rect(0., 0.6, 1., 0.8);
    for y in 60..80 {
        for x in 90..136 {
            let i = 4 * (y * W + x);
            px[i..i + 3].copy_from_slice(&[144, 24, 135]);
        }
    }
    let test_frame = |bytes: &[u8]| {
        let frame = Frame::new(bytes, W, H, W * 4, 4, false).unwrap();
        let mut bar = Bar::default();
        assert!(bar.read(&frame, area));
        let (marker, zones, _) = bar.track(&frame, area);
        assert_eq!(zones, &[(90., 135.)]);
        marker
    };
    assert_eq!(test_frame(&px), None);
    for y in 37..55 {
        for x in 167..174 {
            let i = 4 * (y * W + x);
            px[i..i + 3].fill(255);
        }
    }
    assert_eq!(test_frame(&px), Some(170.));
}

#[derive(Default)]
pub struct WindowFinder {
    mask: Vec<u8>,
    upper: Vec<(usize, usize)>,
    lower: Vec<(usize, usize)>,
}

impl WindowFinder {
    fn brightness_mask(&mut self, frame: &Frame<'_>, step: usize, w: usize, h: usize) {
        self.mask.clear();
        self.mask.resize(w * h, 0);
        // RGB min/max are invariant under R/B exchange. Packed RGBA and
        // BGRA rows can be reduced in contiguous blocks without a per-pixel
        // divide or row-stride calculation. The last alpha byte is optional.
        let packed = frame.pixel_stride == 4;
        #[cfg(target_os = "android")]
        let packed = packed && !frame.debug_mask;
        if packed {
            for (y, bytes) in frame
                .bytes
                .chunks(frame.stride)
                .take(frame.height)
                .enumerate()
            {
                let row = &mut self.mask[(y / step) * w..][..w];
                let pixels = &bytes[..bytes.len().min(frame.width * 4)];
                match step {
                    1 => Self::reduce_row::<4>(pixels, row),
                    2 => Self::reduce_row::<8>(pixels, row),
                    3 => Self::reduce_row::<12>(pixels, row),
                    _ => {
                        for (cell, group) in row.iter_mut().zip(pixels.chunks(4 * step)) {
                            for p in group.chunks(4) {
                                *cell = (*cell).max(Self::neutral(p));
                            }
                        }
                    }
                }
            }
            return;
        }
        for y in 0..frame.height {
            let row = &mut self.mask[(y / step) * w..][..w];
            for x in 0..frame.width {
                let p = frame.pixel(x, y);
                if p[0] > 215 {
                    row[x / step] = row[x / step].max(Self::neutral(&p));
                }
            }
        }
    }

    #[inline]
    fn neutral(p: &[u8]) -> u8 {
        let rgb = [p[0], p[1], p[2]];
        let lo = min(rgb);
        if max(rgb) - lo < 35 {
            lo
        } else {
            0
        }
    }

    fn reduce_row<const BYTES: usize>(bytes: &[u8], row: &mut [u8]) {
        let (blocks, tail) = bytes.as_chunks::<BYTES>();
        for (cell, block) in row.iter_mut().zip(blocks) {
            if BYTES == 8 {
                // A value above 215 needs both high bits set. Skip the pair
                // only if neither pixel can pass this test in all RGB bytes.
                let word = u64::from_le_bytes(block[..8].try_into().unwrap());
                let common = word & (word >> 8) & (word >> 16);
                if ((common >> 1) & common & 0x0000_0040_0000_0040) == 0 {
                    continue;
                }
            }
            for p in block.chunks_exact(4) {
                *cell = (*cell).max(Self::neutral(p));
            }
        }
        if let Some(cell) = row.last_mut() {
            for p in tail.chunks(4) {
                *cell = (*cell).max(Self::neutral(p));
            }
        }
    }

    pub fn find(&mut self, frame: &Frame<'_>, accepts: impl Fn(Rect, f64) -> bool) -> Option<Rect> {
        self.search(frame, false, accepts)
    }

    pub(crate) fn search(
        &mut self,
        frame: &Frame<'_>,
        result: bool,
        accepts: impl Fn(Rect, f64) -> bool,
    ) -> Option<Rect> {
        let step = frame.width.max(frame.height).div_ceil(1280);
        let (w, h) = (frame.width.div_ceil(step), frame.height.div_ceil(step));
        if w < 40 || h < 40 {
            return None;
        }
        let arm = (w / 250).max(4);
        // Both brightness cutoffs use the same pixels. A block keeps the
        // brightest neutral pixel, including the partial last row/column.
        self.brightness_mask(frame, step, w, h);

        for threshold in [215, 238] {
            let white = |x: usize, y: usize| self.mask[y * w + x] > threshold;
            // Check arms only at possible corners, not in four passes over
            // every cell. x and y are always in bounds, even on thin frames.
            let corner = |x: usize, y: usize, left: bool, up: bool| {
                if (if left { x + 1 < arm } else { x + arm > w })
                    || (if up { y + 1 < arm } else { y + arm > h })
                {
                    return false;
                }
                (0..arm).all(|d| {
                    white(if left { x - d } else { x + d }, y)
                        && white(x, if up { y - d } else { y + d })
                })
            };
            self.upper.clear();
            self.lower.clear();
            for y in 0..h {
                for x in 0..w {
                    if !white(x, y) {
                        continue;
                    }
                    // Compression can extend each arm by a single bright cell.
                    // Use the opposite diagonal for results whose top-left is covered.
                    let left = x == 0 || !white(x - 1, y) || (x >= 2 && !white(x - 2, y));
                    let right = x + 1 == w || !white(x + 1, y) || (x + 2 < w && !white(x + 2, y));
                    let (upper_edge, lower_edge) =
                        if result { (right, left) } else { (left, right) };
                    if upper_edge
                        && (y == 0 || !white(x, y - 1) || (y >= 2 && !white(x, y - 2)))
                        && corner(x, y, result, false)
                    {
                        self.upper.push((x, y));
                    }
                    if lower_edge
                        && (y + 1 == h || !white(x, y + 1) || (y + 2 < h && !white(x, y + 2)))
                        && corner(x, y, !result, true)
                    {
                        self.lower.push((x, y));
                    }
                }
            }
            let near = |x: usize, y: usize, left, up| {
                (y.saturating_sub(3)..=(y + 3).min(h - 1)).any(|yy| {
                    (x.saturating_sub(3)..=(x + 3).min(w - 1)).any(|xx| corner(xx, yy, left, up))
                })
            };
            let mut best = None;
            let mut best_area = 0;
            for &(a, y0) in &self.upper {
                for &(b, y1) in &self.lower {
                    let (x0, x1) = if result { (b, a) } else { (a, b) };
                    let (dx, dy) = (x1.saturating_sub(x0), y1.saturating_sub(y0));
                    let area = dx * dy;
                    if dx < w / 10 || dx > w * 92 / 100 || dy < 3 * arm || area <= best_area {
                        continue;
                    }
                    let x = |n| (n * step) as f64 / frame.width as f64;
                    let y = |n| (n * step) as f64 / frame.height as f64;
                    let rect = Rect(x(x0), y(y0), x(x1), y(y1));
                    let ratio = dx as f64 / dy as f64;
                    if !near(a, y1, result, true) {
                        continue;
                    }
                    let missing_upper_corner = !near(b, y0, !result, false);
                    if (missing_upper_corner && !result) || !accepts(rect, ratio) {
                        continue;
                    }
                    if missing_upper_corner {
                        // Never infer a missing corner from a title and X alone.
                        // Unrelated controls in a shop can form three corners.
                        if !(0.75..=0.85).contains(&ratio)
                            || !(1..=3).all(|i| {
                                let px = (x0 + dx * i / 4) * step;
                                let py = y1 * step;
                                (py.saturating_sub(2 * step)..(py + 2 * step).min(frame.height))
                                    .any(|row| min(frame.pixel(px, row)) > 160)
                            })
                            || frame.title(rect.at(0.4972, 0.0913)).is_none()
                            || frame.detect_result_close(rect).is_none()
                        {
                            continue;
                        }
                    }
                    best = Some(rect);
                    best_area = area;
                }
            }
            if best.is_some() {
                return best;
            }
        }
        None
    }
}

#[cfg(test)]
#[test]
fn packed_brightness_matches_scalar_thresholds_with_padding_and_missing_alpha() {
    for (width, height) in [(67usize, 43usize), (68, 44)] {
        for pixel in [3, 4, 5] {
            let stride = width * pixel + 7;
            let len = (height - 1) * stride + (width - 1) * pixel + 3;
            let mut data = vec![255; len];
            let mut seed = 139u32;
            for y in 0..height {
                for x in 0..width {
                    seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
                    let rgb = match seed >> 28 {
                        0 => [215; 3],
                        1 => [216; 3],
                        2 => [238; 3],
                        3 => [239; 3],
                        4 => [219, 253, 220],
                        5 => [219, 254, 220],
                        _ => [seed as u8, (seed >> 8) as u8, (seed >> 16) as u8],
                    };
                    let pos = y * stride + x * pixel;
                    data[pos..pos + 3].copy_from_slice(&rgb);
                }
            }
            data[len - 3..].fill(255);
            for bgra in [false, true] {
                let frame = Frame::new(&data, width, height, stride, pixel, bgra).unwrap();
                let mut finder = WindowFinder::default();
                for step in 1..=4 {
                    let (w, h) = (width.div_ceil(step), height.div_ceil(step));
                    finder.brightness_mask(&frame, step, w, h);
                    for cutoff in [215, 238] {
                        let mut expected = vec![false; w * h];
                        for y in 0..height {
                            for x in 0..width {
                                let rgb = frame.pixel(x, y);
                                expected[y / step * w + x / step] |=
                                    min(rgb) > cutoff && max(rgb) - min(rgb) < 35;
                            }
                        }
                        assert!(
                            finder.mask.iter().map(|&v| v > cutoff).eq(expected),
                            "pixel {pixel} step {step} cutoff {cutoff}"
                        );
                    }
                }
            }
        }
    }
}
