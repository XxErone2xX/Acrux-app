//! Spawn-relative navigation. A route is a polyline on a signed, logical
//! ground grid, never a screenshot, a set of RGB samples or an observed pose.
//! The control model is the same for keyboard and full-deflection joysticks.
use serde::{Deserialize, Serialize};
use serde_json::Value;

#[cfg(desktop)]
pub(crate) mod desktop;
pub(crate) mod learning;
pub(crate) mod shortcut;
pub(crate) mod terrain;

pub(crate) const VERSION: &str = "spawn-tiles-v2";
pub(crate) const RECORD_LIMIT: f64 = 300.;
const MAX_LEGS: usize = 4096;
const MAX_US: u64 = RECORD_LIMIT as u64 * 1_000_000;
const ONE: i64 = 1_000_000; // millionths of a minor tile
const PER_MAJOR: i64 = 8;
const UNITS_PER_US: f64 = PER_MAJOR as f64; // At 100%, a second of full-speed movement is one major tile.
const RANGE: i64 = MAX_US as i64 * PER_MAJOR;
const INVALID: &str = "스폰 기준 타일 경로를 다시 기록하세요.";
const TOO_LONG: &str = "기록할 수 있는 경로 길이를 초과했습니다. 5분 안에 다시 기록하세요.";
const NO_MOVE: &str = "방향 입력이 없습니다. 스폰에서 직접 걸어간 뒤 도착을 누르세요.";
const TIMING: &str = "이동 입력 시각을 확인하지 못했습니다. 길을 다시 기록하세요.";

// The fallback keeps a v1 route intact during unrelated saves. In particular,
// landmark anchors in v1 were *search windows*, not walkable coordinates.
#[derive(Clone, Serialize, Deserialize)]
#[serde(untagged)]
pub(crate) enum TileRoute {
    Grid(Path),
    Previous(Value),
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Path {
    origin: String,
    legs: Vec<Leg>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct Leg {
    // Absolute endpoints. Time is stored only when stationary, e.g. a
    // deliberate wait for a platform or a jump in place.
    x: i64,
    y: i64,
    jump: bool,
    #[serde(default, skip_serializing_if = "zero")]
    hold_us: u32,
}

fn zero(n: &u32) -> bool {
    *n == 0
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Input {
    pub x: i8,
    pub y: i8,
    pub jump: bool,
}

impl Input {
    pub fn keys(keys: &[u16]) -> Self {
        let down = |k| i8::from(keys.contains(&k));
        Self {
            x: down(0x44) - down(0x41),
            y: down(0x53) - down(0x57),
            jump: keys.contains(&0x20),
        }
    }

    fn moving(self) -> bool {
        self.x != 0 || self.y != 0
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Segment {
    pub input: Input,
    pub end_us: u32,
    x: i64,
    y: i64,
}

impl Segment {
    pub fn log(&self, index: usize, count: usize) -> String {
        let (column, row) = (self.x.div_euclid(ONE), self.y.div_euclid(ONE));
        let major = (column.div_euclid(PER_MAJOR), row.div_euclid(PER_MAJOR));
        let minor = row.rem_euclid(PER_MAJOR) * PER_MAJOR + column.rem_euclid(PER_MAJOR) + 1;
        format!(
            "스폰 경로 {index}/{count} · 목표 ({:.4}, {:.4}) · 메이저 ({}, {}) / 마이너 {minor} · 방향 ({}, {}){} · 누적 {}µs",
            self.x as f64 / ONE as f64, self.y as f64 / ONE as f64, major.0, major.1,
            self.input.x, self.input.y, if self.input.jump { " · 점프" } else { "" }, self.end_us
        )
    }
}

impl TileRoute {
    fn legs(&self) -> Result<&[Leg], &'static str> {
        match self {
            Self::Grid(path)
                if path.origin == VERSION && (1..=MAX_LEGS).contains(&path.legs.len()) =>
            {
                Ok(&path.legs)
            }
            _ => Err(INVALID),
        }
    }

    pub fn len(&self) -> usize {
        self.legs().map_or(0, <[Leg]>::len)
    }

    pub fn available(value: &Value) -> bool {
        value["origin"] == VERSION
            && value["legs"]
                .as_array()
                .is_some_and(|items| (1..=MAX_LEGS).contains(&items.len()))
            && Path::deserialize(value).is_ok_and(|p| Self::Grid(p).validate().is_ok())
    }

    pub fn validate(&self) -> Result<(), &'static str> {
        self.compile(100., |_| {})
    }

    pub fn plan(&self, percent: f64) -> Result<Vec<Segment>, &'static str> {
        let mut segments = Vec::with_capacity(self.len());
        self.compile(percent, |seg| segments.push(seg))?;
        Ok(segments)
    }

    fn compile(&self, percent: f64, mut emit: impl FnMut(Segment)) -> Result<(), &'static str> {
        if !(50.0..=150.0).contains(&percent) {
            return Err("이동 거리 보정은 50~150%로 설정하세요.");
        }
        let legs = self.legs()?;
        let mut prev = (0, 0);
        let mut walked = 0u64;
        let mut held = 0u64;
        let mut end = 0u32;
        for (
            i,
            &Leg {
                x,
                y,
                jump,
                hold_us,
            },
        ) in legs.iter().enumerate()
        {
            if !(-RANGE..=RANGE).contains(&x) || !(-RANGE..=RANGE).contains(&y) {
                return Err(INVALID);
            }
            let (dx, dy) = (x - prev.0, y - prev.1);
            let input = Input {
                x: dx.signum() as i8,
                y: dy.signum() as i8,
                jump,
            };
            if input.moving() {
                // Eight-way inputs only. Rounding two absolute endpoints costs
                // at most one unit per axis. Don't approximate a forged turn.
                if hold_us != 0 || (dx != 0 && dy != 0 && (dx.abs() - dy.abs()).abs() > 2) {
                    return Err(INVALID);
                }
                walked += ((dx as f64).hypot(dy as f64) / UNITS_PER_US).round() as u64;
            } else {
                if hold_us == 0 || (!jump && (i == 0 || i + 1 == legs.len())) {
                    return Err(INVALID);
                }
                held += u64::from(hold_us);
            }
            if walked + held > MAX_US {
                return Err(TOO_LONG);
            }
            // Round the cumulative distance once per deadline. No rounding
            // of individual legs to a whole tile, frame, tick or millisecond.
            let next = held as u32 + (walked as f64 * percent / 100.).round() as u32;
            if next <= end {
                return Err(INVALID);
            }
            emit(Segment {
                input,
                end_us: next,
                x,
                y,
            });
            prev = (x, y);
            end = next;
        }
        if walked == 0 {
            return Err(NO_MOVE);
        }
        Ok(())
    }
}

#[derive(Default)]
pub(crate) struct Recording {
    legs: Vec<Leg>,
    // Never feed rounded positions back into the integrator.
    x: f64,
    y: f64,
    input: Input,
    since: u64,
    last: u64,
    suspended: Option<u64>,
    error: Option<&'static str>,
}

impl Recording {
    pub fn error(&self) -> Option<&'static str> {
        self.error
    }

    // Record the release exactly once. Time in another window must not
    // turn into a wait in the middle of a route if the user returns.
    pub fn suspend(&mut self, at_us: u64) {
        if self.suspended.is_none() {
            self.sample(Input::default(), at_us);
            self.suspended = Some(at_us);
        }
    }

    pub fn sample(&mut self, input: Input, at_us: u64) {
        if self.error.is_some() {
            return;
        }
        if at_us < self.last || !(-1..=1).contains(&input.x) || !(-1..=1).contains(&input.y) {
            self.error = Some(TIMING);
            return;
        }
        if let Some(paused) = self.suspended.take() {
            self.since += at_us - paused;
        }
        self.last = at_us;
        if input == self.input {
            return;
        }
        let duration = at_us - self.since;
        if duration != 0 && (self.input != Input::default() || !self.legs.is_empty()) {
            if self.legs.len() == MAX_LEGS || duration > MAX_US {
                self.error = Some(TOO_LONG);
                return;
            }
            let (dx, dy) = (f64::from(self.input.x), f64::from(self.input.y));
            let moving = self.input.moving();
            if moving {
                let distance = duration as f64 * UNITS_PER_US / dx.hypot(dy);
                self.x += dx * distance;
                self.y += dy * distance;
            }
            self.legs.push(Leg {
                x: self.x.round() as i64,
                y: self.y.round() as i64,
                jump: self.input.jump,
                hold_us: if moving { 0 } else { duration as u32 },
            });
        }
        self.input = input;
        self.since = at_us;
    }

    pub fn finish(&self) -> Result<TileRoute, &'static str> {
        if let Some(e) = self.error {
            return Err(e);
        }
        if self.input != Input::default() {
            return Err("이동과 점프를 멈춘 뒤 도착을 누르세요.");
        }
        if self.legs.is_empty() {
            return Err(NO_MOVE);
        }
        let route = TileRoute::Grid(Path {
            origin: VERSION.into(),
            legs: self.legs.clone(),
        });
        route.validate()?;
        Ok(route)
    }
}

#[cfg(test)]
pub(crate) fn fixture() -> Value {
    serde_json::json!({"origin":VERSION,"legs":[
        {"x":0,"y":-8000000,"jump":false},
        {"x":2000000,"y":-8000000,"jump":false}
    ]})
}

#[cfg(test)]
mod tests;
