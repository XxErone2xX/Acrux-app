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
    let routes = Routes {
        fish: nav.path(Place::Fish).cloned(),
        sell: nav.path(Place::Sell).cloned(),
    };
    if routes.fish.is_none() && routes.sell.is_none() {
        return Err("복사할 스폰 타일 경로가 없습니다.");
    }
    for path in [&routes.fish, &routes.sell].into_iter().flatten() {
        path.validate()?;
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
    fn clipboard_validates_all_landmarks_before_replacing_any() {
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
}
