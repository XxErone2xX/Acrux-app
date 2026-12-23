use crate::navigation::{Navigation, Place};
use crate::trail::TileRoute;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Routes {
    fish: Option<TileRoute>,
    sell: Option<TileRoute>,
}

fn export(nav: &Navigation) -> Result<String, &'static str> {
    // The other destination can still hold a preserved v1 route.
    // Never put that unsupported route on another device's clipboard.
    let saved = |place| nav.path(place).filter(|r| r.validate().is_ok()).cloned();
    let routes = Routes {
        fish: saved(Place::Fish),
        sell: saved(Place::Sell),
    };
    if routes.fish.is_none() && routes.sell.is_none() {
        return Err("복사할 스폰 타일 경로가 없습니다.");
    }
    serde_json::to_string(&routes).map_err(|_| "경로를 복사할 수 없습니다.")
}

fn import(nav: &mut Navigation, text: &str) -> Result<(), &'static str> {
    const INVALID: &str = "스폰에서 기록한 타일 경로를 붙여 넣으세요. 이전 길은 다시 지정하세요.";
    if text.len() > 2 * 1024 * 1024 {
        return Err("경로가 너무 큽니다.");
    }
    let routes: Routes = serde_json::from_str(text).map_err(|_| INVALID)?;
    if routes.fish.is_none() && routes.sell.is_none() {
        return Err(INVALID);
    }
    for path in [&routes.fish, &routes.sell].into_iter().flatten() {
        path.validate()?;
    }
    for (place, route) in [(Place::Fish, routes.fish), (Place::Sell, routes.sell)] {
        if route.is_some() {
            nav.set_path(place, route);
        }
    }
    Ok(())
}

#[tauri::command]
pub(crate) fn mobile_routes(action: String, text: Option<String>) -> Result<Value, String> {
    let mut state = crate::runtime();
    if action == "copy" {
        return Ok(json!({"text":export(&state.navigation)?}));
    }
    if state.phase().active() {
        return Err("길을 바꾸기 전에 매크로를 중지하세요.".into());
    }
    state.edit_navigation(|nav| match action.as_str() {
        "paste" => import(nav, text.as_deref().unwrap_or("")),
        "clear" => {
            nav.set_path(Place::Fish, None);
            nav.set_path(Place::Sell, None);
            for key in crate::navigation::SELL
                .iter()
                .copied()
                .chain(["talk_btn", "dialog_pos"])
            {
                nav.positions.remove(key);
            }
            Ok(())
        }
        _ => Err("알 수 없는 길 작업입니다."),
    })?;
    Ok(json!({"ok":true}))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn clipboard_validates_both_paths_before_replacing_either() {
        let mut nav = Navigation::default();
        let path = crate::trail::fixture();
        assert!(export(&nav).is_err());
        assert!(import(&mut nav, "sell_free=T:F,0,0,-1,1,0;X,100").is_err());
        import(&mut nav, &json!({"sell":path}).to_string()).unwrap();
        let first = export(&nav).unwrap();
        assert!(import(
            &mut nav,
            &json!({"fish":path,"sell":{"marks":[]}}).to_string()
        )
        .is_err());
        assert_eq!(export(&nav).unwrap(), first);
        let mut copy = Navigation::default();
        import(&mut copy, &first).unwrap();
        assert_eq!(export(&copy).unwrap(), first);
    }

    #[test]
    fn only_ready_routes_are_copied_and_missing_destinations_are_preserved() {
        let old = json!({"origin":"spawn-tiles-v1","marks":[{"rgb":[24,78,5]}]});
        let new = crate::trail::fixture();
        let mut nav: Navigation = serde_json::from_value(json!({"sellPath":old})).unwrap();
        assert!(export(&nav).is_err());
        import(&mut nav, &json!({"fish":new}).to_string()).unwrap();
        let copied: Value = serde_json::from_str(&export(&nav).unwrap()).unwrap();
        assert_eq!(copied, json!({"fish":new, "sell":null}));
        assert_eq!(serde_json::to_value(&nav).unwrap()["sellPath"], old);
        let mut other: Navigation = serde_json::from_value(json!({"sellPath":new})).unwrap();
        import(&mut other, &copied.to_string()).unwrap();
        assert_eq!(serde_json::to_value(&other).unwrap()["sellPath"], new);
    }
}
