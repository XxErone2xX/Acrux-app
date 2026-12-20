use crate::{
    runtime,
    vision::{Frame, Point},
    Action, GameInput, Motion, Place, Task,
};
use jni::{
    objects::{JByteBuffer, JClass, JDoubleArray, JObject, JString, JValue},
    sys::{jboolean, jdouble, jint, jintArray, jstring},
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

pub fn rejoin(url: &str) -> Result<(), String> {
    let app = APP.get().ok_or("Android 연결을 준비하지 못했습니다.")?;
    app.state::<PluginHandle<Wry>>()
        .run_mobile_plugin::<()>("rejoin", serde_json::json!({"url": url}))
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
    if state.generation == generation && state.coordinator.has_job() {
        state.input_ack(ok != 0, crate::now());
    }
}

#[no_mangle]
extern "system" fn Java_com_acrux_next_Native_capture(_: JNIEnv, _: JClass, ready: jboolean) {
    let mut state = runtime();
    state.capture = ready != 0;
    if !state.capture {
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
    runtime().phase().capture_interval_ms() as jint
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
    env.new_string(message)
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
        let step = state
            .job
            .as_ref()
            .filter(|j| matches!(j.action, Task::StickTest | Task::JumpTest))
            .map(|j| j.message());
        let explanation = match reason {
            1 => "조작 창이 터치 위치를 가립니다. 창을 옮긴 뒤 다시 시작하세요.",
            2 => "Android가 터치 요청을 거부했습니다. 접근성 연결을 확인하세요.",
            3 => "터치 경로를 만들 수 없습니다. 조이스틱과 점프 위치를 확인하세요.",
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
        .and_then(|task| runtime().task(task).map_err(str::to_owned));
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
    let result = if key == "tile_goal" {
        state
            .job
            .as_mut()
            .ok_or("길 기록 중이 아닙니다.")
            .and_then(|j| j.mobile_target(Point(x, y)))
            .map_err(str::to_owned)
    } else if state.phase().active() {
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

// 0 = no matching session, 1 = accept manual input, 2 = release and wait.
#[no_mangle]
extern "system" fn Java_com_acrux_next_Native_recordingState(
    _: JNIEnv,
    _: JClass,
    generation: jint,
) -> jint {
    let state = runtime();
    if !state.input_current(generation) {
        return 0;
    }
    match state
        .job
        .as_ref()
        .and_then(|j| j.recording_paused(crate::now()))
    {
        Some(false) => 1,
        Some(true) => 2,
        None => 0,
    }
}

#[no_mangle]
extern "system" fn Java_com_acrux_next_Native_recordingAreas(
    env: JNIEnv,
    _: JClass,
    generation: jint,
    areas: JDoubleArray,
) {
    let Ok(size) = env.get_array_length(&areas) else {
        return;
    };
    // Panel, directional pad and jump pad, in display-relative coordinates.
    if !(0..=12).contains(&size) || size % 4 != 0 {
        return;
    }
    let mut values = [0.; 12];
    let coords = &mut values[..size as usize];
    if env.get_double_array_region(&areas, 0, coords).is_err()
        || coords.iter().any(|v| !v.is_finite())
    {
        return;
    }
    let mut state = runtime();
    if state.input_current(generation) {
        if let Some(job) = state
            .job
            .as_mut()
            .filter(|job| job.action.record().is_some())
        {
            job.control_areas = coords
                .chunks_exact(4)
                .map(|p| crate::vision::Rect(p[0], p[1], p[2], p[3]))
                .collect();
        }
    }
}

#[no_mangle]
extern "system" fn Java_com_acrux_next_Native_pickingGoal(_: JNIEnv, _: JClass, active: jboolean) {
    if let Some(job) = runtime().job.as_mut() {
        job.picking_goal(active != 0, crate::now());
    }
}

#[no_mangle]
extern "system" fn Java_com_acrux_next_Native_recordJump(_: JNIEnv, _: JClass, generation: jint) {
    let mut state = runtime();
    if state.input_current(generation) {
        if let Some(job) = state.job.as_mut() {
            job.mobile_jump(crate::now());
        }
    }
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
        let path = job.finish_mobile(crate::now()).inspect_err(|reason| {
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
    let (screen, check, sale_region, generation) = {
        let mut state = runtime();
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
        let words = read_words(request.region);
        let mut state = runtime();
        if state.generation != generation {
            return std::ptr::null_mut();
        }
        let config = state.macro_config();
        let step = state
            .coordinator
            .observed(request.token, &config, crate::now(), &frame, words);
        let input = step.and_then(|step| state.macro_step(step));
        state.macro_updates();
        input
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
    let Some(input) = input else {
        return std::ptr::null_mut();
    };
    let px = |point| {
        let (x, y) = frame.position(point);
        [x as i32, y as i32]
    };
    let [w, h] = [frame.width as f64, frame.height as f64];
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
            Motion::Keys(..) | Motion::Tilt { .. } => return std::ptr::null_mut(),
            Motion::Swipe => {
                let [x, y0] = px(Point(0.62, 0.22));
                let [_, y1] = px(Point(0.62, 0.80));
                vec![1, 250, x, y0, x, y1]
            }
            Motion::Pinch => {
                let [x, a] = px(Point(0.55, 0.20));
                let [_, b] = px(Point(0.55, 0.80));
                let [_, c] = px(Point(0.55, 0.47));
                let [_, d] = px(Point(0.55, 0.53));
                vec![2, 300, x, a, x, c, x, b, x, d]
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
extern "system" fn Java_com_acrux_next_Native_biomeStatus(env: JNIEnv, _: JClass) -> jstring {
    env.new_string(serde_json::to_string(&crate::biome::status()).unwrap_or_default())
        .map_or(std::ptr::null_mut(), |s| s.into_raw())
}
#[no_mangle]
extern "system" fn Java_com_acrux_next_Native_biomeToggle(env: JNIEnv, _: JClass) -> jstring {
    reply(
        &env,
        crate::save_biome(crate::biome::Edit::Toggle).map(|_| ()),
    )
}
#[no_mangle]
extern "system" fn Java_com_acrux_next_Native_biomeLine(
    mut env: JNIEnv,
    _: JClass,
    line: JString,
    source: jint,
    snapshot: jboolean,
) {
    if let Ok(line) = env.get_string(&line) {
        crate::biome::line(&String::from(line), source, snapshot != 0);
    }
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
