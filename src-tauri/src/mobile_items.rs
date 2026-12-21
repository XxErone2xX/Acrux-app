use crate::{items::MobileItem, runtime};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::BTreeSet;

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Settings {
    enabled: bool,
    close_inventory: bool,
    match_threshold: f64,
    items: Vec<MobileItem>,
}

#[tauri::command]
pub(crate) fn mobile_item_settings() -> Value {
    let cfg = runtime().macro_config();
    json!({"enabled":cfg["mitem"]["enabled"], "closeInventory":cfg["mitem"]["close_inventory"].as_bool().unwrap_or(true),
        "matchThreshold":cfg["pop"]["match_threshold"].as_f64().unwrap_or(70.), "items":cfg["mitem"]["mobileItems"]})
}
#[tauri::command]
pub(crate) fn save_mobile_items(settings: Settings) -> Result<(), String> {
    if settings.items.len() > 100 || !(1. ..=100.).contains(&settings.match_threshold) {
        return Err("아이템 설정 범위를 확인하세요.".into());
    }
    let mut ids = BTreeSet::new();
    for it in &settings.items {
        if it.id.is_empty()
            || it.id.len() > 64
            || !ids.insert(&it.id)
            || it.name.chars().count() > 80
            || it.name.chars().any(char::is_control)
            || !(1..=99999).contains(&it.amount)
            || !(0.1..=10080.).contains(&it.min)
            || !matches!(
                it.trigger.as_str(),
                "every" | "biome" | "biomeChange" | "start"
            )
            || [&it.only, &it.not, &it.biomes]
                .iter()
                .any(|list| list.len() > 100 || list.iter().any(|b| b.len() > 80))
        {
            return Err("아이템 이름, 개수 또는 사용 조건을 확인하세요.".into());
        }
    }
    let mut state = runtime();
    let mut cfg = state.macro_config();
    cfg["mitem"]["enabled"] = settings.enabled.into();
    cfg["mitem"]["mobileItems"] =
        serde_json::to_value(settings.items).map_err(|e| e.to_string())?;
    cfg["mitem"]["close_inventory"] = settings.close_inventory.into();
    cfg["pop"]["match_threshold"] = settings.match_threshold.into();
    let old = std::mem::replace(&mut state.macro_settings, cfg);
    if let Err(error) = state.save(state.fishing.tuning) {
        state.macro_settings = old;
        return Err(error);
    }
    state.settings_applied();
    Ok(())
}

#[tauri::command]
pub(crate) async fn mobile_item_action(action: String) -> Result<(), String> {
    #[cfg(target_os = "android")]
    {
        if action != "test" && action != "start" {
            return Err("알 수 없는 아이템 동작입니다.".into());
        }
        tauri::async_runtime::spawn_blocking(move || {
            let mut foreground = crate::android::bring_game_forward()?;
            let mut state = runtime();
            if !state.input || !state.capture {
                return Err("화면 캡처와 접근성 권한이 필요합니다.".into());
            }
            if state.phase().active() || state.coordinator.running {
                return Err("실행 중인 작업을 먼저 중지하세요.".into());
            }
            let mut cfg = state.macro_config();
            crate::items::mobile_items(&cfg)
                .filter(|items| items.iter().any(|it| it.on && !it.name.trim().is_empty()))
                .ok_or("사용할 아이템을 추가하세요.")?;
            if action == "test" {
                state
                    .coordinator
                    .action("mitem_test", &json!({}), &cfg, crate::now())?;
            } else {
                if cfg["mitem"]["enabled"] != true {
                    return Err("아이템 사용을 켜 주세요.".into());
                }
                state.mobile_fishing = false;
                cfg["mfish"]["enabled"] = false.into();
                state.start_schedule(cfg)?;
            }
            state.generation = state.generation.wrapping_add(1);
            foreground.stay_in_game();
            Ok(())
        })
        .await
        .map_err(|e| e.to_string())?
    }
    #[cfg(not(target_os = "android"))]
    {
        let _ = action;
        Err("Android에서 사용할 수 있습니다.".into())
    }
}
