//! Short, observed movements in a top-down view. Stored routes contain only
//! visual landmarks, never an executable sequence of input timings.
use crate::tiles::{Grid, Tile, MAJOR_PX, MINOR_PX};
use crate::vision::{Frame, Point};
use serde::{Deserialize, Serialize};
use std::cmp::Reverse;
use std::collections::BinaryHeap;

const VERSION: &str = "spawn-tiles-v1";
const MAX_MARKS: usize = 160;
const RADIUS: i32 = 19;
const SEARCH: i32 = 12;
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
            unit: height as f64 / 48.,
        })
    }

    fn relative(&self, p: Point) -> Offset {
        let (w, h) = (self.grid.width, self.grid.height);
        let x = ((p.0 * w as f64) as usize).min(w - 1);
        let y = ((p.1 * h as f64) as usize).min(h - 1);
        let (px, py) = self.center(self.grid.at(x, y).unwrap());
        (
            ((px as f64 - w as f64 / 2.) / self.unit).floor() as i32,
            ((py as f64 - h as f64 / 2.) / self.unit).floor() as i32,
        )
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
        self.index(offset).map(|i| self.cells[i])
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
        let mut samples = Vec::new();
        for y in (-RADIUS..=RADIUS - 3).step_by(4) {
            for x in (-RADIUS..=RADIUS).step_by(4) {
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
                        if contrast >= 40
                            && best.as_ref().is_none_or(|(score, _)| contrast > *score)
                        {
                            best = Some((
                                contrast,
                                Sample((a - anchor.0) as i8, (b - anchor.1) as i8, c),
                            ));
                        }
                    }
                }
                if let Some((_, sample)) = best {
                    samples.push(sample);
                }
            }
        }
        let mark = Landmark {
            samples,
            jump: false,
            anchor,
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
    fn next(&self, target: Offset, excluded: &[Offset], jump: bool) -> Option<Step> {
        let start = self.index((0, 0))?;
        let end = self.index(target)?;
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
}

impl Landmark {
    fn valid(&self) -> bool {
        (-256..=256).contains(&self.anchor.0)
            && (-24..=24).contains(&self.anchor.1)
            && (10..=100).contains(&self.samples.len())
            && self
                .samples
                .iter()
                .all(|s| i32::from(s.0).abs() <= 36 && i32::from(s.1).abs() <= 36)
    }

    // Fit a translation of the recorded camera-relative landmark. If a
    // rotation, occlusion or repeated pattern makes the fit ambiguous, wait.
    fn locate(&self, view: &View, (cx, cy): Offset) -> Option<Offset> {
        let mut candidates = Vec::new();
        for y in cy - SEARCH..=cy + SEARCH {
            for x in cx - SEARCH..=cx + SEARCH {
                let mut error = 0;
                let mut visible = 0;
                for &Sample(a, b, c) in &self.samples {
                    let p = (a as i32 + x, b as i32 + y);
                    if !view.interior(p) || p.0.abs().max(p.1.abs()) <= 3 {
                        continue;
                    }
                    if let Some(current) = view.sample(p) {
                        visible += 1;
                        error += distance(current, c).min(140) as i32;
                    }
                }
                if visible * 2 < self.samples.len() as i32 {
                    continue;
                }
                let score = error / visible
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
            .is_some_and(|(x, y)| x.abs().max(y.abs()) <= 3)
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
    pub target: Option<Point>,
    pub jumps: Vec<f64>,
}

impl Recording {
    pub fn begin(frame: &Frame<'_>, now: f64) -> Option<Self> {
        let view = View::read(frame)?;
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
            target: None,
            jumps: vec![],
        })
    }
    #[cfg(target_os = "android")]
    pub fn resume_after_picker(&mut self, now: f64) {
        self.last_seen = now;
    }
    pub fn agrees(&self, other: &Self) -> bool {
        self.marks[0]
            .1
            .locate(&other.origin, (0, 0))
            .is_some_and(|(x, y)| x.abs().max(y.abs()) <= 1)
    }
    pub fn sample(&mut self, frame: &Frame<'_>, now: f64) -> Result<(), &'static str> {
        if now - self.last_seen > 3. {
            return Err(LOST);
        }
        let Some(view) = View::read(frame) else {
            return Ok(());
        };
        let Some((x, y)) = self.marks.last().unwrap().1.locate(&view, (0, 0)) else {
            return Ok(());
        };
        let Some(mark) = view.landmark((0, 0)) else {
            return Ok(());
        };
        self.last_seen = now;
        let dist = x.abs().max(y.abs());
        self.current = (2..5).contains(&dist).then(|| (now, mark.clone()));
        if dist >= 5 {
            if self.marks.len() >= MAX_MARKS - 1 {
                return Err("경로가 너무 깁니다. 가까운 목적지를 지정하세요.");
            }
            self.marks.push((now, mark));
        }
        Ok(())
    }

    pub fn finish(&self, now: f64) -> Result<TileRoute, &'static str> {
        let mut marks = self.marks.clone();
        if let Some(p) = self.target.filter(|_| marks.len() == 1) {
            let at = self.origin.relative(p);
            let dist = at.0.abs().max(at.1.abs());
            if dist < 2 || self.origin.next(at, &[], false).is_none() {
                return Err("화면 안에서 걸어서 닿을 수 있는 바닥 타일을 선택하세요.");
            }
            let goal = self.origin.landmark(at).ok_or(LOST)?;
            if goal.locate(&self.origin, at) != Some(at) {
                return Err(LOST);
            }
            marks.push((now, goal));
        } else {
            if now - self.last_seen > 0.7 {
                return Err(LOST);
            }
            if let Some(last) = self.current.clone() {
                marks.push(last);
            }
            if marks.len() < 2 {
                return Err(MISSING);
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
        if self.index == 0 && distance > 3 {
            return Err("스폰 지형이 다릅니다. 카메라와 스폰 위치를 확인하세요.");
        }
        if distance <= 1 || self.index == 0 || view.index(offset) == view.index((0, 0)) {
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
            .next(offset, &self.excluded, goal.jump && !self.jumped)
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
    };
    serde_json::to_value(TileRoute {
        origin: VERSION.into(),
        marks: vec![mark.clone(), mark],
    })
    .unwrap()
}

#[cfg(test)]
mod tests {
    use super::*;
    const W: usize = 1024;
    const H: usize = 768;
    fn terrain(shift: usize) -> Vec<u8> {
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
    fn frame(bytes: &[u8]) -> Frame<'_> {
        Frame::new(bytes, W, H, W * 4, 4, false).unwrap()
    }
    fn nearby(start: &Frame<'_>) -> TileRoute {
        let mut rec = Recording::begin(start, 0.).unwrap();
        rec.target = Some(Point(0.5 + 96. / W as f64, 0.5));
        rec.finish(1.).unwrap()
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
        let mut rec = Recording::begin(&start, 0.).unwrap();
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
        assert!(v.next((1, 0), &[], false).is_none());
        v.cells[mid + 1] = previous;
        let water = [0, 5, 222];
        let col = mid % v.columns + 1;
        for y in 0..v.cells.len() / v.columns {
            v.cells[y * v.columns + col] = water;
        }
        assert!(v.next((6, 0), &[], false).is_none());
        assert!(v.next((6, 0), &[], true).unwrap().jump);
        assert!(v.next((1, 0), &[], true).is_none());
        let gap = mid + 1 + v.columns * 3;
        v.cells[gap] = [46, 130, 54];
        let step = v.next((6, 0), &[], false).unwrap();
        assert_eq!(step.direction, (0, 1));
        assert!(!step.jump);
    }

    #[test]
    fn no_fallback_for_wrong_spawn_or_missing_terrain_or_stuck_camera() {
        let bytes = terrain(0);
        let start = frame(&bytes);
        let route = nearby(&start);
        let blank = vec![0; W * H * 4];
        assert!(Recording::begin(&frame(&blank), 0.).is_none());
        let mut f = Follower::new(route.clone()).unwrap();
        assert!(matches!(f.observe(&frame(&blank), 0.), Ok(Decision::Wait)));
        assert!(f.observe(&frame(&blank), 3.1).is_err());
        let other = terrain(7);
        let spawn = route.spawn_reference().unwrap();
        assert!(spawn.matches(&Recording::begin(&start, 0.).unwrap()));
        assert!(!spawn.matches(&Recording::begin(&frame(&other), 0.).unwrap()));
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
    fn distant_walk_saves_only_new_landmarks_and_jump_hints() {
        let start = terrain(0);
        let mut rec = Recording::begin(&frame(&start), 0.).unwrap();
        rec.sample(&frame(&start), 0.1).unwrap();
        assert!(rec.finish(0.2).is_err());
        rec.jumps.push(0.25);
        for (i, shift) in [3, 6, 9, 12, 12].into_iter().enumerate() {
            rec.sample(&frame(&terrain(shift)), 0.3 + i as f64 * 0.25)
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
    fn edge_cells_keep_their_native_bounds() {
        let (width, height) = (861, 479);
        let pixels = vec![64; width * height * 4];
        let v =
            View::read(&Frame::new(&pixels, width, height, width * 4, 4, false).unwrap()).unwrap();
        let last = v.tile(v.cells.len() - 1);
        assert_eq!(v.grid.at(width - 1, height - 1), Some(last));
        assert_eq!(v.center(last), (854, 471));
        assert!(v.next((0, 30), &[], false).is_none());
        assert!(v.landmark((0, 0)).is_none());
    }
}
