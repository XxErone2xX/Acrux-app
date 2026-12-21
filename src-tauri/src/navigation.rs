use crate::ocr::Word;
use crate::vision::{Frame, Point, Rect};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, VecDeque};

use crate::trail::{Decision, Follower, Recording, Spawn, TerrainIssue, TileRoute};

const ARRIVAL_TIMEOUT: &str = "도착 확인 시간이 지났습니다. 게임에서 멈춘 뒤 F6을 다시 누르세요.";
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
            || self.tilt > 10
            || self.zoom > 10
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

    // The reset puts the character at spawn. Camera controls do not move
    // the character; no directional input is issued before visual lock.
    fn spawn(&self, steps: &mut VecDeque<Step>) -> Result<(), &'static str> {
        if let Some(desktop) = &self.desktop {
            steps.push_back(Step::Wait(0.2));
            key(steps, &[0x1b], 40, 0.5);
            key(steps, &[0x52], 40, 0.5);
            key(steps, &[0x0d], 40, desktop.reset_wait.max(0.5));
            if desktop.tilt_px > 0 || desktop.o_time > 0. {
                steps.push_back(Step::Input(
                    Motion::Tilt {
                        pixels: desktop.tilt_px,
                        ms: millis(desktop.o_time),
                    },
                    0.4,
                ));
            }
        } else {
            let reset = self
                .points(&RESET)
                .ok_or("스폰 재설정용 메뉴 · 재설정 · 확인 위치를 지정하세요.")?;
            for (point, wait) in reset.into_iter().zip([0.8, 0.8, self.options.reset_wait]) {
                tap(steps, point, wait);
            }
            for _ in 0..self.options.zoom {
                steps.push_back(Step::Input(Motion::Pinch, 0.6));
            }
            for _ in 0..self.options.tilt {
                steps.push_back(Step::Input(Motion::Swipe, 0.4));
            }
        }
        Ok(())
    }

    fn follow(
        &self,
        route: Option<&TileRoute>,
        steps: &mut VecDeque<Step>,
    ) -> Result<(), &'static str> {
        let path = route.ok_or("스폰에서 출발하는 타일 경로를 먼저 지정하세요.")?;
        let input = if self.desktop.is_some() {
            Controls::Desktop
        } else {
            let Motion::Stick { center, edge, .. } = self.stick(0, -1, 1, false)? else {
                unreachable!()
            };
            let jump = self.positions.get("jump_btn").copied();
            if path.requires_jump() && jump.is_none() {
                return Err("점프 버튼을 먼저 지정하세요.");
            }
            Controls::Mobile { center, edge, jump }
        };
        let follower = Follower::new(path.clone())?;
        self.spawn(steps)?;
        steps.push_back(Step::Follow(Box::new(follower), input));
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
        self.follow(route, steps)?;
        if matches!(place, Place::Sell) {
            self.seller_view(steps);
        }
        Ok(())
    }

    // Leave top-down only after confirmed arrival. The return route
    // re-establishes the recording angle at spawn.
    fn seller_view(&self, steps: &mut VecDeque<Step>) {
        if let Some(desktop) = self.desktop.as_ref().filter(|d| d.tilt_px > 0) {
            steps.push_back(Step::Input(
                Motion::Tilt {
                    pixels: -desktop.tilt_px.min(160),
                    ms: 0,
                },
                0.35,
            ));
        }
    }

    pub fn desktop_move_place(&self, index: usize, now: f64) -> Result<Job, &'static str> {
        let place = self
            .desktop
            .as_ref()
            .and_then(|d| d.places.get(index))
            .ok_or("이동할 장소를 찾을 수 없습니다.")?;
        let mut job = Job::new(Task::Navigate, now, false);
        self.follow(place.route.as_ref(), &mut job.steps)?;
        if place.key == "sell_spot" {
            self.seller_view(&mut job.steps);
        }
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
        job.reference = places
            .iter()
            .enumerate()
            .filter(|(i, _)| *i != index)
            .find_map(|(_, p)| p.route.as_ref()?.spawn_reference());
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
                let other = if action == Task::RecordFish {
                    Place::Sell
                } else {
                    Place::Fish
                };
                job.reference = self.path(other).and_then(TileRoute::spawn_reference);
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

#[cfg(target_os = "android")]
impl Task {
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
    Swipe,
    Pinch,
    Keys(&'static [u16], u32),
    Tilt {
        pixels: i32,
        ms: u32,
    },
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
            Self::Keys(_, ms) | Self::Tilt { ms, .. } => *ms,
            Self::Swipe => 250,
            Self::Pinch => 300,
        }) / 1000.0
    }
}

enum Controls {
    Desktop,
    Mobile {
        center: Point,
        edge: Point,
        jump: Option<Point>,
    },
}
impl Controls {
    fn pulse(&self, step: &crate::trail::Step) -> Motion {
        let (x, y) = step.direction;
        let ms = if step.jump {
            260
        } else if x != 0 && y != 0 {
            105
        } else {
            125
        };
        match self {
            Controls::Desktop => {
                let keys: &'static [u16] = match (x, y, step.jump) {
                    (0, -1, false) => &[0x57],
                    (0, 1, false) => &[0x53],
                    (-1, 0, false) => &[0x41],
                    (1, 0, false) => &[0x44],
                    (-1, -1, false) => &[0x57, 0x41],
                    (1, -1, false) => &[0x57, 0x44],
                    (-1, 1, false) => &[0x53, 0x41],
                    (1, 1, false) => &[0x53, 0x44],
                    (0, -1, true) => &[0x57, 0x20],
                    (0, 1, true) => &[0x53, 0x20],
                    (-1, 0, true) => &[0x41, 0x20],
                    (1, 0, true) => &[0x44, 0x20],
                    (-1, -1, true) => &[0x57, 0x41, 0x20],
                    (1, -1, true) => &[0x57, 0x44, 0x20],
                    (-1, 1, true) => &[0x53, 0x41, 0x20],
                    (1, 1, true) => &[0x53, 0x44, 0x20],
                    _ => unreachable!(),
                };
                Motion::Keys(keys, ms)
            }
            Controls::Mobile { center, edge, jump } => Motion::Stick {
                center: *center,
                edge: *edge,
                x: x as i8,
                y: y as i8,
                jump: if step.jump { *jump } else { None },
                ms,
            },
        }
    }
}

enum Step {
    Input(Motion, f64),
    Wait(f64),
    Check(Check),
    Register,
    Follow(Box<Follower>, Controls),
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
    pub deadline: f64,
    pub recording_at: Option<f64>,
    steps: VecDeque<Step>,
    sale: Option<Sale>,
    sale_draft: Option<BTreeMap<String, Point>>,
    resume: bool,
    desktop_record: Option<usize>,
    arrival_until: Option<f64>,
    record_error: Option<&'static str>,
    recording: Option<Recording>,
    pub control_areas: Vec<Rect>,
    test_step: Option<&'static str>,
    signup: Option<f64>,
    tracking_paused: bool,
    spawn_mismatch: bool,
    registration_issue: Option<TerrainIssue>,
    candidate: Option<Recording>,
    reference: Option<Spawn>,
    picking: bool,
    left: bool,
    space: bool,
    pub tile_log: Option<String>,
}

impl Job {
    fn new(action: Task, now: f64, resume: bool) -> Self {
        Self {
            action,
            geometry: None,
            started: false,
            ready_at: now,
            deadline: now + 30.0,
            recording_at: None,
            steps: VecDeque::new(),
            sale: None,
            sale_draft: None,
            resume,
            desktop_record: None,
            arrival_until: None,
            record_error: None,
            recording: None,
            control_areas: vec![],
            test_step: None,
            signup: None,
            tracking_paused: false,
            spawn_mismatch: false,
            registration_issue: None,
            candidate: None,
            reference: None,
            picking: false,
            left: false,
            space: false,
            tile_log: None,
        }
    }

    pub fn message(&self) -> &'static str {
        if let Some(step) = self.test_step {
            return step;
        }
        if self.arrival_pending() {
            return "도착 확인 중 · 움직이지 말고 게임 화면을 유지하세요.";
        }
        if let Some(error) = self.record_error {
            return error;
        }
        if self.picking {
            return "스폰에서 보이는 바닥을 선택하세요.";
        }
        if let Some(rec) = self
            .recording
            .as_ref()
            .filter(|rec| rec.paused(crate::now()))
        {
            return rec.pause_message();
        }
        if self.desktop_recording() {
            return "스폰 타일 기록 · 보이는 바닥을 클릭하거나 직접 걸어간 뒤 F6을 누르세요.";
        }
        match self.steps.front() {
            Some(Step::Register) => {
                return self.registration_issue.map_or(
                    "스폰 지형 확인 중 · 탑뷰를 유지하세요.",
                    TerrainIssue::message,
                )
            }
            Some(Step::Follow(f, _)) if f.progress().0 == 0 => return "스폰 타일 대조 중",
            Some(Step::Follow(..)) => return "지형을 확인하며 타일 이동 중",
            _ => {}
        }
        match (self.action, self.recording_at) {
            (_, Some(_)) => "길 기록 중 · 보이는 바닥은 [목적지 타일], 직접 걸어간 뒤에는 [도착]",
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

    pub fn desktop_recording(&self) -> bool {
        self.desktop_record.is_some() && self.recording_at.is_some()
    }

    pub fn recording_status(&self, now: f64) -> Option<(usize, f64)> {
        Some((self.desktop_record?, (now - self.recording_at?).max(0.)))
    }

    pub fn record_desktop(&mut self, keys: &[u16], left: bool, point: Point, now: f64) {
        if let Some(rec) = self.recording.as_mut() {
            let select = left && !self.left && valid_point(&point);
            if select || !keys.is_empty() {
                rec.target = keys.is_empty().then_some(point);
                self.arrival_until = None;
                self.record_error = None;
            }
            let space = keys.contains(&0x20);
            if space && !self.space {
                rec.jumps.push(now);
            }
            self.space = space;
            self.left = left;
        }
    }
    pub fn arrival_failed(&mut self, reason: &'static str) {
        self.arrival_until = None;
        self.record_error = Some(reason);
    }

    pub fn arrival_pending(&self) -> bool {
        self.arrival_until.is_some()
    }

    pub fn expire_arrival(&mut self, now: f64) -> bool {
        if self.arrival_until.is_some_and(|end| now >= end) {
            self.arrival_failed(ARRIVAL_TIMEOUT);
            return true;
        }
        false
    }

    pub fn finish_desktop_record(
        &mut self,
        now: f64,
    ) -> Result<Option<(usize, serde_json::Value)>, &'static str> {
        if !self.desktop_recording() {
            return Err("스폰에서 경로를 기록하는 중에 눌러 주세요.");
        }
        if self.expire_arrival(now) {
            return Err(ARRIVAL_TIMEOUT);
        }
        self.record_error = None;
        let recording = self.recording.as_ref().ok_or("스폰 타일이 없습니다.")?;
        if !recording.has_recent_view(now) {
            // Focus can leave the game while clicking Arrived. Never commit
            // a stale last position or extend the deadline on each poll.
            self.arrival_until.get_or_insert(now + 3.);
            return Ok(None);
        }
        self.arrival_until = None;
        let path = recording.finish(now)?;
        Ok(Some((
            self.desktop_record.unwrap(),
            serde_json::to_value(path).map_err(|_| "길을 저장할 수 없습니다.")?,
        )))
    }
    #[cfg(any(test, target_os = "android"))]
    pub fn recording_paused(&self, now: f64) -> Option<bool> {
        Some(self.picking || self.recording.as_ref()?.paused(now))
    }
    #[cfg(any(test, target_os = "android"))]
    pub fn picking_goal(&mut self, active: bool, now: f64) {
        if let Some(rec) = self.recording.as_mut() {
            self.picking = active;
            if !active {
                rec.resume_after_picker(now);
            }
        }
    }
    #[cfg(any(test, target_os = "android"))]
    pub fn mobile_target(&mut self, p: Point) -> Result<(), &'static str> {
        if !valid_point(&p) {
            return Err("화면 안의 타일을 선택하세요.");
        }
        self.recording
            .as_mut()
            .ok_or("길 기록 중이 아닙니다.")?
            .select_spawn_tile(p)
    }
    #[cfg(target_os = "android")]
    pub fn mobile_jump(&mut self, now: f64) {
        if let Some(recording) = self.recording.as_mut() {
            recording.target = None;
            recording.jumps.push(now);
        }
    }
    #[cfg(target_os = "android")]
    pub fn finish_mobile(&self, now: f64) -> Result<TileRoute, &'static str> {
        self.recording
            .as_ref()
            .ok_or("길 기록 중이 아닙니다.")?
            .finish(now)
    }

    pub fn take_sale_draft(&mut self) -> Option<BTreeMap<String, Point>> {
        self.sale_draft.take()
    }

    fn recording_expired(&self, now: f64) -> bool {
        self.recording_at.is_some_and(|start| now - start >= 300.)
    }

    pub fn frame_due(&self, now: f64) -> bool {
        self.needs_frame()
            && (self.recording_expired(now) || (now >= self.ready_at && !self.picking))
    }

    pub fn needs_frame(&self) -> bool {
        self.recording.is_some()
            || matches!(
                self.steps.front(),
                Some(Step::Check(_) | Step::Register | Step::Follow(..))
            )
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
        if self.picking {
            return Tick::Wait;
        }
        if let Some(rec) = self.recording.as_mut() {
            self.ready_at = now + 0.10;
            if let Err(e) = rec.sample(frame.unwrap(), now, &self.control_areas) {
                if let Some(reason) = rec.issue {
                    self.tile_log = Some(format!("지형 확인 실패 · {}", reason.message()));
                }
                return Tick::Failed(e);
            }
            if rec.paused(now) != self.tracking_paused {
                self.tracking_paused = rec.paused(now);
                let (samples, last) = rec.observation();
                let event = if self.tracking_paused {
                    "지형 추적 일시 정지"
                } else {
                    "지형 추적 재개"
                };
                let mut message = format!(
                    "{event} · {}×{} · 기준 표본 {samples}개 · 가림 영역 {}개 · 마지막 일치 {:.2}초 전",
                    geometry.0, geometry.1, self.control_areas.len(), now - last
                );
                if let Some(reason) = rec.issue {
                    message.push_str(" · ");
                    message.push_str(reason.message());
                }
                self.tile_log = Some(message);
            }
            return Tick::Wait;
        }
        let Some(step) = self.steps.pop_front() else {
            return Tick::Done {
                resume: self.resume,
                sold: self.sale.as_ref().map(|sale| sale.sold),
                message: match self.action {
                    Task::Sell => "판매 후 낚시 장소로 돌아왔습니다.",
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
                let frame = frame.unwrap();
                if now - *self.signup.get_or_insert(now) > 6. {
                    self.tile_log = Some(format!(
                        "스폰 등록 실패 · {}×{} · 가림 영역 {}개",
                        geometry.0,
                        geometry.1,
                        self.control_areas.len()
                    ));
                    return Tick::Failed(if self.spawn_mismatch {
                        "기존 경로와 스폰 지형이 다릅니다. 같은 위치와 탑뷰, 줌으로 다시 시도하세요."
                    } else if let Some(reason) = self.registration_issue {
                        reason.message()
                    } else {
                        "스폰 지형을 연속으로 확인하지 못했습니다. 화면을 가리지 말고 탑뷰에서 잠시 멈춰 주세요."
                    });
                }
                self.ready_at = now + 0.12;
                let observed = Recording::register(frame, now, &self.control_areas);
                self.registration_issue = observed.as_ref().err().copied();
                self.spawn_mismatch = false;
                let next = observed.ok().filter(|rec| {
                    self.spawn_mismatch = self.reference.as_ref().is_some_and(|r| !r.matches(rec));
                    !self.spawn_mismatch
                });
                let previous = self.candidate.take();
                if let Some(rec) = next
                    .as_ref()
                    .filter(|rec| previous.is_some_and(|prev| prev.agrees(rec)))
                {
                    let samples = rec.observation().0;
                    self.recording = next;
                    self.recording_at = Some(now);
                    self.tile_log = Some(format!(
                        "스폰 원점 (0, 0, 0) · 타일 기록 시작 · {}×{} · 기준 표본 {samples}개",
                        geometry.0, geometry.1
                    ));
                } else {
                    self.candidate = next;
                    self.steps.push_front(Step::Register);
                }
                Tick::Wait
            }
            Step::Follow(mut path, driver) => {
                let (index, total) = path.progress();
                let output = match path.observe(frame.unwrap(), now) {
                    Err(error) => return Tick::Failed(error),
                    Ok(Decision::Arrived) => {
                        self.tile_log =
                            Some(format!("스폰 경로 {total}/{total} · 목적지 지형 확인"));
                        return Tick::Wait;
                    }
                    Ok(Decision::Wait) => {
                        if index == 0 && path.progress().0 > 0 {
                            self.tile_log =
                                Some("스폰 지형 대조 완료 · 첫 경유 지점을 찾는 중".into());
                        }
                        self.ready_at = now + 0.10;
                        Tick::Wait
                    }
                    Ok(Decision::Move(next)) => {
                        self.tile_log = Some(format!(
                            "스폰 경로 {index}/{total} | 메이저 {} / 마이너 {} | 게임 ({}, {}) px | 방향 ({}, {}){}",
                            next.tile.major, next.tile.minor, next.pixel.0, next.pixel.1,
                            next.direction.0, next.direction.1, if next.jump { " · 점프" } else { "" }
                        ));
                        let motion = driver.pulse(&next);
                        self.ready_at =
                            now + motion.seconds() + if next.jump { 0.55 } else { 0.10 };
                        Tick::Input(motion)
                    }
                };
                self.steps.push_front(Step::Follow(path, driver));
                output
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
                if frame.sale_color(sale.all, false) < 0.035 {
                    let Some(button) = sell_all_label(words, sale.all) else {
                        if tries < 3 {
                            self.steps.push_front(Step::Check(Check::Shop(tries + 1)));
                            self.ready_at = now + 0.55;
                            return Tick::Wait;
                        }
                        return Tick::Failed("Sell All을 찾지 못했습니다. 상점 위치를 확인하세요.");
                    };
                    sale.all = button;
                }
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

fn millis(seconds: f64) -> u32 {
    (seconds * 1000.0).round() as u32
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
    o_time: f64,
    tilt_px: i32,
    margin: f64,
    places: Vec<DesktopPlace>,
}

impl Default for DesktopMove {
    fn default() -> Self {
        Self {
            reset_wait: 3.5,
            o_time: 2.5,
            tilt_px: 800,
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
            && (0.0..=30.).contains(&self.o_time)
            && (0..=3000).contains(&self.tilt_px)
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
    pub fn from_saved(config: &serde_json::Value) -> Result<Self, &'static str> {
        let fish = &config["mfish"];
        let mut positions = serde_json::Map::new();
        for key in ["dialog_pos"] {
            positions.insert(key.into(), config["base"][key].clone());
        }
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
            return Err("이동 시간이나 카메라 설정을 확인하세요.");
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
    fn mobile_walk_requires_new_frames_even_after_reset_and_camera_alignment() {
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
        let mut resets = 0;
        for i in 0..16 {
            if job.needs_frame() {
                break;
            }
            match job.tick_without_frame(i as f64 * 5., (320, 180)) {
                Tick::Input(Motion::Tap(..)) => resets += 1,
                Tick::Input(Motion::Pinch | Motion::Swipe) => {}
                _ => panic!("unexpected input before observing spawn"),
            }
        }
        assert_eq!(resets, 3);
        assert!(matches!(
            job.tick_without_frame(90., (320, 180)),
            Tick::Observe
        ));
        let bytes = vec![0; 320 * 180 * 3];
        let blank = Frame::new(&bytes, 320, 180, 320 * 3, 3, false).unwrap();
        assert!(matches!(job.tick(91., &blank), Tick::Wait));
        assert!(matches!(job.tick(95., &blank), Tick::Failed(_)));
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
                        Step::Input(Motion::Tilt { .. }, _)
                        | Step::Wait(_)
                        | Step::Register
                        | Step::Follow(..) => {}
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
        use crate::trail::tests::{frame, terrain};
        let bytes = terrain(0);
        let mut job = Job::new(Task::RecordPlace, 0., false);
        job.desktop_record = Some(1);
        job.steps.push_back(Step::Register);
        for t in [0., 0.2] {
            assert!(matches!(job.tick(t, &frame(&bytes)), Tick::Wait));
        }
        assert!(job.desktop_recording());
        job
    }

    #[test]
    fn failed_registration_explains_the_last_observation() {
        let blank = vec![50; 1024 * 768 * 4];
        let frame = crate::trail::tests::frame(&blank);
        let mut job = Job::new(Task::RecordPlace, 0., false);
        job.steps.push_back(Step::Register);
        job.spawn_mismatch = true;
        assert!(matches!(job.tick(0., &frame), Tick::Wait));
        assert_eq!(job.message(), TerrainIssue::NoDetail.message());
        assert!(
            matches!(job.tick(6.2, &frame), Tick::Failed(reason) if reason == TerrainIssue::NoDetail.message())
        );
    }

    #[test]
    fn mobile_recording_waits_for_the_deadline_but_not_past_expiry() {
        let mut state = crate::Runtime::default();
        state.job = Some(recording_at_spawn());
        assert_eq!(state.mobile_frame_interval(0.25), 0);
        assert_eq!(state.mobile_frame_interval(0.33), 30);
        state.job.as_mut().unwrap().picking_goal(true, 0.34);
        assert_eq!(state.mobile_frame_interval(2.), 0);
        assert_eq!(state.mobile_frame_interval(301.), 30);
    }

    #[test]
    fn frame_deadline_skips_capture_until_the_next_observation() {
        let mut job = recording_at_spawn();
        assert!(!job.frame_due(0.25));
        assert!(job.frame_due(0.33));
        assert!(matches!(
            job.tick_without_frame(0.33, (1024, 768)),
            Tick::Observe
        ));
        job.picking_goal(true, 0.34);
        assert!(!job.frame_due(0.5));
        job.picking_goal(false, 0.6);
        assert!(job.frame_due(1.));
    }

    #[test]
    fn delayed_arrival_rechecks_terrain_and_expires_without_late_writes() {
        use crate::trail::tests::{frame, terrain};
        let mut job = recording_at_spawn();
        job.tick(0.4, &frame(&terrain(6)));
        assert!(job.finish_desktop_record(1.11).unwrap().is_none());
        assert!(job.arrival_pending());
        job.tick(1.2, &frame(&vec![0; 1024 * 768 * 4]));
        assert!(job.finish_desktop_record(1.21).unwrap().is_none());
        job.tick(1.4, &frame(&terrain(6)));
        let (i, route) = job.finish_desktop_record(1.41).unwrap().unwrap();
        assert_eq!(i, 1);
        assert!(TileRoute::available(&route));
        assert!(!job.arrival_pending());

        assert!(job.finish_desktop_record(3.).unwrap().is_none());
        assert!(job.finish_desktop_record(5.9).unwrap().is_none());
        job.tick(6.1, &frame(&terrain(6)));
        assert!(job.finish_desktop_record(6.1).is_err());
        assert!(!job.arrival_pending());
        assert!(job.desktop_recording());
        assert!(job.finish_desktop_record(7.).unwrap().is_none());
        job.record_desktop(&[0x57], false, Point(0., 0.), 7.2);
        assert!(!job.arrival_pending());
    }

    #[test]
    fn desktop_arrival_preserves_other_places_and_recovers_after_save_failure() {
        use crate::trail::tests::{frame, terrain};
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
        let observe = |state: &mut crate::Runtime, bytes: &[u8]| {
            let job = state.job.as_mut().unwrap();
            job.ready_at = 0.;
            state.frame(&frame(bytes));
        };
        let spawn = terrain(0);
        observe(&mut state, &spawn);
        assert!(state.save_arrival().is_err());
        assert!(state.job.is_some());
        state.record_desktop_sample(&[], true, Point(0.59375, 0.5), crate::now());
        // No settings store. Exercise the rollback and keep the recording.
        observe(&mut state, &spawn);
        assert!(state.save_arrival().is_err());
        assert!(state.settings_error.is_some());
        assert_eq!(state.routes_version, 0);
        assert_eq!(state.macro_settings, previous);
        assert!(state.job.is_some());
        state.settings = Some(path.clone());
        observe(&mut state, &vec![0; spawn.len()]);
        assert!(!state.save_arrival().unwrap());
        assert!(!path.exists());
        observe(&mut state, &spawn);
        assert_eq!(state.routes_version, 1);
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
    fn desktop_sale_requires_both_routes_and_leaves_top_view_only_at_the_seller() {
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
            assert!(matches!(
                direct.steps.back(),
                Some(Step::Input(
                    Motion::Tilt {
                        pixels: -160,
                        ms: 0
                    },
                    _
                ))
            ));
            assert!(!job
                .sale
                .as_ref()
                .unwrap()
                .back
                .iter()
                .any(|step| matches!(step,Step::Input(Motion::Tilt{pixels,..},_) if *pixels < 0)));
            let adjust = job
                .steps
                .iter()
                .position(|s| {
                    matches!(
                        s,
                        Step::Input(
                            Motion::Tilt {
                                pixels: -160,
                                ms: 0
                            },
                            _
                        )
                    )
                })
                .unwrap();
            assert!(matches!(job.steps[adjust - 2], Step::Follow(..)));
            assert!(matches!(
                job.steps[adjust + 1],
                Step::Input(Motion::Keys(&[0x45], _), _)
            ));
            assert!(matches!(
                job.steps[adjust + 2],
                Step::Check(Check::Dialog(0))
            ));
        }
    }

    #[test]
    fn picker_blocks_recording_input_and_moving_invalidates_spawn_selection() {
        use crate::trail::tests::{frame, terrain};
        let bytes = terrain(0);
        let spawn = frame(&bytes);
        let mut job = Job::new(Task::RecordFish, 0., false);
        assert_eq!(job.recording_paused(0.), None);
        job.steps.push_back(Step::Register);
        assert!(matches!(job.tick(0., &spawn), Tick::Wait));
        assert!(matches!(job.tick(0.2, &spawn), Tick::Wait));
        assert_eq!(job.recording_paused(0.2), Some(false));
        job.picking_goal(true, 0.3);
        assert_eq!(job.recording_paused(0.4), Some(true));
        assert!(matches!(
            job.tick(9., &frame(&vec![0; bytes.len()])),
            Tick::Wait
        ));
        job.picking_goal(false, 10.);
        let p = Point(0.6, 0.5);
        assert!(job.mobile_target(p).is_ok());
        assert_eq!(job.recording_paused(10.), Some(false));
        assert!(matches!(job.tick(10.1, &frame(&terrain(6))), Tick::Wait));
        assert!(job.mobile_target(p).is_err());
        assert_eq!(job.recording_paused(11.), Some(true));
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
