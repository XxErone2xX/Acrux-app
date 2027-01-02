use crate::{
    runtime,
    vision::{Frame, Point},
    Action, GameInput, Motion, Place, Task,
};
use jni::{
    objects::{JByteBuffer, JClass, JObject, JString, JValue},
    sys::{jboolean, jdouble, jint, jintArray, jlong, jstring},
    JNIEnv,
};
use tauri::{
    plugin::{Builder, PluginHandle, TauriPlugin},
    Manager, Wry,
};

pub fn plugin() -> TauriPlugin<Wry> {
    Builder::new("acrux-android")
        .setup(|app, api| {
            app.manage(api.register_android_plugin("com.acrux.next", "AndroidSetup")?);
            Ok(())
        })
        .build()
}

pub fn setup(
    app: &tauri::AppHandle,
    action: &str,
    options: Option<serde_json::Value>,
) -> Result<(), String> {
    let command = match action {
        "accessibility" => "accessibility",
        "capture" => "capture",
        "stopCapture" => "stopCapture",
        "serverMenu" => "serverMenu",
        "itemMenu" => "itemMenu",
        "updateApp" => "updateApp",
        "guide" => "guide",
        "overlay" => "overlay",
        "appInfo" => "appInfo",
        "donate" => "donate",
        "biome" => "biome",
        _ => return Err("알 수 없는 준비 작업입니다.".into()),
    };
    app.state::<PluginHandle<Wry>>()
        .run_mobile_plugin::<()>(command, options)
        .map_err(|err| err.to_string())
}

pub fn report_options(
    app: &tauri::AppHandle,
    options: serde_json::Value,
) -> Result<serde_json::Value, String> {
    app.state::<PluginHandle<Wry>>()
        .run_mobile_plugin("reportOptions", options)
        .map_err(|e| e.to_string())
}
#[no_mangle]
extern "system" fn Java_com_acrux_next_Native_reportLog(
    env: JNIEnv,
    _: JClass,
    since: jni::sys::jlong,
) -> jstring {
    let state = runtime();
    let text = state
        .log
        .iter()
        .filter(|(t, _)| *t * 1000. >= since as f64)
        .map(|(_, m)| m.as_str())
        .collect::<Vec<_>>()
        .join("\n");
    env.new_string(text)
        .map_or(std::ptr::null_mut(), |s| s.into_raw())
}
#[no_mangle]
extern "system" fn Java_com_acrux_next_Native_reportEvents(
    env: JNIEnv,
    _: JClass,
    after: jni::sys::jlong,
    since: jni::sys::jlong,
) -> jstring {
    let state = runtime();
    let first = state.log_seq.saturating_sub(state.log.len() as u64) + 1;
    let lines: Vec<_> = state
        .log
        .iter()
        .zip(first..)
        .filter(|((time, _), seq)| *seq > after.max(0) as u64 && *time * 1000. >= since as f64)
        .map(|((_, message), _)| message)
        .collect();
    let json = serde_json::json!([state.log_seq, lines]).to_string();
    env.new_string(json)
        .map_or(std::ptr::null_mut(), |s| s.into_raw())
}

pub fn clipboard(
    app: &tauri::AppHandle,
    action: &str,
    text: Option<String>,
) -> Result<String, String> {
    let v: serde_json::Value = app
        .state::<PluginHandle<Wry>>()
        .run_mobile_plugin(
            "routeClipboard",
            serde_json::json!({"action":action,"text":text.unwrap_or_default()}),
        )
        .map_err(|e| e.to_string())?;
    Ok(v["text"].as_str().unwrap_or("").into())
}

pub fn open_url(app: &tauri::AppHandle, url: &str) -> Result<(), String> {
    app.state::<PluginHandle<Wry>>()
        .run_mobile_plugin::<()>("openUrl", serde_json::json!({"url": url}))
        .map_err(|error| error.to_string())
}

static APP: std::sync::OnceLock<tauri::AppHandle> = std::sync::OnceLock::new();
static GAME_VISIBLE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

pub fn game_available() -> bool {
    GAME_VISIBLE.load(std::sync::atomic::Ordering::Acquire)
}

pub fn remember_app(app: tauri::AppHandle) {
    let _ = APP.set(app);
}

pub struct Foreground(Option<String>);
impl Foreground {
    pub fn stay_in_game(&mut self) {
        self.0 = None;
    }
}
impl Drop for Foreground {
    fn drop(&mut self) {
        let Some(package) = self.0.take() else { return };
        if let Some(app) = APP.get() {
            let _ = app.state::<PluginHandle<Wry>>().run_mobile_plugin::<()>(
                "restorePackage",
                serde_json::json!({"packageName": package}),
            );
        }
    }
}

pub fn bring_game_forward() -> Result<Foreground, String> {
    use std::{sync::atomic::Ordering, thread, time::Duration};
    if GAME_VISIBLE.load(Ordering::Acquire) {
        return Ok(Foreground(None));
    }
    let app = APP.get().ok_or("Android 연결을 준비하지 못했습니다.")?;
    let result: serde_json::Value = app
        .state::<PluginHandle<Wry>>()
        .run_mobile_plugin("bringGameForward", ())
        .map_err(|error| error.to_string())?;
    let guard = Foreground(
        result["previous"]
            .as_str()
            .filter(|value| !value.is_empty())
            .map(ToOwned::to_owned),
    );
    for _ in 0..30 {
        if GAME_VISIBLE.load(Ordering::Acquire) {
            thread::sleep(Duration::from_millis(1000));
            return Ok(guard);
        }
        thread::sleep(Duration::from_millis(100));
    }
    Err("Roblox를 앞으로 가져오지 못했습니다.".into())
}

pub fn refresh_biome() -> Result<(), String> {
    let app = APP.get().ok_or("Android 연결을 준비하지 못했습니다.")?;
    setup(app, "biome", Some(serde_json::json!({"action": "refresh"})))
        .map_err(|_| "바이옴 로그 감시 서비스를 시작하거나 중지하지 못했습니다.".to_owned())
}

pub fn join_game(url: &str) -> Result<(), String> {
    let app = APP.get().ok_or("Android 연결을 준비하지 못했습니다.")?;
    app.state::<PluginHandle<Wry>>()
        .run_mobile_plugin::<()>("biomeJoin", serde_json::json!({"url": url}))
        .map_err(|_| "Roblox 비공개 서버를 열지 못했습니다.".to_string())
}

pub fn rejoin(url: &str, generation: i32) -> Result<(), String> {
    let app = APP.get().ok_or("Android 연결을 준비하지 못했습니다.")?;
    app.state::<PluginHandle<Wry>>()
        .run_mobile_plugin::<()>(
            "rejoin",
            serde_json::json!({"url": url, "generation": generation}),
        )
        .map_err(|error| error.to_string())
}

#[no_mangle]
extern "system" fn Java_com_acrux_next_Native_debugGeometry(
    env: JNIEnv,
    _: JClass,
    enabled: jboolean,
) -> jstring {
    let state = runtime();
    if !state.fishing.phase.active() || enabled == 0 && !state.fishing.testing() {
        return std::ptr::null_mut();
    }
    env.new_string(state.fishing.debug_geometry().to_string())
        .map_or(std::ptr::null_mut(), |string| string.into_raw())
}

#[no_mangle]
extern "system" fn Java_com_acrux_next_Native_gameVisible(_: JNIEnv, _: JClass, visible: jboolean) {
    GAME_VISIBLE.store(visible != 0, std::sync::atomic::Ordering::Release);
}

#[no_mangle]
extern "system" fn Java_com_acrux_next_Native_gestureAck(
    _: JNIEnv,
    _: JClass,
    generation: jint,
    ok: jboolean,
) {
    let mut state = runtime();
    if state.generation == generation && (state.coordinator.has_job() || state.job.is_some()) {
        state.input_ack(ok != 0, crate::now());
    }
}

#[no_mangle]
extern "system" fn Java_com_acrux_next_Native_capture(_: JNIEnv, _: JClass, ready: jboolean) {
    let mut state = runtime();
    state.capture = ready != 0;
    if !state.capture && !state.standalone_route() {
        state.stop("화면 캡처가 종료됐습니다.");
    }
}

#[no_mangle]
extern "system" fn Java_com_acrux_next_Native_accessibility(_: JNIEnv, _: JClass, ready: jboolean) {
    let mut state = runtime();
    state.input = ready != 0;
    if !state.input {
        state.stop("접근성 서비스 연결이 종료됐습니다.");
    }
}

#[no_mangle]
extern "system" fn Java_com_acrux_next_Native_active(_: JNIEnv, _: JClass) -> jboolean {
    runtime().phase().active().into()
}

#[no_mangle]
extern "system" fn Java_com_acrux_next_Native_frameIntervalMs(_: JNIEnv, _: JClass) -> jint {
    runtime().mobile_frame_interval(crate::now()) as jint
}

#[no_mangle]
extern "system" fn Java_com_acrux_next_Native_inputCurrent(
    _: JNIEnv,
    _: JClass,
    generation: jint,
) -> jboolean {
    runtime().input_current(generation).into()
}

#[no_mangle]
extern "system" fn Java_com_acrux_next_Native_overlayPhase(_: JNIEnv, _: JClass) -> jint {
    match runtime().phase() {
        crate::Phase::Idle => 0,
        crate::Phase::Calibrating => 1,
        crate::Phase::Recording => 3,
        _ => 2,
    }
}

#[no_mangle]
extern "system" fn Java_com_acrux_next_Native_calibrated(_: JNIEnv, _: JClass) -> jboolean {
    runtime().fishing.calibration.is_some().into()
}

#[no_mangle]
extern "system" fn Java_com_acrux_next_Native_captureReady(_: JNIEnv, _: JClass) -> jboolean {
    runtime().capture.into()
}

#[no_mangle]
extern "system" fn Java_com_acrux_next_Native_control(
    env: JNIEnv,
    _: JClass,
    operation: jint,
) -> jstring {
    let action = match operation {
        0 => Action::Stop,
        1 => Action::Calibrate,
        2 => Action::Start,
        3 => Action::TestFish,
        _ => return JObject::null().into_raw(),
    };
    match runtime().control(action) {
        Ok(()) => JObject::null().into_raw(),
        Err(error) => env
            .new_string(error)
            .map_or(std::ptr::null_mut(), |s| s.into_raw()),
    }
}

#[no_mangle]
extern "system" fn Java_com_acrux_next_Native_message(env: JNIEnv, _: JClass) -> jstring {
    let message = runtime().message();
    env.new_string(message.as_ref())
        .map_or(std::ptr::null_mut(), |s| s.into_raw())
}

#[no_mangle]
extern "system" fn Java_com_acrux_next_Native_noTarget(_: JNIEnv, _: JClass) {
    runtime().no_target();
}

#[no_mangle]
extern "system" fn Java_com_acrux_next_Native_inputRejected(
    _: JNIEnv,
    _: JClass,
    generation: jint,
    reason: jint,
) {
    let mut state = runtime();
    if state.input_current(generation) && !state.coordinator.screen_job() {
        let step = state.job.as_ref().and_then(|j| match j.action {
            Task::StickTest | Task::JumpTest => Some(j.message()),
            Task::RecordFish | Task::RecordSell => Some(if j.recording_at.is_some() {
                "길 기록 패드 조작"
            } else {
                "길 기록 전 스폰 재설정"
            }),
            _ => None,
        });
        let explanation = match reason {
            1 => "조작 창이 터치 위치를 가립니다. 창을 옮긴 뒤 다시 시작하세요.",
            2 => "Android가 터치 요청을 거부했습니다. 접근성 연결을 확인하세요.",
            3 => "터치 경로를 만들 수 없습니다. 조이스틱과 점프 위치를 확인하세요.",
            4 => "길 기록 패드를 열지 못했습니다. 조작 창을 다시 켜 주세요.",
            5 => "게임이 화면에서 벗어나 길 기록을 중지했습니다.",
            6 => "Android 터치 응답 시간이 초과되었습니다. 화면이 안정된 뒤 다시 시도하세요.",
            7 => "접근성 서비스 연결이 종료됐습니다.",
            _ => "Android가 터치를 취소했습니다. 화면에서 손을 뗀 뒤 다시 시도하세요.",
        };
        state.stop(explanation);
        if let Some(step) = step {
            state.push_log(format!("{step} · {explanation}"));
        }
        state.record();
    }
}

fn reply(env: &JNIEnv, result: Result<(), String>) -> jstring {
    result
        .err()
        .and_then(|error| env.new_string(error).ok())
        .map_or(std::ptr::null_mut(), |s| s.into_raw())
}

#[no_mangle]
extern "system" fn Java_com_acrux_next_Native_task(
    mut env: JNIEnv,
    _: JClass,
    task: JString,
) -> jstring {
    let name: String = match env.get_string(&task) {
        Ok(name) => name.into(),
        Err(_) => return std::ptr::null_mut(),
    };
    let result = serde_json::from_value::<Task>(name.into())
        .map_err(|_| "알 수 없는 이동 작업입니다.".to_owned())
        .and_then(|task| {
            let mut state = runtime();
            state.task(task).map_err(str::to_owned)?;
            state.generation = state.generation.wrapping_add(1);
            state.record();
            Ok(())
        });
    reply(&env, result)
}

#[no_mangle]
extern "system" fn Java_com_acrux_next_Native_saveStick(
    env: JNIEnv,
    _: JClass,
    x: jdouble,
    y: jdouble,
    edge: jdouble,
) -> jstring {
    let mut state = runtime();
    if !game_available() || state.phase().active() || !(x < edge && edge < 1.) {
        return reply(&env, Err("조이스틱을 저장할 수 없습니다.".into()));
    }
    reply(
        &env,
        state.edit_navigation(|nav| {
            nav.set_point("stick_center", Point(x, y))?;
            nav.set_point("stick_edge", Point(edge, y))
        }),
    )
}

#[no_mangle]
extern "system" fn Java_com_acrux_next_Native_setPoint(
    mut env: JNIEnv,
    _: JClass,
    key: JString,
    x: jdouble,
    y: jdouble,
) -> jstring {
    let key: String = match env.get_string(&key) {
        Ok(key) => key.into(),
        Err(_) => return std::ptr::null_mut(),
    };
    let mut state = runtime();
    let result = if state.phase().active() {
        Err("실행 중인 작업을 먼저 중지하세요.".into())
    } else {
        state.edit_navigation(|nav| nav.set_point(&key, Point(x, y)))
    };
    reply(&env, result)
}

#[no_mangle]
extern "system" fn Java_com_acrux_next_Native_navigation(env: JNIEnv, _: JClass) -> jstring {
    env.new_string(crate::navigation_status().to_string())
        .map_or(std::ptr::null_mut(), |s| s.into_raw())
}

// The Android pad reports changes of accepted touch state, timestamped
// from a single monotonic clock. A refused drag never creates a leg.
#[no_mangle]
extern "system" fn Java_com_acrux_next_Native_recordPad(
    _: JNIEnv,
    _: JClass,
    generation: jint,
    x: jint,
    y: jint,
    jump: jboolean,
    micros: jlong,
) {
    let mut state = runtime();
    if !state.input_current(generation)
        || !(-1..=1).contains(&x)
        || !(-1..=1).contains(&y)
        || micros < 0
    {
        return;
    }
    if let Some(job) = state.job.as_mut().filter(|j| j.action.record().is_some()) {
        job.record_input(
            crate::trail::Input {
                x: x as i8,
                y: y as i8,
                jump: jump != 0,
            },
            micros as u64,
        );
    }
}

#[no_mangle]
extern "system" fn Java_com_acrux_next_Native_routeStep(
    _: JNIEnv,
    _: JClass,
    generation: jint,
    index: jint,
    now_ns: jlong,
) {
    let mut state = runtime();
    if state.input_current(generation) {
        if index == 0 {
            state.learning.start_capture(crate::now(), now_ns);
        }
        if index >= 0 {
            state.learning.step(index as usize + 1);
        }
        if let Some(log) = state
            .job
            .as_ref()
            .and_then(|job| job.walk_log(index as usize))
        {
            state.push_log(log);
        }
    }
}

#[no_mangle]
extern "system" fn Java_com_acrux_next_Native_routeVisualId(
    _: JNIEnv,
    _: JClass,
    capture_ns: jlong,
) -> jlong {
    runtime().learning.capture_id(capture_ns, crate::now())
}

#[no_mangle]
extern "system" fn Java_com_acrux_next_Native_routeAdjust(
    _: JNIEnv,
    _: JClass,
    generation: jint,
    index: jint,
) -> jint {
    let mut state = runtime();
    if !state.input_current(generation) || index < 0 {
        return 0;
    }
    state.learning.adjust(index as usize, crate::now())
}

#[no_mangle]
extern "system" fn Java_com_acrux_next_Native_routeOnly(_: JNIEnv, _: JClass) -> jboolean {
    runtime()
        .job
        .as_ref()
        .is_some_and(|job| !job.needs_frame())
        .into()
}

#[no_mangle]
extern "system" fn Java_com_acrux_next_Native_routeTick(
    env: JNIEnv,
    _: JClass,
    width: jint,
    height: jint,
) -> jintArray {
    if !game_available() || !(1..32768).contains(&width) || !(1..32768).contains(&height) {
        return std::ptr::null_mut();
    }
    let dims = (width as usize, height as usize);
    let (command, generation) = {
        let mut state = runtime();
        if !state.input
            || !state
                .job
                .as_ref()
                .is_some_and(|job| !job.needs_frame() && (state.capture || job.input_only()))
        {
            return std::ptr::null_mut();
        }
        (state.headless_navigation(dims), state.generation)
    };
    packet(env, command, generation, dims)
}

#[no_mangle]
extern "system" fn Java_com_acrux_next_Native_finishRoute(
    env: JNIEnv,
    _: JClass,
    generation: jint,
) -> jstring {
    let result = (|| -> Result<(), String> {
        let mut state = runtime();
        if !state.input_current(generation) {
            return Err("길 기록이 취소됐습니다.".into());
        }
        let job = state.job.as_ref().ok_or("길 기록 중이 아닙니다.")?;
        let place = job.action.record().ok_or("길 기록 중이 아닙니다.")?;
        let path = job.finish_record(crate::now()).inspect_err(|reason| {
            state.push_log((*reason).into());
        })?;
        state.edit_navigation(|nav| {
            nav.set_path(place, Some(path));
            Ok(())
        })?;
        state.stop("스폰 타일 경로를 저장했습니다.");
        state.record();
        Ok(())
    })();
    reply(&env, result)
}

#[no_mangle]
extern "system" fn Java_com_acrux_next_Native_clearRoute(
    env: JNIEnv,
    _: JClass,
    sell: jboolean,
) -> jstring {
    let mut state = runtime();
    let result = if state.phase().active() {
        Err("실행 중인 작업을 먼저 중지하세요.".into())
    } else {
        state.edit_navigation(|nav| {
            let place = if sell != 0 { Place::Sell } else { Place::Fish };
            nav.set_path(place, None);
            Ok(())
        })
    };
    reply(&env, result)
}

#[no_mangle]
extern "system" fn Java_com_acrux_next_Native_frame(
    mut env: JNIEnv,
    _: JClass,
    buffer: JByteBuffer,
    width: jint,
    height: jint,
    row_stride: jint,
    pixel_stride: jint,
    debug_mask: jboolean,
    route_id: jlong,
    capture_ns: jlong,
) -> jintArray {
    if width <= 0
        || height <= 0
        || width >= 32768
        || height >= 32768
        || row_stride <= 0
        || pixel_stride <= 0
    {
        return std::ptr::null_mut();
    }
    let Ok(pointer) = env.get_direct_buffer_address(&buffer) else {
        return std::ptr::null_mut();
    };
    let Ok(capacity) = env.get_direct_buffer_capacity(&buffer) else {
        return std::ptr::null_mut();
    };
    // The caller owns the Image and keeps its plane open until this synchronous call returns.
    let bytes = unsafe { std::slice::from_raw_parts(pointer, capacity) };
    let Some(mut frame) = Frame::new(
        bytes,
        width as usize,
        height as usize,
        row_stride as usize,
        pixel_stride as usize,
        false,
    ) else {
        return std::ptr::null_mut();
    };
    frame.set_debug_mask(debug_mask != 0);
    if route_id != 0 {
        runtime()
            .learning
            .sample_captured(route_id, capture_ns, crate::now(), &frame);
        return std::ptr::null_mut();
    }
    let (screen, check, sale_region, generation) = {
        let mut state = runtime();
        if state.job.as_ref().is_some_and(|job| !job.needs_frame()) {
            return std::ptr::null_mut();
        }
        let command = (state.coordinator.has_job() || state.coordinator.running)
            .then(|| state.headless_navigation((frame.width, frame.height)))
            .flatten();
        if let Some(input) = command {
            (Some(input), None, None, state.generation)
        } else if let Some(request) = state.coordinator.observation() {
            (None, Some(request), None, state.generation)
        } else {
            let sale_region = state
                .job
                .as_mut()
                .and_then(|job| job.sale_ocr(crate::now(), &frame));
            let input = if sale_region.is_some() {
                None
            } else {
                state.frame(&frame)
            };
            (input, None, sale_region, state.generation)
        }
    };
    let mut read_words = |rect: crate::vision::Rect| {
        (|| -> jni::errors::Result<Vec<crate::ocr::Word>> {
            let output = env
                .call_static_method(
                    "com/acrux/next/ScreenOcr",
                    "read",
                    "(Ljava/nio/ByteBuffer;IIIIDDDD)Ljava/lang/String;",
                    &[
                        JValue::Object(buffer.as_ref()),
                        JValue::Int(width),
                        JValue::Int(height),
                        JValue::Int(row_stride),
                        JValue::Int(pixel_stride),
                        JValue::Double(rect.0),
                        JValue::Double(rect.1),
                        JValue::Double(rect.2),
                        JValue::Double(rect.3),
                    ],
                )?
                .l()?;
            let output = JString::from(output);
            let text: String = env.get_string(&output)?.into();
            let arr = serde_json::from_str::<Option<Vec<crate::ocr::Word>>>(&text)
                .unwrap_or_default()
                .ok_or(jni::errors::Error::NullPtr("Android OCR"))?;
            Ok(arr)
        })()
        .map_err(|_| "Android 화면 글자를 읽지 못했습니다.".to_owned())
    };
    let input = if let Some(request) = check {
        let words = if request.needs_ocr(&frame) {
            read_words(request.region)
        } else {
            Ok(Vec::new())
        };
        let mut state = runtime();
        if state.generation != generation {
            return std::ptr::null_mut();
        }
        state.complete_observation(request, Some(&frame), words)
    } else if let Some(region) = sale_region {
        let words = read_words(region).unwrap_or_default();
        let mut state = runtime();
        if state.generation != generation {
            return std::ptr::null_mut();
        }
        if let Some(job) = state.job.as_mut() {
            let tick = job.tick_with_words(crate::now(), &frame, &words);
            state.navigation_tick(tick)
        } else {
            None
        }
    } else {
        screen
    };
    packet(env, input, generation, (frame.width, frame.height))
}

fn packet(
    env: JNIEnv,
    input: Option<GameInput>,
    generation: i32,
    (width, height): (usize, usize),
) -> jintArray {
    let Some(input) = input else {
        return std::ptr::null_mut();
    };
    let [w, h] = [width as f64, height as f64];
    let px = |point: Point| {
        [
            ((point.0 * w) as usize).min(width - 1) as i32,
            ((point.1 * h) as usize).min(height - 1) as i32,
        ]
    };
    let mut values = match input {
        GameInput::Text { text, submit } => {
            let mut packet = vec![5, i32::from(submit)];
            packet.extend(text.encode_utf16().map(i32::from));
            packet
        }
        GameInput::Tap(tap) => vec![
            0,
            tap.duration.as_millis() as i32,
            tap.x as i32,
            tap.y as i32,
        ],
        GameInput::Motion(motion) => match motion {
            Motion::Tap(point, ms) => {
                let [x, y] = px(point);
                vec![0, ms as i32, x, y]
            }
            Motion::Keys(..) | Motion::Walk(_, None) => return std::ptr::null_mut(),
            Motion::Walk(segments, Some(stick)) => {
                let mut packet = vec![6, width as i32, height as i32];
                packet.extend(px(stick.center));
                packet.extend(px(stick.edge));
                packet.extend(stick.jump.map_or([-1, -1], px));
                for seg in segments.iter() {
                    packet.extend([
                        i32::from(seg.input.x),
                        i32::from(seg.input.y),
                        i32::from(seg.input.jump),
                        seg.end_us as i32,
                    ]);
                }
                packet
            }
            Motion::Stick {
                center,
                edge,
                x,
                y,
                jump,
                ms,
            } => {
                let radius = ((edge.0 - center.0) * w).hypot((edge.1 - center.1) * h);
                let gain = radius * 1.35 / f64::from(x).hypot(f64::from(y)).max(1.0);
                let [x0, y0] = px(center);
                let [x1, y1] = px(Point(
                    center.0 + f64::from(x) * gain / w,
                    center.1 + f64::from(y) * gain / h,
                ));
                let [jx, jy] = jump.map_or([-1, -1], px);
                vec![3, ms as i32, x0, y0, x1, y1, jx, jy]
            }
        },
    };
    values.push(generation);
    let Ok(array) = env.new_int_array(values.len() as i32) else {
        return std::ptr::null_mut();
    };
    if env.set_int_array_region(&array, 0, &values).is_err() {
        return std::ptr::null_mut();
    }
    array.into_raw()
}

#[no_mangle]
extern "system" fn Java_com_acrux_next_Native_biomeIndicator(_: JNIEnv, _: JClass) -> jint {
    crate::biome::indicator()
}
#[no_mangle]
extern "system" fn Java_com_acrux_next_Native_biomeSet(
    env: JNIEnv,
    _: JClass,
    enabled: jboolean,
) -> jstring {
    reply(
        &env,
        crate::apply_biome(crate::biome::Edit::Enabled(enabled != 0)).map(|_| ()),
    )
}
#[no_mangle]
extern "system" fn Java_com_acrux_next_Native_biomeLine(
    mut env: JNIEnv,
    _: JClass,
    line: JString,
    source: jint,
    snapshot: jboolean,
) -> jboolean {
    let Ok(line) = env.get_string(&line) else {
        return 0;
    };
    crate::biome::line(&String::from(line), source, snapshot != 0) as jboolean
}
#[no_mangle]
extern "system" fn Java_com_acrux_next_Native_biomeConnection(
    mut env: JNIEnv,
    _: JClass,
    ready: jboolean,
    message: JString,
) {
    if let Ok(message) = env.get_string(&message) {
        crate::biome::connection(ready != 0, message.into());
    }
}
#[no_mangle]
extern "system" fn Java_com_acrux_next_Native_platformLog(
    mut env: JNIEnv,
    _: JClass,
    message: JString,
    _: jni::sys::jchar,
) {
    if let Ok(message) = env.get_string(&message) {
        crate::biome::platform_log(message.into());
    }
}

pub fn transport(app: &tauri::AppHandle) -> Result<serde_json::Value, String> {
    app.state::<PluginHandle<Wry>>()
        .run_mobile_plugin("biomeTransport", ())
        .map_err(|e| e.to_string())
}

#[no_mangle]
extern "system" fn Java_com_acrux_next_Native_generation(_: JNIEnv, _: JClass) -> jint {
    runtime().generation
}
