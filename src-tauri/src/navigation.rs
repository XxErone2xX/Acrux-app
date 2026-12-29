use crate::ocr::Word;
use crate::trail::learning::Goal;
use crate::trail::shortcut::Shortcut;
use crate::vision::{Frame, Point, Rect};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, VecDeque};
use std::sync::Arc;

use crate::trail::{Input, Recording, Segment, TileRoute, RECORD_LIMIT};

const RESET: [&str; 3] = ["menu_btn", "reset_btn", "reset_confirm"];
pub const SELL: [&str; 6] = [
    "dialog_pos",
    "sell_fish_pos",
    "first_fish_pos",
    "sell_all_pos",
    "confirm_sell_pos",
    "shop_close_pos",
];

#[derive(Clone, Copy, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Place {
    Fish,
    Sell,
}

#[derive(Clone, Copy, Deserialize, Serialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Options {
    pub use_move: bool,
    pub use_sell: bool,
    pub(crate) reset_wait: f64,
    walk_percent: f64,
    // Kept for profiles that also run an older alpha.
    tilt: u32,
    zoom: u32,
    margin: f64,
    sell_max: u32,
    sell_delay: f64,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            use_move: cfg!(target_os = "android"),
            use_sell: cfg!(target_os = "android"),
            reset_wait: 3.5,
            walk_percent: 100.,
            tilt: 3,
            zoom: 4,
            margin: 0.3,
            sell_max: 100,
            sell_delay: 0.0,
        }
    }
}

impl Options {
    pub fn validate(self) -> Result<Self, &'static str> {
        if !(0.5..=30.0).contains(&self.reset_wait)
            || !(50.0..=150.0).contains(&self.walk_percent)
            || !(0.0..=5.0).contains(&self.margin)
            || !(1..=500).contains(&self.sell_max)
            || !(0.0..=5.0).contains(&self.sell_delay)
        {
            return Err("이동 · 판매 설정의 범위를 확인하세요.");
        }
        Ok(Self {
            use_move: cfg!(target_os = "android") || self.use_move,
            use_sell: cfg!(target_os = "android") || self.use_sell,
            ..self
        })
    }
}

#[derive(Clone, Default, Deserialize, Serialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Navigation {
    pub options: Options,
    pub positions: BTreeMap<String, Point>,
    pub fish_path: Option<TileRoute>,
    pub sell_path: Option<TileRoute>,
    // Preserve pre-tiles settings when saving an unrelated preference. They
    // have no spawn reference, so they are never considered executable.
    pub fish: Vec<serde_json::Value>,
    pub sell: Vec<serde_json::Value>,
    pub fish_trace: Vec<serde_json::Value>,
    pub sell_trace: Vec<serde_json::Value>,
    #[serde(skip)]
    pub desktop: Option<DesktopMove>,
}

impl Navigation {
    pub fn path(&self, place: Place) -> Option<&TileRoute> {
        match place {
            Place::Fish => self.fish_path.as_ref(),
            Place::Sell => self.sell_path.as_ref(),
        }
    }

    pub fn set_path(&mut self, place: Place, route: Option<TileRoute>) {
        match place {
            Place::Fish => {
                self.fish.clear();
                self.fish_trace.clear();
                self.fish_path = route;
            }
            Place::Sell => {
                self.sell.clear();
                self.sell_trace.clear();
                self.sell_path = route;
            }
        }
    }

    pub fn route_parts(&self, place: Place) -> usize {
        self.path(place)
            .filter(|r| r.validate().is_ok())
            .map_or(0, TileRoute::len)
    }

    fn points(&self, keys: &[&str]) -> Option<Vec<Point>> {
        keys.iter()
            .map(|key| self.positions.get(*key).copied())
            .collect()
    }

    pub fn set_point(&mut self, key: &str, point: Point) -> Result<(), &'static str> {
        let allowed = RESET.contains(&key)
            || SELL.contains(&key)
            || [
                "stick_center",
                "stick_edge",
                "jump_btn",
                "talk_btn",
                "game_menu",
                "private_server_commands",
                "inventory_pos",
                "items_pos",
                "search_pos",
                "item_pos",
                "amount_pos",
                "use_pos",
                "item_ocr_a",
                "item_ocr_b",
                "ps_menu_close",
                "ps_panel_close",
            ]
            .contains(&key);
        if !allowed || !(0.0..1.0).contains(&point.0) || !(0.0..1.0).contains(&point.1) {
            return Err("저장할 위치를 확인하세요.");
        }
        if key == "stick_center" {
            self.positions.remove("stick_edge");
        }
        self.positions.insert(key.into(), point);
        Ok(())
    }

    fn stick(&self, x: i8, y: i8, ms: u32, jump: bool) -> Result<Motion, &'static str> {
        let center = *self
            .positions
            .get("stick_center")
            .ok_or("조이스틱 가운데를 먼저 지정하세요.")?;
        let edge = *self
            .positions
            .get("stick_edge")
            .ok_or("조이스틱 가장자리를 먼저 지정하세요.")?;
        if (center.0 - edge.0).hypot(center.1 - edge.1) < 0.004 {
            return Err("조이스틱 가운데와 가장자리를 다시 지정하세요.");
        }
        let jump = if jump {
            Some(
                *self
                    .positions
                    .get("jump_btn")
                    .ok_or("점프 버튼을 먼저 지정하세요.")?,
            )
        } else {
            None
        };
        Ok(Motion::Stick {
            center,
            edge,
            x,
            y,
            jump,
            ms,
        })
    }

    // Reset + a configurable loading delay define the logical origin. No
    // camera gestures or checks of spawn pixels are part of this contract.
    fn spawn(&self, steps: &mut VecDeque<Step>) -> Result<(), &'static str> {
        if let Some(desktop) = &self.desktop {
            steps.push_back(Step::Wait(0.2));
            key(steps, &[0x1b], 40, 0.5);
            key(steps, &[0x52], 40, 0.5);
            key(steps, &[0x0d], 40, desktop.reset_wait.max(0.5));
        } else {
            let reset = self
                .points(&RESET)
                .ok_or("스폰 재설정용 메뉴 · 재설정 · 확인 위치를 지정하세요.")?;
            for (point, wait) in reset.into_iter().zip([0.8, 0.8, self.options.reset_wait]) {
                tap(steps, point, wait);
            }
        }
        Ok(())
    }

    fn follow(
        &self,
        route: Option<&TileRoute>,
        steps: &mut VecDeque<Step>,
        goal: Goal,
    ) -> Result<(), &'static str> {
        let path = route.ok_or("스폰에서 출발하는 타일 경로를 먼저 지정하세요.")?;
        let percent = self
            .desktop
            .as_ref()
            .map_or(self.options.walk_percent, |d| d.walk_percent);
        let plan = path.plan(percent)?;
        let stick = if self.desktop.is_some() {
            None
        } else {
            let jumping = plan.iter().any(|s| s.input.jump);
            let Motion::Stick {
                center, edge, jump, ..
            } = self.stick(0, -1, 1, jumping)?
            else {
                unreachable!()
            };
            Some(Stick {
                center,
                edge,
                jump: jump.or_else(|| self.positions.get("jump_btn").copied()),
            })
        };
        self.spawn(steps)?;
        steps.push_back(Step::Follow(plan, stick, goal, percent));
        steps.push_back(Step::Wait(
            self.desktop
                .as_ref()
                .map_or(self.options.margin, |d| d.margin),
        ));
        Ok(())
    }

    fn walk(&self, place: Place, steps: &mut VecDeque<Step>) -> Result<(), &'static str> {
        let route = if let Some(desktop) = &self.desktop {
            let key = match place {
                Place::Fish => "fish_spot",
                Place::Sell => "sell_spot",
            };
            desktop
                .places
                .iter()
                .find(|p| p.key == key)
                .and_then(|p| p.route.as_ref())
        } else {
            self.path(place)
        };
        if route.is_none() {
            return Err(match place {
                Place::Fish => "낚시 장소의 길을 먼저 기록하세요.",
                Place::Sell => "물고기 판매 장소의 길을 먼저 기록하세요.",
            });
        }
        self.follow(
            route,
            steps,
            match place {
                Place::Fish => Goal::Fish,
                Place::Sell => Goal::Shop,
            },
        )
    }

    pub fn desktop_move_place(&self, index: usize, now: f64) -> Result<Job, &'static str> {
        let place = self
            .desktop
            .as_ref()
            .and_then(|d| d.places.get(index))
            .ok_or("이동할 장소를 찾을 수 없습니다.")?;
        let mut job = Job::new(Task::Navigate, now, false);
        let goal = match place.key.as_str() {
            "fish_spot" => Goal::Fish,
            "sell_spot" => Goal::Shop,
            _ => Goal::Place(index),
        };
        self.follow(place.route.as_ref(), &mut job.steps, goal)?;
        Ok(job)
    }

    pub fn desktop_record(&self, index: usize, now: f64) -> Result<Job, &'static str> {
        let places = &self
            .desktop
            .as_ref()
            .ok_or("길을 기록할 장소를 찾을 수 없습니다.")?
            .places;
        places
            .get(index)
            .ok_or("길을 기록할 장소를 찾을 수 없습니다.")?;
        let mut job = Job::new(Task::RecordPlace, now, false);
        self.spawn(&mut job.steps)?;
        job.steps.push_back(Step::Register);
        job.desktop_record = Some(index);
        Ok(job)
    }

    pub fn job(&self, action: Task, now: f64, resume: bool) -> Result<Job, &'static str> {
        let mut steps = VecDeque::new();
        let mut job = Job::new(action, now, resume);
        match action {
            Task::RecordPlace | Task::Navigate => return Err("이동할 장소를 선택하세요."),
            Task::Fish | Task::Shop => {
                self.walk(
                    if action == Task::Fish {
                        Place::Fish
                    } else {
                        Place::Sell
                    },
                    &mut steps,
                )?;
            }
            Task::RecordFish | Task::RecordSell => {
                self.stick(0, -1, 1, false)?;
                self.spawn(&mut steps)?;
                steps.push_back(Step::Register);
            }
            Task::StickTest => {
                for (x, y) in [(0, -1), (-1, 0), (0, 1), (1, 0)] {
                    steps.push_back(Step::Input(self.stick(x, y, 800, false)?, 0.4));
                }
            }
            Task::JumpTest => {
                let point = *self
                    .positions
                    .get("jump_btn")
                    .ok_or("점프 버튼을 먼저 지정하세요.")?;
                tap(&mut steps, point, 0.5);
                steps.push_back(Step::Input(self.stick(0, -1, 600, true)?, 0.0));
            }
            Task::CalibrateSale => {
                job.deadline = now + 120.;
                job.sale_draft = Some(self.positions.clone());
                steps.push_back(Step::Check(Check::Calibrate(CalibrationStage::Dialog)));
            }
            Task::Sell => {
                let [dialog, sell_fish, first, all, confirm, close]: [Point; 6] = self
                    .points(&SELL)
                    .ok_or("판매 메뉴에서 판매 위치 6개를 먼저 지정하세요.")?
                    .try_into()
                    .unwrap();
                let mut back = VecDeque::new();
                self.walk(Place::Fish, &mut back)?;
                self.walk(Place::Sell, &mut steps)?;
                if self.desktop.is_some() {
                    key(&mut steps, &[0x45], 40, 0.35);
                } else {
                    let talk = *self
                        .positions
                        .get("talk_btn")
                        .ok_or("대화 버튼을 먼저 지정하세요.")?;
                    tap(&mut steps, talk, 0.35);
                }
                steps.push_back(Step::Check(Check::Dialog(0)));
                job.sale = Some(Sale {
                    dialog,
                    sell_fish,
                    first,
                    all,
                    confirm,
                    close,
                    back,
                    delay: self.options.sell_delay,
                    max: self.options.sell_max,
                    sold: 0,
                    ocr_at: f64::NEG_INFINITY,
                    before_shop: None,
                });
            }
        }
        job.steps = steps;
        Ok(job)
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Task {
    Navigate,
    RecordPlace,
    Fish,
    Shop,
    RecordFish,
    RecordSell,
    StickTest,
    JumpTest,
    Sell,
    CalibrateSale,
}

impl Task {
    pub fn needs_capture(self) -> bool {
        matches!(self, Self::Sell | Self::CalibrateSale)
    }

    #[cfg(target_os = "android")]
    pub fn record(self) -> Option<Place> {
        match self {
            Self::RecordFish => Some(Place::Fish),
            Self::RecordSell => Some(Place::Sell),
            _ => None,
        }
    }
}

#[derive(Clone)]
pub enum Motion {
    Tap(Point, u32),
    Keys(&'static [u16], u32),
    Walk(Arc<[Segment]>, Option<Stick>),
    Stick {
        center: Point,
        edge: Point,
        x: i8,
        y: i8,
        jump: Option<Point>,
        ms: u32,
    },
}

impl Motion {
    fn seconds(&self) -> f64 {
        f64::from(match self {
            Self::Tap(_, ms) | Self::Stick { ms, .. } => *ms,
            Self::Keys(_, ms) => *ms,
            // A walk is acknowledged by the driver, not a guessed duration.
            Self::Walk(..) => 0,
        }) / 1000.0
    }
}

#[derive(Clone, Copy)]
pub(crate) struct Stick {
    pub center: Point,
    pub edge: Point,
    pub jump: Option<Point>,
}

enum Step {
    Input(Motion, f64),
    Wait(f64),
    Check(Check),
    Register,
    Follow(Vec<Segment>, Option<Stick>, Goal, f64),
}
#[derive(Clone, Copy)]
enum Check {
    Dialog(u8),
    Shop(u8),
    Before,
    Confirm { before: f64, tries: u8, until: f64 },
    Closed { before: f64, tries: u8 },
    Calibrate(CalibrationStage),
}

#[derive(Clone, Copy)]
enum CalibrationStage {
    Dialog,
    Shop(u8),
    Confirm(u8),
    Close(u8),
}

struct Sale {
    dialog: Point,
    sell_fish: Point,
    first: Point,
    all: Point,
    confirm: Point,
    close: Point,
    back: VecDeque<Step>,
    delay: f64,
    max: u32,
    sold: u32,
    ocr_at: f64,
    before_shop: Option<f64>,
}

pub enum Tick {
    Input(Motion),
    Observe,
    Wait,
    Done {
        resume: bool,
        message: &'static str,
        sold: Option<u32>,
    },
    Failed(&'static str),
}

pub struct Job {
    geometry: Option<(usize, usize)>,
    pub action: Task,
    pub started: bool,
    pub ready_at: f64,
    after_input: Option<f64>,
    pub deadline: f64,
    pub recording_at: Option<f64>,
    steps: VecDeque<Step>,
    sale: Option<Sale>,
    sale_draft: Option<BTreeMap<String, Point>>,
    resume: bool,
    desktop_record: Option<usize>,
    record_error: Option<&'static str>,
    recording: Option<Recording>,
    test_step: Option<&'static str>,
    walking: Option<Arc<[Segment]>>,
    goal: Option<(Goal, f64)>,
    pub shop_verified: bool,
    pub tile_log: Option<String>,
}

impl Job {
    fn new(action: Task, now: f64, resume: bool) -> Self {
        Self {
            action,
            geometry: None,
            started: false,
            ready_at: now,
            after_input: None,
            deadline: now + 30.0,
            recording_at: None,
            steps: VecDeque::new(),
            sale: None,
            sale_draft: None,
            resume,
            desktop_record: None,
            record_error: None,
            recording: None,
            test_step: None,
            walking: None,
            goal: None,
            shop_verified: false,
            tile_log: None,
        }
    }

    pub fn message(&self) -> &'static str {
        if let Some(step) = self.test_step {
            return step;
        }
        if let Some(error) = self.record_error {
            return error;
        }
        if self.desktop_recording() {
            return "스폰 타일 기록 중 · WASD와 Space로 이동하고 멈춘 뒤 F6을 누르세요.";
        }
        if self.walk_pending() || matches!(self.steps.front(), Some(Step::Follow(..))) {
            return "스폰 기준 타일 경로 이동 중";
        }
        if !self.started || matches!(self.steps.front(), Some(Step::Register)) {
            if self.desktop_record.is_some()
                || matches!(self.action, Task::RecordFish | Task::RecordSell)
            {
                return "스폰 재설정 중 · 기록 시작 안내를 기다리세요.";
            }
        }
        match (self.action, self.recording_at) {
            (_, Some(_)) => "스폰 타일 기록 중 · 패드로 이동한 뒤 [도착]을 누르세요.",
            (Task::Sell, _) => "판매 · 이동 또는 판매 중",
            (Task::CalibrateSale, _) => match self.steps.front() {
                Some(Step::Check(Check::Calibrate(CalibrationStage::Dialog))) => {
                    "Captain Flarg 앞에서 대화 버튼을 눌러 대화를 여세요"
                }
                _ => "판매 화면 보정 중",
            },
            (Task::StickTest, _) => "조이스틱 테스트 중",
            (Task::JumpTest, _) => "점프 테스트 중",
            _ => "이동 중",
        }
    }

    #[cfg(desktop)]
    pub(crate) fn record_job(&self) -> bool {
        self.desktop_record.is_some()
    }

    pub fn desktop_recording(&self) -> bool {
        self.desktop_record.is_some() && self.recording_at.is_some()
    }

    pub fn recording_status(&self, now: f64) -> Option<(usize, f64)> {
        Some((self.desktop_record?, (now - self.recording_at?).max(0.)))
    }

    pub fn record_desktop(&mut self, keys: &[u16], now: f64) {
        if self.desktop_recording() {
            self.record_input(Input::keys(keys), (now * 1_000_000.).round() as u64);
        }
    }

    pub fn pause_desktop_record(&mut self, now: f64) {
        if let Some(recording) = &mut self.recording {
            recording.suspend((now * 1_000_000.).round() as u64);
        }
    }

    pub fn record_input(&mut self, input: Input, at_us: u64) {
        if let Some(recording) = &mut self.recording {
            if input != Input::default() {
                self.record_error = None;
            }
            recording.sample(input, at_us);
        }
    }

    pub fn arrival_failed(&mut self, reason: &'static str) {
        self.record_error = Some(reason);
    }

    pub fn finish_record(&self, now: f64) -> Result<TileRoute, &'static str> {
        if self.recording_expired(now) {
            return Err("길 기록 시간이 지나 중지했습니다.");
        }
        self.recording
            .as_ref()
            .ok_or("길 기록 중이 아닙니다.")?
            .finish()
    }

    pub fn finish_desktop_record(
        &self,
        now: f64,
    ) -> Result<(usize, serde_json::Value), &'static str> {
        let index = self
            .desktop_record
            .ok_or("스폰에서 경로를 기록하는 중에 눌러 주세요.")?;
        let path = self.finish_record(now)?;
        Ok((
            index,
            serde_json::to_value(path).map_err(|_| "길을 저장할 수 없습니다.")?,
        ))
    }

    #[cfg(any(target_os = "macos", target_os = "android", test))]
    pub fn input_only(&self) -> bool {
        !self.resume && !self.action.needs_capture()
    }

    pub fn walk_pending(&self) -> bool {
        self.walking.is_some()
    }

    pub fn prepare_walk(
        &mut self,
        plan: &mut Arc<[Segment]>,
        shortcuts: bool,
        can_jump: bool,
    ) -> Option<(Goal, (usize, usize), Option<Shortcut>)> {
        let (goal, percent) = self.goal?;
        let size = self.geometry?;
        let mut changes = None;
        if shortcuts {
            use crate::trail::terrain::Decision;
            let proposal = crate::trail::shortcut::shorten(plan, percent);
            let candidate = proposal
                .as_ref()
                .map_or(plan.as_ref(), |(v, _)| v.as_slice());
            let added_jump = match crate::trail::terrain::apply(candidate, can_jump) {
                Decision::Original => {
                    self.tile_log = Some(format!(
                        "스폰 원점 (0, 0) · 공통 지형 확인 후 원본 {}구간 이동",
                        plan.len()
                    ));
                    return Some((goal, size, None));
                }
                Decision::Jump(v) => {
                    *plan = v.into();
                    true
                }
                Decision::Unchanged => {
                    if let Some((v, _)) = &proposal {
                        *plan = Arc::from(v.as_slice());
                    }
                    false
                }
            };
            // The input packet and Android step log must share the same indices.
            self.walking = Some(plan.clone());
            if let Some((_, stats)) = proposal {
                self.tile_log = Some(format!(
                    "스폰 원점 (0, 0) · 지름길 {}구간 · 왕복 {}회 · 대각선 {}회 · 예상 {}ms 단축",
                    plan.len(),
                    stats.backtracks,
                    stats.corners,
                    stats.saved_ms
                ));
                changes = Some(stats);
            }
            if added_jump {
                self.tile_log
                    .get_or_insert_with(String::new)
                    .push_str(" · 공통 지형 점프 적용");
            }
        }
        Some((goal, size, changes))
    }

    #[cfg(target_os = "android")]
    pub fn walk_log(&self, index: usize) -> Option<String> {
        let plan = self.walking.as_ref()?;
        Some(plan.get(index)?.log(index + 1, plan.len()))
    }

    // Dispatch, overlay relocation and Accessibility callbacks can be late.
    // The spawn wait starts after confirmation actually reaches the game.
    pub fn input_delivered(&mut self, at: f64) {
        if let Some(after) = self.after_input.take() {
            self.ready_at = self.ready_at.max(at + after);
        }
    }

    pub fn walk_finished(&mut self) {
        self.walking = None;
    }

    pub fn take_sale_draft(&mut self) -> Option<BTreeMap<String, Point>> {
        self.sale_draft.take()
    }

    fn recording_expired(&self, now: f64) -> bool {
        self.recording_at
            .is_some_and(|start| now - start >= RECORD_LIMIT)
    }

    pub fn frame_due(&self, now: f64) -> bool {
        self.needs_frame() && now >= self.ready_at
    }

    pub fn needs_frame(&self) -> bool {
        matches!(self.steps.front(), Some(Step::Check(_)))
    }

    pub fn tick(&mut self, now: f64, frame: &Frame<'_>) -> Tick {
        self.tick_inner(now, (frame.width, frame.height), Some(frame), &[])
    }

    pub fn sale_ocr(&mut self, now: f64, frame: &Frame<'_>) -> Option<Rect> {
        if now < self.ready_at {
            return None;
        }
        let Step::Check(check) = self.steps.front()? else {
            return None;
        };
        if matches!(check, Check::Calibrate(_)) {
            return Some(Rect(0.05, 0.12, 0.89, 0.94));
        }
        let sale = self.sale.as_mut()?;
        if now < sale.ocr_at + 0.5 {
            return None;
        }
        let region = match *check {
            Check::Dialog(_) if frame.sale_color(sale.sell_fish, false) < 0.035 => {
                Frame::centered(sale.sell_fish, 0.50, 0.30)
            }
            Check::Shop(_) if frame.sale_color(sale.all, false) < 0.035 => {
                Frame::centered(sale.all, 0.52, 0.28)
            }
            Check::Confirm { before, .. } | Check::Closed { before, .. }
                if !confirmed(frame, sale.confirm, before) =>
            {
                Rect(
                    0.18_f64.min(sale.all.0 - 0.1),
                    0.23,
                    0.82_f64.max(sale.all.0 + 0.1),
                    0.76_f64.max(sale.all.1 + 0.08),
                )
            }
            _ => return None,
        };
        sale.ocr_at = now;
        Some(Rect(
            region.0.max(0.),
            region.1.max(0.),
            region.2.min(1.),
            region.3.min(1.),
        ))
    }

    pub fn tick_with_words(&mut self, now: f64, frame: &Frame<'_>, words: &[Word]) -> Tick {
        self.tick_inner(now, (frame.width, frame.height), Some(frame), words)
    }

    pub fn tick_without_frame(&mut self, now: f64, geometry: (usize, usize)) -> Tick {
        self.tick_inner(now, geometry, None, &[])
    }

    fn tick_inner(
        &mut self,
        now: f64,
        geometry: (usize, usize),
        frame: Option<&Frame<'_>>,
        words: &[Word],
    ) -> Tick {
        if !now.is_finite() || now < 0. || geometry.0 == 0 || geometry.1 == 0 {
            return Tick::Failed("이동 시각이나 화면 크기를 확인할 수 없습니다.");
        }
        self.started = true;
        if self.geometry.is_some_and(|previous| previous != geometry) {
            return Tick::Failed("화면 크기가 바뀌어 이동 · 판매를 중지했습니다.");
        }
        self.geometry = Some(geometry);
        if self.recording_expired(now) {
            return Tick::Failed("길 기록 시간이 지나 중지했습니다.");
        }
        if now < self.ready_at {
            return Tick::Wait;
        }
        if self.needs_frame() && frame.is_none() {
            return Tick::Observe;
        }
        if self.walk_pending() {
            return Tick::Wait;
        }
        if let Some(rec) = self.recording.as_ref() {
            return rec.error().map_or(Tick::Wait, Tick::Failed);
        }
        let Some(step) = self.steps.pop_front() else {
            return Tick::Done {
                resume: self.resume,
                sold: self.sale.as_ref().map(|sale| sale.sold),
                message: match self.action {
                    Task::Sell => "판매 후 낚시 장소 경로를 실행했습니다.",
                    Task::CalibrateSale => "판매 위치 보정을 완료했습니다.",
                    Task::StickTest => "조이스틱 테스트 입력 완료 · W → A → S → D",
                    Task::JumpTest => "점프 테스트 입력 완료 · 제자리 → 이동",
                    _ => "이동 동작이 끝났습니다.",
                },
            };
        };
        match step {
            Step::Input(motion, after) => {
                self.test_step = match (self.action, &motion) {
                    (Task::StickTest, Motion::Stick { x: 0, y: -1, .. }) => {
                        Some("조이스틱 1/4 · W 앞으로")
                    }
                    (Task::StickTest, Motion::Stick { x: -1, y: 0, .. }) => {
                        Some("조이스틱 2/4 · A 왼쪽")
                    }
                    (Task::StickTest, Motion::Stick { x: 0, y: 1, .. }) => {
                        Some("조이스틱 3/4 · S 뒤로")
                    }
                    (Task::StickTest, Motion::Stick { x: 1, y: 0, .. }) => {
                        Some("조이스틱 4/4 · D 오른쪽")
                    }
                    (Task::JumpTest, Motion::Tap(..)) => Some("점프 1/2 · 제자리"),
                    (Task::JumpTest, Motion::Stick { jump: Some(_), .. }) => {
                        Some("점프 2/2 · 앞으로 이동")
                    }
                    _ => None,
                };
                self.after_input = Some(after);
                self.ready_at = now + motion.seconds() + after;
                Tick::Input(motion)
            }
            Step::Wait(seconds) => {
                self.ready_at = now + seconds;
                Tick::Wait
            }
            Step::Check(check) => self.check(
                now,
                frame.expect("visual steps require a frame"),
                check,
                words,
            ),
            Step::Register => {
                self.recording = Some(Recording::default());
                self.recording_at = Some(now);
                self.tile_log = Some("스폰 원점 (0, 0) · 입력 타일 기록 시작".into());
                Tick::Wait
            }
            Step::Follow(plan, stick, goal, percent) => {
                self.goal = Some((goal, percent));
                let plan: Arc<[Segment]> = plan.into();
                self.walking = Some(plan.clone());
                self.tile_log = Some(format!("스폰 원점 (0, 0) · {}구간 이동 시작", plan.len()));
                Tick::Input(Motion::Walk(plan, stick))
            }
        }
    }

    fn check(&mut self, now: f64, frame: &Frame<'_>, check: Check, words: &[Word]) -> Tick {
        if let Check::Calibrate(stage) = check {
            return self.calibrate_sale(now, frame, words, stage);
        }
        let sale = self
            .sale
            .as_mut()
            .expect("sale steps require sale positions");
        match check {
            Check::Dialog(tries) => {
                let button = (frame.sale_color(sale.sell_fish, false) >= 0.035)
                    .then_some(sale.sell_fish)
                    .or_else(|| sale_label(words, "sellflsh", sale.sell_fish));
                if let Some(button) = button {
                    sale.before_shop = Some(frame.sale_color(sale.all, false));
                    tap(&mut self.steps, button, 0.8 + sale.delay);
                    self.steps.push_back(Step::Check(Check::Shop(0)));
                } else if tries < 16 {
                    tap(&mut self.steps, sale.dialog, 0.35);
                    self.steps.push_back(Step::Check(Check::Dialog(tries + 1)));
                } else {
                    return Tick::Failed(
                        "Sell Fish를 찾지 못했습니다. 대화창과 버튼 위치를 확인하세요.",
                    );
                }
            }
            Check::Shop(tries) => {
                let blue = frame.sale_color(sale.all, false);
                let label = sell_all_label(words, sale.all);
                if blue < 0.035 {
                    let Some(button) = label else {
                        if tries < 3 {
                            self.steps.push_front(Step::Check(Check::Shop(tries + 1)));
                            self.ready_at = now + 0.55;
                            return Tick::Wait;
                        }
                        return Tick::Failed("Sell All을 찾지 못했습니다. 상점 위치를 확인하세요.");
                    };
                    sale.all = button;
                }
                // A static blue background may satisfy both button color tests.
                // Do not train on it. The following confirmation can still verify arrival.
                self.shop_verified = label.is_some()
                    || sale
                        .before_shop
                        .is_some_and(|before| before < 0.035 && blue >= before + 0.035);
                tap(&mut self.steps, sale.first, 0.5 + sale.delay);
                self.steps.push_back(Step::Check(Check::Before));
            }
            Check::Before => {
                let before = frame.sale_color(sale.confirm, true);
                tap(&mut self.steps, sale.all, 0.2 + sale.delay);
                self.steps.push_back(Step::Check(Check::Confirm {
                    before,
                    tries: 1,
                    until: now + 2.5 + sale.delay,
                }));
            }
            Check::Confirm {
                before,
                tries,
                until,
            } => {
                let confirm = (confirmed(frame, sale.confirm, before))
                    .then_some(sale.confirm)
                    .or_else(|| confirmation_labels(words));
                let shop = frame.sale_color(sale.all, false) >= 0.035
                    || sell_all_label(words, sale.all).is_some();
                if let Some(point) = confirm {
                    self.shop_verified = true;
                    sale.confirm = point;
                    tap(&mut self.steps, point, 1.2 + sale.delay);
                    self.steps
                        .push_back(Step::Check(Check::Closed { before, tries: 1 }));
                } else if now < until {
                    self.steps.push_back(Step::Check(check));
                } else if tries < 3 && shop {
                    tap(&mut self.steps, sale.all, 0.2 + sale.delay);
                    self.steps.push_back(Step::Check(Check::Confirm {
                        before,
                        tries: tries + 1,
                        until: now + 2.5 + sale.delay,
                    }));
                } else if shop {
                    self.end_sale();
                } else {
                    return Tick::Failed("판매 도중 상점을 찾지 못했습니다.");
                }
            }
            Check::Calibrate(_) => unreachable!(),
            Check::Closed { before, tries } => {
                let confirm = confirmed(frame, sale.confirm, before)
                    .then_some(sale.confirm)
                    .or_else(|| confirmation_labels(words));
                if let Some(point) = confirm {
                    if tries >= 3 {
                        return Tick::Failed(
                            "판매 확인창이 닫히지 않았습니다. 확인 버튼 위치를 확인하세요.",
                        );
                    }
                    tap(&mut self.steps, point, 1.2 + sale.delay);
                    self.steps.push_back(Step::Check(Check::Closed {
                        before,
                        tries: tries + 1,
                    }));
                } else {
                    sale.sold += 1;
                    if sale.sold >= sale.max {
                        self.end_sale();
                    } else {
                        self.steps.push_back(Step::Check(Check::Shop(0)));
                    }
                }
            }
        }
        Tick::Wait
    }

    fn calibrate_sale(
        &mut self,
        now: f64,
        frame: &Frame<'_>,
        words: &[Word],
        stage: CalibrationStage,
    ) -> Tick {
        let positions = self.sale_draft.as_mut().unwrap();
        if now >= self.deadline {
            return Tick::Failed(
                "판매 위치 보정 시간이 지났습니다. Captain Flarg 앞에서 다시 시도하세요.",
            );
        }
        let word = |key: &str| {
            words
                .iter()
                .find(|word| sale_text(&word.text).contains(key))
        };
        let center = |word: &Word| word.rect.at(0.5, 0.5);
        let mut enqueue = |stage| self.steps.push_back(Step::Check(Check::Calibrate(stage)));
        self.ready_at = now + 0.55;
        match stage {
            CalibrationStage::Dialog => {
                if let Some(dialog) = word("cllcktosklp").or_else(|| word("whotdoyou")) {
                    let point = center(dialog);
                    positions.insert("dialog_pos".into(), point);
                    if word("sellflsh").is_none() {
                        enqueue(CalibrationStage::Dialog);
                        return Tick::Input(Motion::Tap(point, 40));
                    }
                }
                if let Some(button) = word("sellflsh").map(center).filter(|point| point.1 > 0.45) {
                    positions.insert("sell_fish_pos".into(), button);
                    enqueue(CalibrationStage::Shop(0));
                    return Tick::Input(Motion::Tap(button, 40));
                }
                enqueue(CalibrationStage::Dialog);
            }
            CalibrationStage::Shop(tries) => {
                let title = word("flshlngshop").map(center);
                let all = title.and_then(|title| {
                    let near = Point(0.26, (title.1 + 0.45).min(0.84));
                    sell_all_label(words, near).filter(|p| p.0 < 0.55 && p.1 > title.1 + 0.2)
                });
                if let (Some(title), Some(all)) = (title, all) {
                    let close = words
                        .iter()
                        .filter(|word| matches!(word.text.trim(), "X" | "x" | "×" | "✕" | "✖"))
                        .map(center)
                        .filter(|p| p.0 > title.0 && (p.1 - title.1).abs() < 0.08)
                        .max_by(|a, b| a.0.total_cmp(&b.0));
                    let first = words
                        .iter()
                        .filter_map(|word| {
                            let p = center(word);
                            let text = sale_text(&word.text);
                            (p.0 > 0.07
                                && p.0 < 0.72
                                && p.1 > title.1 + 0.10
                                && p.1 < all.1 - 0.035
                                && text.len() >= 3
                                && ![
                                    "sell",
                                    "buy",
                                    "shop",
                                    "flshlng",
                                    "sort",
                                    "seorch",
                                    "lnventory",
                                    "prlce",
                                ]
                                .iter()
                                .any(|key| text.contains(key)))
                            .then_some(Point(
                                p.0,
                                p.1 - (word.rect.3 - word.rect.1).clamp(0.01, 0.03),
                            ))
                        })
                        .min_by(|a, b| {
                            if (a.1 - b.1).abs() <= 0.025 {
                                a.0.total_cmp(&b.0)
                            } else {
                                a.1.total_cmp(&b.1)
                            }
                        });
                    let Some(first) = first.or_else(|| positions.get("first_fish_pos").copied())
                    else {
                        return Tick::Failed(
                            "첫 물고기 칸을 찾지 못했습니다. 물고기가 있을 때 다시 보정하세요.",
                        );
                    };
                    positions.insert("first_fish_pos".into(), first);
                    positions.insert("sell_all_pos".into(), all);
                    if let Some(close) = close {
                        positions.insert("shop_close_pos".into(), close);
                    }
                    tap(&mut self.steps, first, 0.5);
                    tap(&mut self.steps, all, 0.5);
                    self.steps
                        .push_back(Step::Check(Check::Calibrate(CalibrationStage::Confirm(0))));
                } else if tries < 8 {
                    enqueue(CalibrationStage::Shop(tries + 1));
                } else {
                    return Tick::Failed("Fishing Shop과 Sell All을 찾지 못했습니다.");
                }
            }
            CalibrationStage::Confirm(tries) => {
                if let Some((sell, cancel)) = sale_confirmation(words) {
                    positions.insert("confirm_sell_pos".into(), sell);
                    enqueue(CalibrationStage::Close(0));
                    return Tick::Input(Motion::Tap(cancel, 40));
                }
                if tries < 8 {
                    enqueue(CalibrationStage::Confirm(tries + 1));
                    if matches!(tries, 2 | 5) && word("flshlngshop").is_some() {
                        let all = positions["sell_all_pos"];
                        return Tick::Input(Motion::Tap(all, if tries == 2 { 70 } else { 150 }));
                    }
                } else if word("flshlngshop").is_some()
                    && word("sellconflrm").is_none()
                    && word("reollywonttosell").is_none()
                {
                    enqueue(CalibrationStage::Close(0));
                } else {
                    return Tick::Failed(
                        "판매 확인창을 확인하지 못했습니다. 화면을 직접 닫고 다시 시도하세요.",
                    );
                }
            }
            CalibrationStage::Close(tries) => {
                if sale_confirmation(words).is_some() {
                    return Tick::Failed(
                        "판매 확인창이 닫히지 않았습니다. 취소를 누른 뒤 다시 시도하세요.",
                    );
                }
                if word("flshlngshop").is_some() {
                    if let Some(close) = positions
                        .get("shop_close_pos")
                        .copied()
                        .filter(|_| tries < 2)
                    {
                        enqueue(CalibrationStage::Close(tries + 1));
                        return Tick::Input(Motion::Tap(close, 40));
                    }
                }
                // A blank OCR is accepted only after the configured close control was used.
                if tries == 0 && words.is_empty() && frame.width > 0 {
                    enqueue(CalibrationStage::Close(1));
                    return Tick::Wait;
                }
            }
        }
        Tick::Wait
    }

    fn end_sale(&mut self) {
        let sale = self.sale.as_mut().unwrap();
        tap(&mut self.steps, sale.close, 0.5 + sale.delay);
        self.steps.append(&mut sale.back);
    }
}

fn tap(queue: &mut VecDeque<Step>, point: Point, after: f64) {
    queue.push_back(Step::Input(Motion::Tap(point, 150), after));
}

fn sale_text(text: &str) -> String {
    text.chars()
        .filter(char::is_ascii_alphanumeric)
        .map(|character| match character.to_ascii_lowercase() {
            'a' => 'o',
            'i' | '1' => 'l',
            ch => ch,
        })
        .collect()
}

fn sale_label(words: &[Word], key: &str, near: Point) -> Option<Point> {
    words
        .iter()
        .filter_map(|word| (sale_text(&word.text) == key).then(|| word.rect.at(0.5, 0.5)))
        .filter(|point| (point.0 - near.0).abs() < 0.21 && (point.1 - near.1).abs() < 0.13)
        .min_by(|a, b| {
            ((a.0 - near.0).abs() + (a.1 - near.1).abs())
                .total_cmp(&((b.0 - near.0).abs() + (b.1 - near.1).abs()))
        })
}

fn sell_all_label(words: &[Word], near: Point) -> Option<Point> {
    sale_label(words, "selloll", near).or_else(|| {
        let sell = sale_label(words, "sell", near)?;
        let all = sale_label(words, "oll", near)?;
        ((0. ..0.12).contains(&(all.0 - sell.0)) && (all.1 - sell.1).abs() <= 0.03)
            .then_some(Point((sell.0 + all.0) * 0.5, (sell.1 + all.1) * 0.5))
    })
}

fn confirmation_labels(words: &[Word]) -> Option<Point> {
    sale_confirmation(words).map(|(sell, _)| sell)
}

fn sale_confirmation(words: &[Word]) -> Option<(Point, Point)> {
    words.iter().find_map(|word| {
        if sale_text(&word.text) != "concel" {
            return None;
        }
        let cancel = word.rect.at(0.5, 0.5);
        words
            .iter()
            .filter_map(|word| {
                let sell = word.rect.at(0.5, 0.5);
                (sale_text(&word.text) == "sell"
                    && (sell.1 - cancel.1).abs() <= 0.045
                    && (0.035..0.35).contains(&(cancel.0 - sell.0)))
                .then_some(sell)
            })
            .max_by(|a, b| a.0.total_cmp(&b.0))
            .map(|sell| (sell, cancel))
    })
}

fn confirmed(frame: &Frame<'_>, point: Point, baseline: f64) -> bool {
    let color = frame.sale_color(point, true);
    color >= 0.04 && color >= baseline + 0.03
}

fn key(queue: &mut VecDeque<Step>, keys: &'static [u16], ms: u32, after: f64) {
    if ms > 0 {
        queue.push_back(Step::Input(Motion::Keys(keys, ms), after));
    } else if after > 0.0 {
        queue.push_back(Step::Wait(after));
    }
}

fn valid_point(point: &Point) -> bool {
    (0.0..1.0).contains(&point.0) && (0.0..1.0).contains(&point.1)
}

#[derive(Clone, Deserialize)]
#[serde(default)]
pub struct DesktopMove {
    reset_wait: f64,
    walk_percent: f64,
    margin: f64,
    places: Vec<DesktopPlace>,
}

impl Default for DesktopMove {
    fn default() -> Self {
        Self {
            reset_wait: 3.5,
            walk_percent: 100.,
            margin: 0.3,
            places: Vec::new(),
        }
    }
}

#[derive(Clone, Deserialize)]
struct DesktopPlace {
    key: String,
    #[serde(default)]
    route: Option<TileRoute>,
}
impl DesktopMove {
    fn validate(&self) -> bool {
        (0.0..=30.0).contains(&self.reset_wait)
            && (50.0..=150.0).contains(&self.walk_percent)
            && (0.0..=5.0).contains(&self.margin)
    }
}

#[derive(Deserialize)]
pub struct DesktopSetup {
    pub movement: DesktopMove,
    pub positions: BTreeMap<String, Option<Point>>,
    pub sell_max: u32,
    pub sell_delay: f64,
}

impl Navigation {
    /// A spawn route never clicks a sale button. A partial setup in the
    /// fishing tab must not block recording or an unrelated F3 action.
    pub fn routes(config: &serde_json::Value) -> Result<Self, &'static str> {
        let defaults = Options::default();
        Self::desktop(DesktopSetup {
            movement: serde_json::from_value(config["move"].clone())
                .map_err(|_| "이동 설정을 확인하세요.")?,
            positions: BTreeMap::new(),
            sell_max: defaults.sell_max,
            sell_delay: defaults.sell_delay,
        })
    }

    pub fn for_run(config: &serde_json::Value) -> Result<Self, &'static str> {
        if config["mfish"]["enabled"] == true {
            Self::from_saved(config)
        } else {
            Self::routes(config)
        }
    }

    pub fn from_saved(config: &serde_json::Value) -> Result<Self, &'static str> {
        let fish = &config["mfish"];
        let mut positions = serde_json::Map::new();
        positions.insert("dialog_pos".into(), config["base"]["dialog_pos"].clone());
        for key in &SELL[1..] {
            positions.insert((*key).into(), fish[*key].clone());
        }
        let setup = serde_json::from_value(serde_json::json!({
            "movement": config["move"], "positions": positions,
            "sell_max": fish["sell_max"].as_f64().unwrap_or(100.) as u32,
            "sell_delay": fish["sell_delay"].as_f64().unwrap_or(0.)
        }))
        .map_err(|_| "이동 · 판매 설정을 확인하세요.")?;
        Self::desktop(setup)
    }

    pub fn desktop(setup: DesktopSetup) -> Result<Self, &'static str> {
        if !setup.movement.validate() {
            return Err("이동 시간과 거리 보정 범위를 확인하세요.");
        }
        let options = Options {
            sell_max: setup.sell_max,
            sell_delay: setup.sell_delay,
            ..Options::default()
        }
        .validate()?;
        let positions = setup
            .positions
            .into_iter()
            .filter_map(|(k, point)| point.filter(valid_point).map(|p| (k, p)))
            .collect();
        let mut navigation = Self {
            options,
            positions,
            desktop: Some(setup.movement),
            ..Self::default()
        };
        navigation.options.use_move = navigation.job(Task::Fish, 0.0, true).is_ok();
        navigation.options.use_sell = navigation.job(Task::Sell, 0.0, true).is_ok();
        Ok(navigation)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn desktop_nav(route: serde_json::Value, feat: &str) -> Navigation {
        Navigation::desktop(serde_json::from_value(serde_json::json!({
            "movement":{"places":[{"key":"fish_spot","feat":feat,"route":route,"points":[{"pos":[0.7,0.4],"time":1.}]}]},
            "positions":{"chat_pos":[0.1,0.1],"collection_pos":[0.2,0.2],"collection_close":[0.3,0.3]},
            "sell_max":1,"sell_delay":0.
        })).unwrap()).unwrap()
    }

    #[test]
    fn runtime_dispatches_the_selected_shortcut_on_desktop_and_mobile_without_frames() {
        let route = crate::trail::fixture();
        let desktop = desktop_nav(route.clone(), "mfish");
        let mut mobile = Navigation::default();
        for key in RESET {
            mobile.set_point(key, Point(0.2, 0.2)).unwrap();
        }
        mobile.set_point("stick_center", Point(0.1, 0.8)).unwrap();
        mobile.set_point("stick_edge", Point(0.16, 0.8)).unwrap();
        mobile.set_path(Place::Sell, Some(serde_json::from_value(route).unwrap()));
        for joystick in [true, false] {
            for enabled in [true, false] {
                let job = if joystick {
                    mobile.job(Task::Shop, 0., false).unwrap()
                } else {
                    desktop.desktop_move_place(0, 0.).unwrap()
                };
                let mut state = crate::Runtime {
                    job: Some(job),
                    ..Default::default()
                };
                state.learning.command("off", None).unwrap();
                if !enabled {
                    state.learning.command("shortcutsOff", None).unwrap();
                }
                for _ in 0..24 {
                    let job = state.job.as_mut().unwrap();
                    let t = job.ready_at;
                    let tick = job.tick_without_frame(t, (1024, 768));
                    match state.navigation_tick(tick) {
                        Some(crate::GameInput::Motion(Motion::Walk(plan, stick))) => {
                            assert_eq!(stick.is_some(), joystick);
                            assert!(Arc::ptr_eq(
                                state.job.as_ref().unwrap().walking.as_ref().unwrap(),
                                &plan
                            ));
                            assert_eq!(plan.len(), 2);
                            assert_eq!(plan[1].input.x, 1);
                            assert_eq!(plan[1].input.y, if enabled { -1 } else { 0 });
                            let us = plan[1].end_us;
                            assert_eq!(us, if enabled { 1_103_553 } else { 1_250_000 });
                            state.learning.start(t);
                            assert!(state.learning.command("shortcutsOn", None).is_err());
                            state.input_ack(true, t + f64::from(us) / 1_000_000.);
                            break;
                        }
                        Some(_) => state.input_ack(true, t),
                        None => {}
                    }
                }
                let history = state.learning.command("status", None).unwrap();
                let run = &history["runs"][0];
                assert_eq!(run["result"], "unknown");
                assert_eq!(run["shortcut"].is_object(), enabled);
                if enabled {
                    assert_eq!(run["shortcut"]["savedMs"], 146);
                }
                assert_eq!(history["sharing"], false);
                assert_eq!(history["enabled"], false);
            }
        }
    }

    #[test]
    fn runtime_waits_for_shop_evidence_and_keeps_interrupted_walks_separate() {
        let route = crate::trail::fixture();
        let nav = Navigation::from_saved(&serde_json::json!({
            "move":{"places":[{"key":"fish_spot","route":route},{"key":"sell_spot","route":route}]},
            "base":{"dialog_pos":[0.5,0.7]},
            "mfish":{"sell_fish_pos":[0.5,0.6],"first_fish_pos":[0.3,0.3],"sell_all_pos":[0.25,0.65],
                "confirm_sell_pos":[0.4,0.5],"shop_close_pos":[0.8,0.2],"sell_max":1,"sell_delay":0.1}
        })).unwrap();
        for (completed, static_blue) in [(true, false), (false, false), (true, true)] {
            let pixels = [0, 0, if static_blue { 200 } else { 0 }].repeat(320 * 180);
            let frame = Frame::new(&pixels, 320, 180, 320 * 3, 3, false).unwrap();
            let mut state = crate::Runtime {
                job: Some(nav.job(Task::Sell, 0., true).unwrap()),
                ..Default::default()
            };
            let latest = |s: &mut crate::Runtime| {
                s.learning.command("status", None).unwrap()["runs"][0].clone()
            };
            for _ in 0..24 {
                let job = state.job.as_mut().unwrap();
                if job.needs_frame() {
                    break;
                }
                let t = job.ready_at;
                let tick = job.tick_without_frame(t, (320, 180));
                let walking = matches!(tick, Tick::Input(Motion::Walk(..)));
                if state.navigation_tick(tick).is_some() {
                    if walking {
                        state.learning.start(t);
                        assert_ne!(state.learning.sample_id(), 0);
                        state.input_ack(completed, t + 1.25);
                        if !completed {
                            break;
                        }
                    } else {
                        state.input_ack(true, t);
                    }
                }
            }
            assert_eq!(latest(&mut state)["goal"], "shop");
            if !completed {
                assert_eq!(latest(&mut state)["result"], "interrupted");
                assert!(state.job.is_none());
                continue;
            }
            for (text, rect) in [
                ("Sell Fish", Rect(0.46, 0.59, 0.54, 0.61)),
                ("Sell All", Rect(0.21, 0.64, 0.29, 0.66)),
            ] {
                assert_eq!(latest(&mut state)["result"], "unknown");
                let job = state.job.as_mut().unwrap();
                let words = [Word {
                    text: text.into(),
                    rect,
                }];
                let tick = job.tick_with_words(
                    job.ready_at,
                    &frame,
                    if static_blue { &[] } else { &words },
                );
                state.navigation_tick(tick);
                if text == "Sell Fish" {
                    let job = state.job.as_mut().unwrap();
                    let tick = job.tick_without_frame(job.ready_at, (320, 180));
                    assert!(state.navigation_tick(tick).is_some());
                }
            }
            assert_eq!(
                latest(&mut state)["result"],
                if static_blue { "unknown" } else { "dialog" }
            );
        }
    }

    #[test]
    fn saved_desktop_routes_wait_for_sell_all_and_use_ocr_before_clicking() {
        let route = crate::trail::fixture();
        let config = serde_json::json!({
            "move":{"places":[{"key":"fish_spot","route":route},{"key":"sell_spot","route":route}]},
            "base":{"dialog_pos":[0.5,0.7]},
            "mfish":{"sell_fish_pos":[0.5,0.6],"first_fish_pos":[0.3,0.3],"sell_all_pos":[0.25,0.65],
                "confirm_sell_pos":[0.4,0.5],"shop_close_pos":[0.8,0.2],"sell_max":2,"sell_delay":0.1}
        });
        let nav = Navigation::from_saved(&config).unwrap();
        assert!(nav.options.use_move && nav.options.use_sell);
        let mut job = nav.job(Task::Sell, 0., true).unwrap();
        for transfer in [&job.steps, &job.sale.as_ref().unwrap().back] {
            let before: Vec<_> = transfer
                .iter()
                .take_while(|s| !matches!(s, Step::Follow(..)))
                .filter_map(|s| {
                    if let Step::Input(Motion::Keys(keys, _), _) = s {
                        Some(keys[0])
                    } else {
                        None
                    }
                })
                .collect();
            assert_eq!(before, [0x1b, 0x52, 0x0d]);
            assert!(transfer.iter().any(|step| matches!(step, Step::Follow(..))));
        }
        job.steps = VecDeque::from([Step::Check(Check::Shop(0))]);
        let pixels = vec![0; 320 * 180 * 3];
        let frame = Frame::new(&pixels, 320, 180, 320 * 3, 3, false).unwrap();
        assert!(job.sale_ocr(1., &frame).is_some());
        assert!(matches!(job.tick_with_words(1., &frame, &[]), Tick::Wait));
        assert!(job.sale_ocr(1.2, &frame).is_none());
        assert!(job.sale_ocr(1.6, &frame).is_some());
        let words = [
            Word {
                text: "Sell".into(),
                rect: Rect(0.2, 0.65, 0.26, 0.67),
            },
            Word {
                text: "A11".into(),
                rect: Rect(0.26, 0.65, 0.32, 0.67),
            },
        ];
        assert!(matches!(
            job.tick_with_words(1.6, &frame, &words),
            Tick::Wait
        ));
        assert!(matches!(
            job.tick(1.7, &frame),
            Tick::Input(Motion::Tap(Point(0.3, 0.3), _))
        ));
        let all = job.sale.as_ref().unwrap().all;
        assert!((all.0 - 0.26).abs() < 1e-6 && (all.1 - 0.66).abs() < 1e-6);
    }

    #[test]
    fn late_reset_delivery_does_not_shorten_spawn_wait_or_lose_a_recording() {
        for task in [Task::RecordSell, Task::RecordFish] {
            let mut state = crate::Runtime {
                input: true,
                ..Default::default()
            };
            for key in RESET {
                state.navigation.set_point(key, Point(0.25, 0.35)).unwrap();
            }
            state
                .navigation
                .set_point("stick_center", Point(0.15, 0.85))
                .unwrap();
            state
                .navigation
                .set_point("stick_edge", Point(0.22, 0.85))
                .unwrap();
            state.task(task).unwrap();
            assert!(!state.capture && state.standalone_route());
            let dims = (2560, 1600);
            for delay in [0.8, 0.8, state.navigation.options.reset_wait] {
                let job = state.job.as_mut().unwrap();
                let sent = job.ready_at;
                assert!(matches!(
                    job.tick_without_frame(sent, dims),
                    Tick::Input(Motion::Tap(..))
                ));
                let delivered = sent + 0.32;
                state.input_ack(true, delivered);
                state.input_ack(true, delivered + 0.02);
                let job = state.job.as_mut().unwrap();
                assert!((job.ready_at - delivered - delay).abs() < 1e-6);
                assert!(matches!(
                    job.tick_without_frame(job.ready_at - 0.01, dims),
                    Tick::Wait
                ));
                assert!(job.recording_at.is_none());
            }
            let job = state.job.as_mut().unwrap();
            assert!(matches!(
                job.tick_without_frame(job.ready_at, dims),
                Tick::Wait
            ));
            assert!(job.recording_at.is_some());
            let start = job.recording_at.unwrap();
            job.record_input(
                Input {
                    x: 0,
                    y: -1,
                    jump: false,
                },
                10_000,
            );
            job.record_input(Input::default(), 510_000);
            assert_eq!(
                job.finish_record(start + 1.).unwrap().plan(100.).unwrap()[0].end_us,
                500_000
            );
        }
    }

    #[test]
    fn mobile_walk_starts_after_reset_without_a_single_frame() {
        let mut nav = Navigation::default();
        for key in RESET {
            nav.set_point(key, Point(0.2, 0.2)).unwrap();
        }
        nav.set_point("stick_center", Point(0.1, 0.8)).unwrap();
        nav.set_point("stick_edge", Point(0.16, 0.8)).unwrap();
        assert!(nav.job(Task::Shop, 0., false).is_err());
        nav.set_path(
            Place::Sell,
            Some(serde_json::from_value(crate::trail::fixture()).unwrap()),
        );
        let mut job = nav.job(Task::Shop, 0., false).unwrap();
        let dims = (2560, 1600);
        for _ in 0..3 {
            assert!(!job.needs_frame());
            assert!(matches!(
                job.tick_without_frame(job.ready_at, dims),
                Tick::Input(Motion::Tap(..))
            ));
        }
        assert!(matches!(
            job.tick_without_frame(job.ready_at - 0.001, dims),
            Tick::Wait
        ));
        let Tick::Input(Motion::Walk(plan, Some(mobile))) =
            job.tick_without_frame(job.ready_at, dims)
        else {
            panic!()
        };
        assert_eq!(plan.last().unwrap().end_us, 1_250_000);
        assert!(mobile.jump.is_none());
        assert_eq!(mobile.center.0, 0.1);
        assert_eq!(mobile.edge.0, 0.16);
        assert!(job.walk_pending());
        assert!(matches!(job.tick_without_frame(60., dims), Tick::Wait));
        job.walk_finished();
        assert!(matches!(job.tick_without_frame(60., dims), Tick::Wait));
        assert!(matches!(
            job.tick_without_frame(60.31, dims),
            Tick::Done { .. }
        ));
    }

    #[test]
    fn legacy_input_lists_are_never_replayed() {
        let old = serde_json::json!({"ev":[[0.,"w",1],[1.,"w",0]],"len":1.});
        let nav = desktop_nav(old, "mfish");
        assert!(nav.desktop_move_place(0, 0.).is_err());
        assert!(!nav.options.use_move);
        assert!(nav.desktop_record(0, 0.).is_ok());
        let mobile: Navigation = serde_json::from_value(
            serde_json::json!({"fish":[{"x":0,"y":-1,"ms":1500,"jump":false}]}),
        )
        .unwrap();
        assert_eq!(mobile.route_parts(Place::Fish), 0);
        assert_eq!(mobile.route_parts(Place::Sell), 0);
        assert!(mobile.job(Task::Fish, 0., false).is_err());
    }

    #[test]
    fn every_destination_uses_the_same_spawn_without_walking_or_opening_collection() {
        for feat in ["mfish", "mcraft", "mmatch"] {
            let nav = desktop_nav(crate::trail::fixture(), feat);
            for job in [
                nav.desktop_move_place(0, 0.).unwrap(),
                nav.desktop_record(0, 0.).unwrap(),
            ] {
                let mut keys = vec![];
                for step in job.steps {
                    match step {
                        Step::Input(Motion::Keys(set, _), _) => keys.extend_from_slice(set),
                        Step::Wait(_) | Step::Register | Step::Follow(..) => {}
                        _ => panic!("unexpected input before spawn lock"),
                    }
                }
                assert_eq!(keys, [0x1b, 0x52, 0x0d]);
            }
        }
    }

    #[test]
    fn mobile_sale_calibration_only_taps_cancel_in_the_confirmation() {
        let pixels = vec![0; 320 * 180 * 3];
        let frame = Frame::new(&pixels, 320, 180, 320 * 3, 3, false).unwrap();
        let word = |text: &str, x, y| Word {
            text: text.into(),
            rect: crate::vision::Rect(x, y, x, y),
        };
        let mut nav = Navigation::default();
        nav.set_point("confirm_sell_pos", Point(0.4, 0.6)).unwrap();
        let mut job = nav.job(Task::CalibrateSale, 0., false).unwrap();
        let _ = job.tick_inner(0., (320, 180), Some(&frame), &[word("Sell Fish", 0.5, 0.7)]);
        let shop = [
            word("Fishing Shop", 0.35, 0.24),
            word("Moonfish", 0.22, 0.46),
            word("Sell All", 0.26, 0.7),
            word("X", 0.68, 0.24),
        ];
        assert!(matches!(
            job.tick_inner(1., (320, 180), Some(&frame), &shop),
            Tick::Wait
        ));
        assert!(matches!(
            job.tick_inner(2., (320, 180), Some(&frame), &shop),
            Tick::Input(_)
        ));
        assert!(matches!(
            job.tick_inner(3., (320, 180), Some(&frame), &shop),
            Tick::Input(_)
        ));
        let modal = [word("Sell", 0.44, 0.6), word("Cancel", 0.58, 0.6)];
        assert!(
            matches!(job.tick_inner(4., (320, 180), Some(&frame), &modal),
            Tick::Input(Motion::Tap(Point(x, y), _)) if x == 0.58 && y == 0.6)
        );
        assert!(matches!(nav.positions["confirm_sell_pos"], Point(0.4, 0.6)));
        assert!(matches!(
            job.take_sale_draft().unwrap()["confirm_sell_pos"],
            Point(0.44, 0.6)
        ));
    }

    #[test]
    fn sale_confirmation_requires_a_new_green_button() {
        let mut pixels = vec![0; 100 * 100 * 4];
        let point = Point(0.5, 0.5);
        let empty = Frame::new(&pixels, 100, 100, 400, 4, false).unwrap();
        assert!(!confirmed(&empty, point, 0.0));
        for y in 48..52 {
            for x in 46..54 {
                pixels[(y * 100 + x) * 4 + 1] = 180;
            }
        }
        let opened = Frame::new(&pixels, 100, 100, 400, 4, false).unwrap();
        assert!(confirmed(&opened, point, 0.0));
        assert!(!confirmed(&opened, point, opened.sale_color(point, true)));
    }

    fn recording_at_spawn() -> Job {
        let mut job = Job::new(Task::RecordPlace, 0., false);
        job.desktop_record = Some(1);
        job.steps.push_back(Step::Register);
        assert!(matches!(
            job.tick_without_frame(0., (1024, 768)),
            Tick::Wait
        ));
        job
    }

    #[test]
    fn recording_is_blind_even_if_every_frame_changes_or_is_missing() {
        for (w, h) in [(1024, 768), (2560, 1600), (320, 180)] {
            let mut j = Job::new(Task::RecordPlace, 0., false);
            j.desktop_record = Some(0);
            j.steps.push_back(Step::Register);
            assert!(matches!(j.tick_without_frame(0., (w, h)), Tick::Wait));
            assert!(!j.needs_frame());
            j.record_desktop(&[0x57], 1.);
            for (i, value) in [0u8, 255, 8, 120].into_iter().enumerate() {
                let blank = vec![value; w * h * 3];
                let frame = Frame::new(&blank, w, h, w * 3, 3, false).unwrap();
                assert!(matches!(j.tick(2. + i as f64 * 8., &frame), Tick::Wait));
            }
            j.record_desktop(&[], 27.);
            let (_, path) = j.finish_desktop_record(53.).unwrap();
            assert_eq!(path["legs"][0]["y"], -208000000);
            assert_eq!(path["legs"].as_array().unwrap().len(), 1);
            assert!(j.finish_desktop_record(300.).is_err());
        }
    }

    #[test]
    fn route_only_tasks_can_start_without_capture_and_never_skip_required_sales_checks() {
        let mut state = crate::Runtime {
            capture: false,
            input: true,
            ..Default::default()
        };
        for key in RESET {
            state.navigation.set_point(key, Point(0.2, 0.2)).unwrap();
        }
        state
            .navigation
            .set_point("stick_center", Point(0.1, 0.8))
            .unwrap();
        state
            .navigation
            .set_point("stick_edge", Point(0.16, 0.8))
            .unwrap();
        for place in [Place::Fish, Place::Sell] {
            state.navigation.set_path(
                place,
                Some(serde_json::from_value(crate::trail::fixture()).unwrap()),
            );
        }
        for task in [Task::RecordFish, Task::RecordSell, Task::Shop, Task::Fish] {
            state.task(task).unwrap();
            assert!(state.job.as_ref().unwrap().input_only());
            assert!(!state.needs_frame());
            assert!(matches!(
                state.headless_navigation((2560, 1600)),
                Some(crate::GameInput::Motion(Motion::Tap(..)))
            ));
            assert_eq!(state.mobile_frame_interval(crate::now()), 0);
            state.stop("중지");
        }
        for task in [Task::Sell, Task::CalibrateSale] {
            assert!(state.task(task).unwrap_err().contains("화면 캡처"));
            assert!(state.job.is_none());
        }
        assert!(!state
            .navigation
            .job(Task::Fish, 0., true)
            .unwrap()
            .input_only());
        state.input = false;
        assert!(state.task(Task::RecordFish).is_err());
    }

    #[test]
    fn mobile_capture_is_idle_during_path_and_resumes_only_for_sale_checks() {
        let mut state = crate::Runtime::default();
        let mut job = Job::new(Task::RecordFish, 0., false);
        job.steps.push_back(Step::Register);
        state.job = Some(job);
        assert_eq!(state.mobile_frame_interval(0.), 0);
        let job = state.job.as_mut().unwrap();
        assert!(matches!(
            job.tick_without_frame(0., (1280, 720)),
            Tick::Wait
        ));
        job.record_input(Input::keys(&[0x44]), 3_000);
        job.record_input(Input::default(), 128_000);
        assert_eq!(job.finish_record(1.).unwrap().len(), 1);
        assert_eq!(state.mobile_frame_interval(100.), 0);
        assert!(matches!(
            state
                .job
                .as_mut()
                .unwrap()
                .tick_without_frame(300., (1280, 720)),
            Tick::Failed(_)
        ));
        let mut sale = Job::new(Task::Sell, 0., false);
        sale.steps.push_back(Step::Check(Check::Dialog(0)));
        sale.ready_at = 5.;
        state.job = Some(sale);
        assert_eq!(state.mobile_frame_interval(4.99), 0);
        assert!(state.mobile_frame_interval(5.) > 0);
    }

    #[test]
    fn failed_walk_never_releases_the_following_interaction() {
        let mut state = crate::Runtime::default();
        let mut job = Job::new(Task::Navigate, 0., false);
        job.walking = Some(Arc::from([]));
        job.steps
            .push_back(Step::Input(Motion::Keys(&[0x45], 40), 0.));
        state.job = Some(job);
        state.input_ack(false, 12.);
        assert!(state.job.is_none());
        assert!(state.headless_navigation((800, 600)).is_none());
    }

    #[test]
    fn desktop_arrival_preserves_other_places_and_recovers_after_save_failure() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("profile.json");
        let original = crate::trail::fixture();
        let mut state = crate::Runtime {
            macro_settings: serde_json::json!({"move":{"places":[
                {"key":"fish_spot","route":original},{"key":"sell_spot","route":null}
            ]}}),
            job: Some(recording_at_spawn()),
            ..Default::default()
        };
        let previous = state.macro_settings.clone();
        assert!(state.save_arrival().is_err());
        assert!(state.job.is_some());
        state.record_desktop_sample(&[0x57], 0.);
        assert!(state.save_arrival().is_err());
        state.record_desktop_sample(&[], 0.25);
        // No settings store. Exercise the rollback and keep the recording.
        assert!(state.save_arrival().is_err());
        assert!(state.settings_error.is_some());
        assert_eq!(state.routes_version, 0);
        assert_eq!(state.macro_settings, previous);
        assert!(state.job.is_some());
        state.settings = Some(path.clone());
        state.save_arrival().unwrap();
        assert_eq!(state.routes_version, 1);
        assert!(state.navigation.desktop_move_place(1, 0.).is_ok());
        assert!(state.navigation.desktop_move_place(0, 0.).is_ok());
        assert!(state.settings_error.is_none());
        assert!(state.job.is_none());
        assert!(!state.arrive_desktop());
        let profile: crate::Profile =
            serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
        let places = &profile.macro_settings["move"]["places"];
        assert_eq!(places[0]["route"], original);
        assert!(TileRoute::available(&places[1]["route"]));
        assert!(Navigation::from_saved(&profile.macro_settings)
            .unwrap()
            .desktop_move_place(1, 0.)
            .is_ok());
    }

    #[test]
    fn desktop_sale_requires_both_routes_then_interacts_only_after_the_walk() {
        for (fish, sell) in [(true, false), (false, true), (true, true)] {
            let route = crate::trail::fixture();
            let mut nav = Navigation::from_saved(&serde_json::json!({"move":{"places":[
                {"key":"fish_spot","route":fish.then_some(&route)},
                {"key":"sell_spot","route":sell.then_some(&route)}
            ]}}))
            .unwrap();
            for key in SELL {
                nav.set_point(key, Point(0.5, 0.5)).unwrap();
            }
            let job = nav.job(Task::Sell, 0., false);
            if !fish || !sell {
                let err = job.err().unwrap();
                assert!(err.contains(if fish {
                    "판매 장소"
                } else {
                    "낚시 장소"
                }));
                continue;
            }
            let job = job.unwrap();
            let direct = nav.desktop_move_place(1, 0.).unwrap();
            assert!(matches!(direct.steps.back(), Some(Step::Wait(_))));
            for steps in [&job.steps, &job.sale.as_ref().unwrap().back] {
                assert_eq!(
                    steps
                        .iter()
                        .filter(|s| matches!(s, Step::Follow(..)))
                        .count(),
                    1
                );
            }
            let walk = job
                .steps
                .iter()
                .position(|s| matches!(s, Step::Follow(..)))
                .unwrap();
            assert!(matches!(job.steps[walk + 1], Step::Wait(_)));
            assert!(matches!(
                job.steps[walk + 2],
                Step::Input(Motion::Keys(&[0x45], _), _)
            ));
            assert!(matches!(job.steps[walk + 3], Step::Check(Check::Dialog(0))));
        }
    }

    #[test]
    fn tests_report_the_actual_stick_and_jump_step_before_acknowledgement() {
        let mut nav = Navigation::default();
        nav.set_point("stick_center", Point(0.12, 0.8)).unwrap();
        nav.set_point("stick_edge", Point(0.18, 0.8)).unwrap();
        nav.set_point("jump_btn", Point(0.84, 0.8)).unwrap();
        let mut job = nav.job(Task::StickTest, 0., false).unwrap();
        for (i, (dx, dy, key)) in [(0, -1, "W"), (-1, 0, "A"), (0, 1, "S"), (1, 0, "D")]
            .into_iter()
            .enumerate()
        {
            let tick = job.tick_inner(i as f64 * 1.3, (1280, 720), None, &[]);
            assert!(
                matches!(tick, Tick::Input(Motion::Stick { x,y,ms:800,jump:None,.. }) if x==dx && y==dy)
            );
            assert!(job.message().contains(key));
        }
        assert!(matches!(
            job.tick_inner(5.3, (1280, 720), None, &[]),
            Tick::Done { .. }
        ));
        let mut job = nav.job(Task::JumpTest, 0., false).unwrap();
        assert!(matches!(
            job.tick_inner(0., (1280, 720), None, &[]),
            Tick::Input(Motion::Tap(..))
        ));
        assert!(job.message().contains("제자리"));
        assert!(matches!(
            job.tick_inner(1., (1280, 720), None, &[]),
            Tick::Input(Motion::Stick { jump: Some(_), .. })
        ));
        assert!(job.message().contains("이동"));
    }
    #[test]
    fn a_running_route_stops_when_the_capture_dimensions_change() {
        let mut nav = Navigation::default();
        nav.set_point("stick_center", Point(0.12, 0.8)).unwrap();
        nav.set_point("stick_edge", Point(0.18, 0.8)).unwrap();
        let pixels = vec![0; 32 * 32 * 4];
        let first = Frame::new(&pixels, 32, 32, 128, 4, false).unwrap();
        let rotated = Frame::new(&pixels, 16, 32, 128, 4, false).unwrap();
        let mut job = nav.job(Task::StickTest, 0.0, false).unwrap();
        assert!(matches!(
            job.tick(0.0, &first),
            Tick::Input(Motion::Stick { .. })
        ));
        assert!(matches!(job.tick(0.9, &rotated), Tick::Failed(_)));
    }
    #[test]
    fn legacy_trace_is_preserved_but_only_new_routes_can_be_used() {
        let nav: Navigation =
            serde_json::from_value(serde_json::json!({"fishTrace":[{"k":"F","t":120,"a":true}]}))
                .unwrap();
        assert_eq!(nav.route_parts(Place::Fish), 0);
        assert_eq!(
            serde_json::to_value(&nav).unwrap()["fishTrace"][0]["t"],
            120
        );
        let mut edited = nav;
        edited.set_path(
            Place::Fish,
            Some(serde_json::from_value(crate::trail::fixture()).unwrap()),
        );
        assert!(edited.fish_trace.is_empty());
        assert_eq!(edited.route_parts(Place::Fish), 2);
    }
}
