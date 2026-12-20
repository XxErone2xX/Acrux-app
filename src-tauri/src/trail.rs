//! Short, observed movements in a top-down view. Stored routes contain only
//! visual landmarks, never an executable sequence of input timings.
use crate::tiles::{Grid, Tile, MAJOR_PX, MINOR_PX};
use crate::vision::{Frame, Point, Rect};
use serde::{Deserialize, Serialize};
use std::cmp::Reverse;
use std::collections::BinaryHeap;

const VERSION: &str = "spawn-tiles-v1";
const MAX_MARKS: usize = 160;
const RADIUS: i32 = 19;
const PAUSE_AFTER: f64 = 0.7;
const RECOVER_FOR: f64 = 12.;
const SEARCH: i32 = 12;
const SAMPLE_RADIUS: i32 = 36;
const MIN_SAMPLES: usize = 10;
// One camera-relative unit is 1/48 of the capture height. Keep the same
// limit for registration and playback, including the first movement.
const SPAWN_DRIFT: i32 = 4;
const LOST: &str = "스폰 또는 목적지 주변 지형을 확인할 수 없습니다. 탑뷰와 줌을 확인하세요.";
const STUCK: &str = "이동 가능한 타일을 확인하지 못해 멈췄습니다. 경로와 장애물을 확인하세요.";
const MISSING: &str = "스폰에서 출발하는 타일 경로를 새로 지정하세요.";
type Offset = (i32, i32);
type Color = [u8; 3];

fn distance(a: Color, b: Color) -> u16 {
    (0..3).map(|i| a[i].abs_diff(b[i]) as u16).sum()
}

// Coordinates for matching landmarks use 1/48 of the viewport height. Terrain
// and input targeting always use the native 16px minor grid, including its edges.
struct View {
    grid: Grid,
    columns: usize,
    cells: Vec<Color>,
    covered: Vec<bool>,
    unit: f64,
}

impl View {
    fn read(frame: &Frame<'_>) -> Option<Self> {
        let (width, height) = (frame.width, frame.height);
        if width < 240 || height < 160 || width > 8192 || height > 8192 {
            return None;
        }
        let grid = Grid { width, height };
        let columns = width.div_ceil(MINOR_PX);
        let mut cells = Vec::with_capacity(columns * height.div_ceil(MINOR_PX));
        for y in (0..height).step_by(MINOR_PX) {
            for x in (0..width).step_by(MINOR_PX) {
                let mut samples = [[0; 3]; 5];
                for (c, (dx, dy)) in
                    samples
                        .iter_mut()
                        .zip([(4, 4), (12, 4), (8, 8), (4, 12), (12, 12)])
                {
                    *c = frame.pixel((x + dx).min(width - 1), (y + dy).min(height - 1));
                }
                // A single thin grid line or glyph should not define a cell.
                samples.sort_unstable_by_key(|c| c[0] as u16 + c[1] as u16 + c[2] as u16);
                cells.push(samples[2]);
            }
        }
        Some(Self {
            grid,
            columns,
            cells,
            covered: Vec::new(),
            unit: height as f64 / 48.,
        })
    }

    // The projection can include our own controls. Ignore every intersected
    // minor tile, including partially covered cells at the viewport edges.
    fn mask(&mut self, areas: &[Rect]) {
        if areas.is_empty() {
            return;
        }
        self.covered.resize(self.cells.len(), false);
        let span = |a: f64, b: f64, dimension: usize| {
            let lo = (a.clamp(0., 1.) * dimension as f64).floor() as usize;
            let hi = (b.clamp(0., 1.) * dimension as f64).ceil() as usize;
            lo / MINOR_PX..hi.div_ceil(MINOR_PX)
        };
        for &Rect(x0, y0, x1, y1) in areas {
            if !(x0 < x1 && y0 < y1) {
                continue;
            }
            let xs = span(x0, x1, self.grid.width);
            for y in span(y0, y1, self.grid.height) {
                let row = y * self.columns;
                self.covered[row + xs.start..row + xs.end].fill(true);
            }
        }
    }

    // Match terrain in camera-relative units. Keep the fractional part so the
    // selected pixel still resolves to the right 16px cell on high-DPI screens.
    fn relative(&self, p: Point) -> (Offset, [f64; 2]) {
        let scale = |position: f64, size: usize| {
            let pixel = ((position * size as f64).floor()).min((size - 1) as f64);
            let v = (pixel - size as f64 / 2.) / self.unit;
            (v.round() as i32, v - v.round())
        };
        let (x, dx) = scale(p.0, self.grid.width);
        let (y, dy) = scale(p.1, self.grid.height);
        ((x, y), [dx, dy])
    }

    fn goal_index(&self, offset: Offset, residual: [f64; 2]) -> Option<usize> {
        let (w, h) = (self.grid.width, self.grid.height);
        let x = (w as f64 / 2. + (offset.0 as f64 + residual[0]) * self.unit).round() as i32;
        let y = (h as f64 / 2. + (offset.1 as f64 + residual[1]) * self.unit).round() as i32;
        if x < 0 || y < 0 || x >= w as i32 || y >= h as i32 {
            return None;
        }
        Some(y as usize / MINOR_PX * self.columns + x as usize / MINOR_PX)
    }

    fn pixel(&self, (x, y): Offset) -> Option<(usize, usize)> {
        let x = (self.grid.width as f64 / 2. + x as f64 * self.unit).round() as i32;
        let y = (self.grid.height as f64 / 2. + y as f64 * self.unit).round() as i32;
        (x >= 0 && y >= 0 && x < self.grid.width as i32 && y < self.grid.height as i32)
            .then_some((x as usize, y as usize))
    }
    fn index(&self, point: Offset) -> Option<usize> {
        self.pixel(point)
            .map(|(x, y)| y / MINOR_PX * self.columns + x / MINOR_PX)
    }
    fn sample(&self, offset: Offset) -> Option<Color> {
        let i = self.index(offset)?;
        if self.covered.get(i) == Some(&true) {
            return None;
        }
        Some(self.cells[i])
    }
    fn tile(&self, i: usize) -> Tile {
        self.grid
            .at(i % self.columns * MINOR_PX, i / self.columns * MINOR_PX)
            .unwrap()
    }
    fn center(&self, tile: Tile) -> (usize, usize) {
        let (xs, ys) = self.grid.bounds(tile).unwrap();
        (xs.start + xs.len() / 2, ys.start + ys.len() / 2)
    }

    // Store sparse, distinctive terrain samples on both sides of edges.
    // Ignore the player's sprite, the HUD margins and the lower controls.
    fn landmark(&self, anchor: Offset) -> Option<Landmark> {
        let mut samples = Vec::with_capacity(100);
        let mut dim = Vec::new();
        // Keep the dense centre. On wide screens the two outer strips
        // contain terrain that remains visible when the pads appear.
        let blocks = (-RADIUS..=RADIUS - 3)
            .step_by(4)
            .flat_map(|y| (-RADIUS..=RADIUS).step_by(4).map(move |x| (x, y)));
        let sides = (-RADIUS..=RADIUS - 3)
            .step_by(4)
            .flat_map(|y| [-31, 25, -27, 21].map(|x| (x, y)));
        for (x, y) in blocks.chain(sides) {
            let mut best = None;
            for dy in 0..4 {
                for dx in 0..4 {
                    let (a, b) = (x + dx + anchor.0, y + dy + anchor.1);
                    if a.abs().max(b.abs()) <= 3 || !self.interior((a, b)) {
                        continue;
                    }
                    let Some(c) = self.sample((a, b)) else {
                        continue;
                    };
                    let contrast = [(a - 1, b), (a + 1, b), (a, b - 1), (a, b + 1)]
                        .into_iter()
                        .filter_map(|p| self.sample(p))
                        .map(|d| distance(d, c))
                        .max()
                        .unwrap_or(0);
                    if contrast >= 20 && best.as_ref().is_none_or(|(score, _)| contrast > *score) {
                        best = Some((
                            contrast,
                            Sample((a - anchor.0) as i8, (b - anchor.1) as i8, c),
                        ));
                    }
                }
            }
            if let Some((contrast, sample)) = best {
                if contrast >= 40 {
                    samples.push(sample);
                    if samples.len() == 100 {
                        break;
                    }
                } else if samples.len() < MIN_SAMPLES {
                    dim.push(sample);
                }
            }
        }
        // For dim scenes retain the same ground and unique translation checks.
        if samples.len() < MIN_SAMPLES {
            samples.extend(dim.into_iter().take(100 - samples.len()));
        }
        let mark = Landmark {
            samples,
            jump: false,
            anchor,
            residual: [0.; 2],
        };
        mark.valid().then_some(mark)
    }
    fn interior(&self, (x, y): Offset) -> bool {
        self.pixel((x, y)).is_some_and(|(px, py)| {
            px * 10 >= self.grid.width
                && px * 10 < self.grid.width * 9
                && py * 10 >= self.grid.height
                && py * 6 < self.grid.height * 5
        })
    }

    fn ground(&self) -> Option<Color> {
        // The character can cover its own cell. Use the dominant surface
        // just outside it. Low agreement means the floor is unknown.
        let mut ring = Vec::new();
        for y in -4i32..=4 {
            for x in -4i32..=4 {
                if (3..=4).contains(&x.abs().max(y.abs())) {
                    if let Some(c) = self.sample((x, y)) {
                        ring.push(c);
                    }
                }
            }
        }
        let (count, c) = ring
            .iter()
            .map(|c| {
                (
                    ring.iter()
                        .filter(|other| distance(**other, *c) < 65)
                        .count(),
                    *c,
                )
            })
            .max()?;
        (count * 3 >= ring.len() && c.iter().any(|v| *v > 24)).then_some(c)
    }

    // A* over minor tiles. The obstructed fraction in their 8x8 parent
    // biases equal-length routes towards more open terrain.
    fn next(
        &self,
        target: Offset,
        residual: [f64; 2],
        excluded: &[Offset],
        jump: bool,
    ) -> Option<Step> {
        let start = self.index((0, 0))?;
        let end = self.goal_index(target, residual)?;
        if start == end || !self.interior(target) {
            return None;
        }
        let ground = self.ground()?;
        let columns = self.columns;
        let xy = |i: usize| ((i % columns) as i32, (i / columns) as i32);
        let (sx, sy) = xy(start);
        let (ex, ey) = xy(end);
        let mut open = vec![false; self.cells.len()];
        let mut blocked =
            vec![
                0usize;
                self.grid.width.div_ceil(MAJOR_PX) * self.grid.height.div_ceil(MAJOR_PX) + 1
            ];
        let radius = (self.unit / MINOR_PX as f64).ceil() as i32;
        for (i, &color) in self.cells.iter().enumerate() {
            let (x, y) = xy(i);
            let dx = (x - sx).abs();
            let dy = (y - sy).abs();
            let avatar = dx.max(dy) <= radius && distance(self.cells[start], color) < 45;
            let water = color[2].saturating_sub(color[0].max(color[1])) > 45;
            open[i] = i == start
                || (x >= 1
                    && y >= 1
                    && (x + 1) < columns as i32
                    && (y + 1) < self.grid.height.div_ceil(MINOR_PX) as i32
                    && self.covered.get(i) != Some(&true)
                    && !water
                    && (avatar || distance(ground, color) < 115));
            if !open[i] {
                blocked[self.tile(i).major] += 1;
            }
        }
        if !open[end] {
            return None;
        }
        let mut cost = vec![usize::MAX; open.len()];
        let mut first = vec![start; open.len()];
        let mut queue = BinaryHeap::new();
        cost[start] = 0;
        queue.push(Reverse((0, 0, start)));
        let mut visited = 0;
        while let Some(Reverse((_, spent, i))) = queue.pop() {
            if spent > cost[i] {
                continue;
            }
            if i == end {
                let (x, y) = xy(first[i]);
                let tile = self.tile(first[i]);
                return Some(Step {
                    direction: (x - sx, y - sy),
                    tile,
                    pixel: self.center(tile),
                    jump: false,
                });
            }
            visited += 1;
            if visited > 4096 {
                break;
            }
            let (x, y) = xy(i);
            for (dx, dy) in [
                (0, -1),
                (0, 1),
                (-1, 0),
                (1, 0),
                (-1, -1),
                (1, -1),
                (-1, 1),
                (1, 1),
            ] {
                let (nx, ny) = (x + dx, y + dy);
                if nx < 0
                    || ny < 0
                    || nx >= columns as i32
                    || ny >= self.grid.height.div_ceil(MINOR_PX) as i32
                {
                    continue;
                }
                let j = ny as usize * columns + nx as usize;
                if !open[j] || (i == start && excluded.contains(&(dx, dy))) {
                    continue;
                }
                let diagonal = dx != 0 && dy != 0;
                if diagonal
                    && (!open[ny as usize * columns + x as usize]
                        || !open[y as usize * columns + nx as usize])
                {
                    continue;
                }
                let next =
                    spent + if diagonal { 14 } else { 10 } + blocked[self.tile(j).major] / 12;
                if next >= cost[j] {
                    continue;
                }
                cost[j] = next;
                first[j] = if i == start { j } else { first[i] };
                let h = 10 * (nx - ex).abs().max((ny - ey).abs()) as usize;
                queue.push(Reverse((next + h, next, j)));
            }
        }
        // Only a captured jump with a currently visible, matching landing
        // surface can bridge an otherwise disconnected section.
        if jump && target.0.abs().max(target.1.abs()) <= 7 && excluded.is_empty() {
            let tile = self.tile(end);
            return Some(Step {
                direction: ((ex - sx).signum(), (ey - sy).signum()),
                tile,
                pixel: self.center(tile),
                jump: true,
            });
        }
        None
    }
}

#[derive(Clone, Serialize, Deserialize)]
struct Sample(i8, i8, Color);

#[derive(Clone, Serialize, Deserialize)]
struct Landmark {
    samples: Vec<Sample>,
    jump: bool,
    // Initial camera-relative search center for a visible, selected tile.
    // Walked landmarks are already recorded under the player.
    #[serde(default)]
    anchor: Offset,
    #[serde(default)]
    residual: [f64; 2],
}

impl Landmark {
    fn valid(&self) -> bool {
        (-256..=256).contains(&self.anchor.0)
            && (-24..=24).contains(&self.anchor.1)
            && self.residual.iter().all(|d| d.abs() <= 0.5)
            && (MIN_SAMPLES..=100).contains(&self.samples.len())
            && self.samples.iter().all(|s| {
                i32::from(s.0).abs() <= SAMPLE_RADIUS && i32::from(s.1).abs() <= SAMPLE_RADIUS
            })
    }

    // Fit a translation of the recorded camera-relative landmark. If a
    // rotation, occlusion or repeated pattern makes the fit ambiguous, wait.
    fn locate(&self, view: &View, (cx, cy): Offset) -> Option<Offset> {
        // A sample coordinate is shared by hundreds of candidates. Resolve
        // rounding and the HUD margins once per axis, not per candidate pixel.
        const R: i32 = SAMPLE_RADIUS + SEARCH;
        let axis =
            |center: i32, size: usize, horizontal: bool| -> [Option<usize>; (2 * R + 1) as usize] {
                std::array::from_fn(|i| {
                    let p = (size as f64 / 2. + (center + i as i32 - R) as f64 * view.unit).round()
                        as i32;
                    let p = usize::try_from(p).ok()?;
                    (p * 10 >= size
                        && if horizontal {
                            p * 10 < size * 9
                        } else {
                            p * 6 < size * 5
                        })
                    .then_some(p / MINOR_PX)
                })
            };
        let columns = axis(cx, view.grid.width, true);
        let rows = axis(cy, view.grid.height, false);
        let mut candidates = Vec::with_capacity(((SEARCH * 2 + 1).pow(2)) as usize);
        let mut deltas = Vec::with_capacity(self.samples.len());
        for y in cy - SEARCH..=cy + SEARCH {
            for x in cx - SEARCH..=cx + SEARCH {
                deltas.clear();
                let mut total = 0;
                let mut masked = 0;
                for &Sample(a, b, c) in &self.samples {
                    let (px, py) = (a as i32 + x, b as i32 + y);
                    if px.abs().max(py.abs()) <= 3 {
                        continue;
                    }
                    let (Some(col), Some(row)) = (
                        columns[(px - cx + R) as usize],
                        rows[(py - cy + R) as usize],
                    ) else {
                        continue;
                    };
                    let i = row * view.columns + col;
                    if view.covered.get(i) == Some(&true) {
                        masked += 1;
                        continue;
                    }
                    let current = view.cells[i];
                    let delta: [i32; 3] = std::array::from_fn(|i| current[i] as i32 - c[i] as i32);
                    total += delta.iter().sum::<i32>().clamp(-96, 96);
                    deltas.push(delta);
                }
                // A pad can appear between registration and the first step.
                // Discount only known UI occlusion. A partial match still needs
                // independent evidence and must beat all competing positions.
                let count = self.samples.len();
                let visible = deltas.len();
                if visible * 2 < count
                    && (visible < MIN_SAMPLES
                        || visible * 4 < count
                        || visible * 2 < count - masked)
                {
                    continue;
                }
                let visible = visible as i32;
                // Compensate only a common change in light, never a separate
                // offset per pixel or channel. Preserve colour and contrast.
                let light = total / (3 * visible);
                let error: i32 = deltas
                    .iter()
                    .map(|d| d.iter().map(|v| (v - light).abs()).sum::<i32>().min(140))
                    .sum();
                let score = error / visible
                    + light.abs() / 3
                    + (self.samples.len() as i32 - visible) * 12 / self.samples.len() as i32;
                candidates.push((score, (x, y)));
            }
        }
        let &(score, p) = candidates.iter().min()?;
        if score > 51
            || candidates.iter().any(|&(other, q)| {
                other <= score + 5 && (p.0 - q.0).abs().max((p.1 - q.1).abs()) > 2
            })
        {
            return None;
        }
        Some(p)
    }
}

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct TileRoute {
    origin: String,
    marks: Vec<Landmark>,
}
pub(crate) struct Spawn(Landmark);
impl Spawn {
    pub fn matches(&self, rec: &Recording) -> bool {
        self.0
            .locate(&rec.origin, (0, 0))
            .is_some_and(|(x, y)| x.abs().max(y.abs()) <= SPAWN_DRIFT)
    }
}

impl TileRoute {
    pub fn spawn_reference(&self) -> Option<Spawn> {
        self.validate().ok()?;
        Some(Spawn(self.marks[0].clone()))
    }
    pub fn validate(&self) -> Result<(), &'static str> {
        if self.origin != VERSION
            || !(2..=MAX_MARKS).contains(&self.marks.len())
            || self.marks[0].anchor != (0, 0)
            || self.marks[0].jump
            || !self.marks.iter().all(Landmark::valid)
        {
            return Err(MISSING);
        }
        Ok(())
    }
    pub fn requires_jump(&self) -> bool {
        self.marks.iter().any(|m| m.jump)
    }
    pub fn len(&self) -> usize {
        self.marks.len()
    }
    pub fn available(value: &serde_json::Value) -> bool {
        value["origin"] == VERSION
            && value["marks"]
                .as_array()
                .is_some_and(|v| (2..=MAX_MARKS).contains(&v.len()))
    }
}

pub struct Recording {
    origin: View,
    marks: Vec<(f64, Landmark)>,
    current: Option<(f64, Landmark)>,
    last_seen: f64,
    missing_since: Option<f64>,
    pub target: Option<Point>,
    pub jumps: Vec<f64>,
}

impl Recording {
    pub fn begin(frame: &Frame<'_>, now: f64, controls: &[Rect]) -> Option<Self> {
        let mut view = View::read(frame)?;
        view.mask(controls);
        let mark = view.landmark((0, 0))?;
        view.ground()?;
        if mark.locate(&view, (0, 0))? != (0, 0) {
            return None;
        }
        Some(Self {
            origin: view,
            marks: vec![(now, mark)],
            current: None,
            last_seen: now,
            missing_since: None,
            target: None,
            jumps: vec![],
        })
    }
    pub fn has_recent_view(&self, now: f64) -> bool {
        self.missing_since.is_none() && !self.paused(now)
    }

    pub fn paused(&self, now: f64) -> bool {
        now - self.last_seen > PAUSE_AFTER
    }
    pub fn observation(&self) -> (usize, f64) {
        (
            self.marks.last().map_or(0, |(_, mark)| mark.samples.len()),
            self.last_seen,
        )
    }
    #[cfg(any(test, target_os = "android"))]
    pub fn resume_after_picker(&mut self, now: f64) {
        // The full-screen picker isn't a terrain observation. It cannot
        // repair a lost track or relabel an old position as a fresh one.
        if self.missing_since.is_none() {
            self.last_seen = now;
        }
    }
    fn at_spawn(&self) -> bool {
        self.marks.len() == 1 && self.current.is_none()
    }
    #[cfg(any(test, target_os = "android"))]
    pub fn select_spawn_tile(&mut self, p: Point) -> Result<(), &'static str> {
        if self.missing_since.is_some() {
            return Err(LOST);
        }
        if !self.at_spawn() {
            return Err("이미 이동했습니다. 목적지까지 걸어간 뒤 [도착]을 누르세요.");
        }
        // Validate before closing the Android record pad. A rejected tap
        // must leave the user free to choose another tile or walk there.
        self.selected_goal(p)?;
        self.target = Some(p);
        Ok(())
    }

    fn selected_goal(&self, p: Point) -> Result<Landmark, &'static str> {
        let (at, residual) = self.origin.relative(p);
        if at.0.abs().max(at.1.abs()) < 2 {
            return Err("캐릭터와 너무 가깝습니다. 목적지의 바닥을 선택하세요.");
        }
        if !self.origin.interior(at) {
            return Err("화면 가장자리는 선택할 수 없습니다. 직접 걸어가 도착을 누르세요.");
        }
        if self.origin.next(at, residual, &[], false).is_none() {
            return Err("화면 안에서 걸어서 닿을 수 있는 바닥 타일을 선택하세요.");
        }
        let mut goal = self.origin.landmark(at).ok_or(LOST)?;
        goal.residual = residual;
        if goal.locate(&self.origin, at) != Some(at) {
            return Err(LOST);
        }
        Ok(goal)
    }

    pub fn agrees(&self, other: &Self) -> bool {
        self.marks[0]
            .1
            .locate(&other.origin, (0, 0))
            .is_some_and(|(x, y)| x.abs().max(y.abs()) <= 1)
    }
    pub fn sample(
        &mut self,
        frame: &Frame<'_>,
        now: f64,
        controls: &[Rect],
    ) -> Result<(), &'static str> {
        // Always try this frame first. A slow capture or a short obstruction
        // must not reject the very frame that re-establishes the same track.
        let observation = View::read(frame).and_then(|mut view| {
            view.mask(controls);
            let offset = self.marks.last()?.1.locate(&view, (0, 0))?;
            Some((offset, view.landmark((0, 0))?))
        });
        let Some(((x, y), mark)) = observation else {
            if now - *self.missing_since.get_or_insert(now) >= RECOVER_FOR {
                return Err("12초 동안 지형을 찾지 못해 기록을 중단했습니다. 스폰에서 탑뷰와 줌을 다시 맞추세요.");
            }
            return Ok(());
        };
        self.missing_since = None;
        self.last_seen = now;
        let dist = x.abs().max(y.abs());
        if dist >= 2 {
            self.target = None;
        }
        self.current = None;
        if dist >= 5 {
            if self.marks.len() >= MAX_MARKS - 1 {
                return Err("경로가 너무 깁니다. 가까운 목적지를 지정하세요.");
            }
            self.marks.push((now, mark));
        } else if dist >= 2 {
            self.current = Some((now, mark));
        }
        Ok(())
    }

    pub fn finish(&self, now: f64) -> Result<TileRoute, &'static str> {
        if !self.has_recent_view(now) {
            return Err(LOST);
        }
        let mut marks = self.marks.clone();
        if let Some(p) = self.target.filter(|_| self.at_spawn()) {
            marks.push((now, self.selected_goal(p)?));
        } else {
            if let Some(last) = self.current.clone() {
                marks.push(last);
            }
            if marks.len() < 2 {
                return Err("이동이 확인되지 않았습니다. 목적지를 선택하거나 직접 걸어간 뒤 도착을 누르세요.");
            }
        }
        let mut previous = marks[0].0;
        for (at, mark) in marks.iter_mut().skip(1) {
            mark.jump = self.jumps.iter().any(|t| *t >= previous && *t < *at);
            previous = *at;
        }
        let route = TileRoute {
            origin: VERSION.into(),
            marks: marks.into_iter().map(|(_, m)| m).collect(),
        };
        route.validate()?;
        Ok(route)
    }
}

#[derive(Debug)]
pub struct Step {
    pub direction: Offset,
    pub tile: Tile,
    pub pixel: (usize, usize),
    pub jump: bool,
}

#[derive(Debug)]
pub enum Decision {
    Wait,
    Move(Step),
    Arrived,
}

pub struct Follower {
    route: TileRoute,
    index: usize,
    confirmed: bool,
    started: Option<f64>,
    valid_at: Option<f64>,
    last: Option<(Offset, Offset)>,
    hint: Option<Offset>,
    excluded: Vec<Offset>,
    jumped: bool,
    attempts: usize,
}
impl Follower {
    pub fn new(route: TileRoute) -> Result<Self, &'static str> {
        route.validate()?;
        Ok(Self {
            route,
            index: 0,
            confirmed: false,
            started: None,
            valid_at: None,
            last: None,
            hint: None,
            excluded: vec![],
            jumped: false,
            attempts: 0,
        })
    }
    pub fn progress(&self) -> (usize, usize) {
        (self.index, self.route.len() - 1)
    }
    pub fn observe(&mut self, frame: &Frame<'_>, now: f64) -> Result<Decision, &'static str> {
        if now - *self.started.get_or_insert(now) > 300. {
            return Err(STUCK);
        }
        let view = View::read(frame).ok_or(LOST)?;
        let goal = &self.route.marks[self.index];
        let Some(offset) = goal
            .locate(&view, self.hint.unwrap_or(goal.anchor))
            .filter(|_| view.ground().is_some())
        else {
            self.confirmed = false;
            if now - *self.valid_at.get_or_insert(now) > 3. {
                return Err(LOST);
            }
            return Ok(Decision::Wait);
        };
        self.valid_at = Some(now);
        self.hint = Some(offset);
        let distance = offset.0.abs().max(offset.1.abs());
        if self.index == 0 && distance > SPAWN_DRIFT {
            return Err("스폰 지형이 다릅니다. 카메라와 스폰 위치를 확인하세요.");
        }
        if distance <= 1
            || self.index == 0
            || view.goal_index(offset, goal.residual) == view.index((0, 0))
        {
            if !self.confirmed {
                self.confirmed = true;
                return Ok(Decision::Wait);
            }
            if self.index + 1 == self.route.len() {
                return Ok(Decision::Arrived);
            }
            self.index += 1;
            self.attempts = 0;
            self.confirmed = false;
            self.jumped = false;
            self.last = None;
            self.hint = None;
            self.excluded.clear();
            return Ok(Decision::Wait);
        }
        self.confirmed = false;
        if let Some((prev, dir)) = self.last {
            if prev == offset {
                if !self.excluded.contains(&dir) {
                    self.excluded.push(dir);
                }
            } else {
                self.excluded.clear();
            }
        }
        if self.attempts
            >= 24
                + goal
                    .anchor
                    .0
                    .unsigned_abs()
                    .max(goal.anchor.1.unsigned_abs()) as usize
            || self.excluded.len() >= 3
        {
            return Err(STUCK);
        }
        let step = view
            .next(
                offset,
                goal.residual,
                &self.excluded,
                goal.jump && !self.jumped,
            )
            .ok_or(STUCK)?;
        self.attempts += 1;
        self.jumped |= step.jump;
        self.last = Some((offset, step.direction));
        Ok(Decision::Move(step))
    }
}

#[cfg(test)]
pub(crate) fn fixture() -> serde_json::Value {
    let mark = Landmark {
        samples: (0..12).map(|i| Sample(i, 5, [20, 130, 50])).collect(),
        jump: false,
        anchor: (0, 0),
        residual: [0.; 2],
    };
    serde_json::to_value(TileRoute {
        origin: VERSION.into(),
        marks: vec![mark.clone(), mark],
    })
    .unwrap()
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    const W: usize = 1024;
    const H: usize = 768;
    pub(crate) fn terrain(shift: usize) -> Vec<u8> {
        // A moving viewport on a fixed non-periodic, two-toned surface.
        let mut bytes = vec![0; W * H * 4];
        for y in 0..H / MINOR_PX {
            for x in 0..W / MINOR_PX {
                let seed = ((x + shift + 137 * y) as u32).wrapping_mul(0x27d4eb2d);
                let bit = (seed ^ (seed >> 15)).wrapping_mul(0x85ebca6b) >> 31;
                let color = if bit == 0 {
                    [46, 130, 54, 255]
                } else {
                    [76, 160, 84, 255]
                };
                for dy in 0..MINOR_PX {
                    let start = ((y * MINOR_PX + dy) * W + x * MINOR_PX) * 4;
                    for c in bytes[start..start + MINOR_PX * 4].chunks_exact_mut(4) {
                        c.copy_from_slice(&color);
                    }
                }
            }
        }
        bytes
    }
    pub(crate) fn frame(bytes: &[u8]) -> Frame<'_> {
        Frame::new(bytes, W, H, W * 4, 4, false).unwrap()
    }
    fn nearby(start: &Frame<'_>) -> TileRoute {
        let mut rec = Recording::begin(start, 0., &[]).unwrap();
        rec.target = Some(Point(0.5 + 96. / W as f64, 0.5));
        rec.finish(0.5).unwrap()
    }

    #[test]
    fn near_goal_requires_spawn_and_two_observations_at_destination() {
        let bytes = terrain(0);
        let start = frame(&bytes);
        let mut f = Follower::new(nearby(&start)).unwrap();
        assert!(matches!(f.observe(&start, 0.), Ok(Decision::Wait)));
        assert!(matches!(f.observe(&start, 0.2), Ok(Decision::Wait)));
        let Decision::Move(step) = f.observe(&start, 0.4).unwrap() else {
            panic!()
        };
        assert_eq!(step.direction, (1, 0));
        assert_eq!(
            step.tile,
            Grid {
                width: W,
                height: H
            }
            .at(W / 2 + 16, H / 2)
            .unwrap()
        );
        let dest = terrain(6);
        assert!(matches!(f.observe(&frame(&dest), 0.9), Ok(Decision::Wait)));
        assert!(matches!(
            f.observe(&frame(&dest), 1.2),
            Ok(Decision::Arrived)
        ));
    }

    #[test]
    fn visible_goal_can_be_picked_beyond_the_per_frame_tracking_window() {
        let bytes = terrain(0);
        let start = frame(&bytes);
        let mut rec = Recording::begin(&start, 0., &[]).unwrap();
        rec.target = Some(Point(0.5 + 320. / W as f64, 0.5));
        let mut f = Follower::new(rec.finish(0.3).unwrap()).unwrap();
        f.observe(&start, 0.).unwrap();
        f.observe(&start, 0.2).unwrap();
        for shift in [0, 5, 10, 15] {
            assert!(matches!(
                f.observe(&frame(&terrain(shift)), 0.5 + shift as f64),
                Ok(Decision::Move(_))
            ));
        }
        let end = terrain(20);
        f.observe(&frame(&end), 20.5).unwrap();
        assert!(matches!(
            f.observe(&frame(&end), 21.),
            Ok(Decision::Arrived)
        ));
    }

    #[test]
    fn wall_blocks_diagonal_corner_and_jump_needs_valid_landing() {
        let bytes = terrain(0);
        let mut v = View::read(&frame(&bytes)).unwrap();
        let mid = v.index((0, 0)).unwrap();
        // A dark obstruction immediately beside the player is not part of the avatar.
        let previous = v.cells[mid + 1];
        v.cells[mid + 1] = [1, 1, 1];
        assert!(v.next((1, 0), [0.; 2], &[], false).is_none());
        v.cells[mid + 1] = previous;
        let water = [0, 5, 222];
        let col = mid % v.columns + 1;
        for y in 0..v.cells.len() / v.columns {
            v.cells[y * v.columns + col] = water;
        }
        assert!(v.next((6, 0), [0.; 2], &[], false).is_none());
        assert!(v.next((6, 0), [0.; 2], &[], true).unwrap().jump);
        assert!(v.next((1, 0), [0.; 2], &[], true).is_none());
        let gap = mid + 1 + v.columns * 3;
        v.cells[gap] = [46, 130, 54];
        let step = v.next((6, 0), [0.; 2], &[], false).unwrap();
        assert_eq!(step.direction, (0, 1));
        assert!(!step.jump);
    }

    #[test]
    fn no_fallback_for_wrong_spawn_or_missing_terrain_or_stuck_camera() {
        let bytes = terrain(0);
        let start = frame(&bytes);
        let route = nearby(&start);
        let blank = vec![0; W * H * 4];
        assert!(Recording::begin(&frame(&blank), 0., &[]).is_none());
        let mut f = Follower::new(route.clone()).unwrap();
        assert!(matches!(f.observe(&frame(&blank), 0.), Ok(Decision::Wait)));
        assert!(f.observe(&frame(&blank), 3.1).is_err());
        let other = terrain(7);
        let spawn = route.spawn_reference().unwrap();
        assert!(spawn.matches(&Recording::begin(&start, 0., &[]).unwrap()));
        assert!(!spawn.matches(&Recording::begin(&frame(&other), 0., &[]).unwrap()));
        assert!(Follower::new(route.clone())
            .unwrap()
            .observe(&frame(&other), 0.)
            .is_err());
        let mut f = Follower::new(route).unwrap();
        for t in 0..5 {
            f.observe(&start, t as f64).unwrap();
        }
        assert!(f.observe(&start, 5.).is_err());
    }

    #[test]
    fn recovery_uses_the_next_matching_frame_and_never_saves_an_unseen_goal() {
        let bytes = terrain(0);
        let start = frame(&bytes);
        let black = vec![0; W * H * 4];
        let blank = frame(&black);
        let goal = Point(0.5 + 96. / W as f64, 0.5);
        let mut rec = Recording::begin(&start, 0., &[]).unwrap();
        rec.select_spawn_tile(goal).unwrap();
        rec.sample(&blank, 0.2, &[]).unwrap();
        assert!(rec.finish(0.25).is_err());
        assert!(rec.paused(0.71));
        rec.resume_after_picker(1.);
        assert!(rec.paused(1.));
        assert!(rec.select_spawn_tile(goal).is_err());
        rec.sample(&blank, 3.01, &[]).unwrap();
        rec.sample(&start, 3.5, &[]).unwrap();
        assert!(!rec.paused(3.51));
        rec.resume_after_picker(25.);
        rec.select_spawn_tile(goal).unwrap();
        assert_eq!(rec.finish(25.1).unwrap().len(), 2);
        rec.sample(&frame(&terrain(3)), 25.2, &[]).unwrap();
        assert!(rec.target.is_none());
        assert!(rec.select_spawn_tile(goal).is_err());
        assert_eq!(rec.finish(25.3).unwrap().len(), 2);
        rec.sample(&blank, 26., &[]).unwrap();
        assert!(rec.sample(&blank, 38., &[]).unwrap_err().contains("12초"));
        assert!(rec.finish(38.).is_err());
    }

    #[test]
    fn dim_ground_still_needs_distinct_terrain() {
        let mut bytes = terrain(0);
        for pixel in bytes.chunks_exact_mut(4) {
            for channel in &mut pixel[..3] {
                *channel /= 3;
            }
        }
        let start = frame(&bytes);
        let mut rec = Recording::begin(&start, 0., &[]).unwrap();
        assert!(rec.agrees(&Recording::begin(&start, 0.1, &[]).unwrap()));
        let flat = vec![44; bytes.len()];
        assert!(Recording::begin(&frame(&flat), 0.2, &[]).is_none());
        rec.sample(&frame(&flat), 1., &[]).unwrap();
        assert!(rec.paused(1.));
        assert!(rec.finish(1.).is_err());
    }

    #[test]
    fn late_pad_preserves_a_unique_match_but_never_total_occlusion() {
        let bytes = terrain(0);
        let start = frame(&bytes);
        let mut rec = Recording::begin(&start, 0., &[]).unwrap();
        let controls = [Rect(0.12, 0.35, 0.46, 0.87), Rect(0.54, 0.35, 0.88, 0.87)];
        let mut view = View::read(&start).unwrap();
        view.mask(&controls);
        let samples = &rec.marks[0].1.samples;
        let visible = samples
            .iter()
            .filter(|s| view.sample((s.0.into(), s.1.into())).is_some())
            .count();
        assert!(visible >= MIN_SAMPLES && visible * 2 < samples.len());
        rec.sample(&start, 1., &controls).unwrap();
        assert!(rec.has_recent_view(1.));
        rec.sample(&start, 2., &[Rect(0., 0., 1., 1.)]).unwrap();
        assert!(rec.paused(2.));
        assert!(rec.sample(&start, 14., &[Rect(0., 0., 1., 1.)]).is_err());
    }

    #[test]
    fn controls_are_excluded_from_terrain_and_never_become_landmarks() {
        let bytes = terrain(0);
        let start = frame(&bytes);
        let panel = Rect(-0.1, -0.1, 0.2, 0.18);
        let mut rec = Recording::begin(&start, 0., &[panel]).unwrap();
        let controls = [
            panel,
            Rect(0.19, 0.44, 0.42, 0.81),
            Rect(0.62, 0.54, 0.74, 0.78),
        ];
        let mut view = View::read(&start).unwrap();
        view.mask(&controls);
        assert!(view.sample((-9, 6)).is_none());
        assert!(view.sample((0, -10)).is_some());
        let mark = view.landmark((0, 0)).unwrap();
        for Sample(x, y, _) in &mark.samples {
            assert!(view.sample((*x as i32, *y as i32)).is_some());
        }
        // Even with a delayed capture, partial coverage allows a unique match.
        rec.sample(&start, 4., &controls).unwrap();
        assert!(!rec.paused(4.));
        rec.sample(&start, 4.5, &[Rect(0., 0., 1., 1.)]).unwrap();
        assert!(rec.paused(5.));
        assert!(rec.finish(5.).is_err());
        rec.sample(&start, 5.1, &controls).unwrap();
        assert!(!rec.paused(5.1));
    }

    #[test]
    fn distant_walk_saves_only_new_landmarks_and_jump_hints() {
        let start = terrain(0);
        let mut rec = Recording::begin(&frame(&start), 0., &[]).unwrap();
        rec.sample(&frame(&start), 0.1, &[]).unwrap();
        assert!(rec.finish(0.2).is_err());
        rec.jumps.push(0.25);
        for (i, shift) in [3, 6, 9, 12, 12].into_iter().enumerate() {
            rec.sample(&frame(&terrain(shift)), 0.3 + i as f64 * 0.25, &[])
                .unwrap();
        }
        let route = rec.finish(1.4).unwrap();
        assert_eq!(route.len(), 3);
        assert!(route.marks[1].jump);
        assert!(!route.marks[2].jump);
        let json = serde_json::to_value(route).unwrap();
        assert!(json.get("ev").is_none() && json.get("len").is_none());
        assert!(rec.finish(2.5).is_err());
    }
    #[test]
    fn lighting_changes_preserve_position_but_a_different_spawn_is_rejected() {
        let start = terrain(0);
        let route = nearby(&frame(&start));
        let reference = route.spawn_reference().unwrap();
        for shift in [0, 3, 4, 7] {
            let mut bytes = terrain(shift);
            for pixel in bytes.chunks_exact_mut(4) {
                for channel in &mut pixel[..3] {
                    *channel -= 20;
                }
            }
            let dark = frame(&bytes);
            let rec = Recording::begin(&dark, 0., &[]).unwrap();
            assert_eq!(reference.matches(&rec), shift <= 4);
            let mut follower = Follower::new(route.clone()).unwrap();
            if shift > 4 {
                assert!(follower.observe(&dark, 0.).is_err());
                continue;
            }
            for t in [0., 0.2] {
                assert!(matches!(follower.observe(&dark, t), Ok(Decision::Wait)));
            }
            assert!(matches!(
                follower.observe(&dark, 0.4),
                Ok(Decision::Move(_))
            ));
            let mut walk = Recording::begin(&frame(&start), 0., &[]).unwrap();
            walk.sample(&dark, 0.9, &[]).unwrap();
            assert!(walk.has_recent_view(0.91));
        }
    }

    #[test]
    fn choosing_an_edge_or_the_avatar_does_not_end_the_walk() {
        let bytes = terrain(0);
        let mut rec = Recording::begin(&frame(&bytes), 0., &[]).unwrap();
        assert!(rec
            .select_spawn_tile(Point(0.5, 0.5))
            .unwrap_err()
            .contains("캐릭터"));
        assert!(rec
            .select_spawn_tile(Point(0.95, 0.5))
            .unwrap_err()
            .contains("가장자리"));
        assert!(rec.target.is_none());
        rec.select_spawn_tile(Point(0.59375, 0.5)).unwrap();
        assert_eq!(rec.finish(0.3).unwrap().len(), 2);
    }

    #[test]
    fn edge_cells_keep_their_native_bounds() {
        let (width, height) = (861, 479);
        let pixels = vec![64; width * height * 4];
        let v =
            View::read(&Frame::new(&pixels, width, height, width * 4, 4, false).unwrap()).unwrap();
        let last = v.tile(v.cells.len() - 1);
        assert_eq!(v.grid.at(width - 1, height - 1), Some(last));
        assert_eq!(v.center(last), (854, 471));
        assert!(v.next((0, 30), [0.; 2], &[], false).is_none());
        assert!(v.landmark((0, 0)).is_none());
    }

    fn pattern(w: usize, h: usize, dx: i32) -> Vec<u8> {
        let mut pixels = vec![0u8; w * h * 3];
        for y in 0..h {
            let b = ((y as i32 - h as i32 / 2) * 48 / (h as i32) + 192) / 3;
            for x in 0..w {
                let a = ((x as i32 - w as i32 / 2) * 48 / (h as i32) + dx + 192) / 3;
                let key = ((a + 173 * b) as u32).wrapping_mul(0x27d4eb2d);
                let c = (((key ^ (key >> 15)).wrapping_mul(0x85ebca6b) >> 30) as u8) * 12;
                let p = (y * w + x) * 3;
                pixels[p..p + 3].copy_from_slice(&[44 + c, 126 + c, 52 + c]);
            }
        }
        pixels
    }
    fn walk(w: usize, h: usize) -> Result<(), &'static str> {
        let bytes = pattern(w, h, 0);
        let view = Frame::new(&bytes, w, h, w * 3, 3, false).unwrap();
        let mut r = Recording::begin(&view, 0., &[]).ok_or("no spawn")?;
        // Check both sides of a native tile boundary, including the half-pixel
        // viewport centers of odd-sized windows.
        let x0 = (w / 2 + 100) / MINOR_PX * MINOR_PX;
        for x in [x0 - 1, x0] {
            let (at, sub) = r.origin.relative(Point((x as f64 + 0.5) / w as f64, 0.5));
            let i = r.origin.goal_index(at, sub).unwrap();
            assert_eq!(r.origin.tile(i), r.origin.grid.at(x, h / 2).unwrap());
        }
        r.target = Some(Point(0.5 + h as f64 / 8. / w as f64, 0.5));
        let route = r.finish(0.3)?;
        let mut f = Follower::new(route)?;
        let mut arrived = false;
        for (i, dx) in [0, 0, 0, 2, 4, 6, 6, 6].into_iter().enumerate() {
            let screen = pattern(w, h, dx);
            let fr = Frame::new(&screen, w, h, w * 3, 3, false).unwrap();
            let step = f.observe(&fr, i as f64 / 3.)?;
            match step {
                Decision::Move(s) if s.direction.0 != 1 => return Err("wrong direction"),
                Decision::Move(_) if i < 2 => return Err("early movement"),
                Decision::Arrived => {
                    arrived = true;
                    break;
                }
                _ => (),
            }
        }
        if !arrived {
            return Err("no arrival");
        }
        Ok(())
    }

    #[test]
    fn selected_tile_keeps_its_identity_and_direction_at_different_resolutions() {
        for (w, h) in [
            (1280, 720),
            (1920, 1080),
            (1365, 767),
            (1440, 900),
            (2340, 1080),
            (854, 480),
            (2560, 1440),
        ] {
            assert_eq!(walk(w, h), Ok(()), "{w}x{h}");
        }
    }
}
