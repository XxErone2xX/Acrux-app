use crate::navigation::{normalize_trace, Navigation, Place, TraceEvent};
use serde_json::{json, Value};

fn event(k: char, t: f64, dx: f64, dy: f64, a: bool, b: bool) -> TraceEvent {
    TraceEvent { k, t, dx, dy, a, b }
}
pub fn default_sale() -> Vec<TraceEvent> {
    let mut trace = Vec::new();
    let mut t = 0.;
    for (diagonal, ms, jump) in [
        (false, 1600., false),
        (true, 200., false),
        (true, 375., true),
        (false, 550., true),
        (false, 500., true),
        (true, 150., false),
    ] {
        if !trace.is_empty() {
            trace.push(event('X', t, 0., 0., false, false));
            t += 100.;
        }
        if jump {
            trace.push(event('F', t, 0., 0., false, true));
            trace.push(event('U', t + 80., 0., 0., false, true));
            t += 180.;
        }
        let (x, y) = if diagonal {
            (
                -std::f64::consts::FRAC_1_SQRT_2,
                -std::f64::consts::FRAC_1_SQRT_2,
            )
        } else {
            (0., -1.)
        };
        trace.push(event('F', t, x, y, true, false));
        t += ms + 33.;
    }
    trace.push(event('X', t, 0., 0., false, false));
    trace
}
fn encode(trace: &[TraceEvent]) -> String {
    let parts: Vec<_> = trace
        .iter()
        .map(|e| {
            let mut out = format!("{},{:.1}", e.k, e.t);
            if matches!(e.k, 'F' | 'M') {
                out.push_str(&format!(",{},{}", e.dx, e.dy));
            }
            if matches!(e.k, 'F' | 'U') {
                out.push_str(&format!(",{},{}", u8::from(e.a), u8::from(e.b)));
            }
            out
        })
        .collect();
    format!("T:{}", parts.join(";"))
}
fn decode(text: &str, scale: f64) -> Result<Vec<TraceEvent>, &'static str> {
    let err = "올바른 Acrux 길 기록을 붙여 넣으세요.";
    let mut events = Vec::new();
    if let Some(trace) = text.strip_prefix("T:") {
        for part in trace.split(';') {
            if events.len() >= 30000 {
                return Err(err);
            }
            let mut f = part.split(',');
            let k = match f.next() {
                Some("F") => 'F',
                Some("M") => 'M',
                Some("U") => 'U',
                Some("X") => 'X',
                _ => return Err(err),
            };
            let num = |v: Option<&str>| {
                v.and_then(|x| x.parse::<f64>().ok())
                    .filter(|x| x.is_finite())
                    .ok_or(err)
            };
            let bit = |v: Option<&str>| match v {
                Some("1") => Ok(true),
                Some("0") => Ok(false),
                _ => Err(err),
            };
            let t = num(f.next())? * scale;
            let (x, y) = if matches!(k, 'F' | 'M') {
                (num(f.next())?, num(f.next())?)
            } else {
                (0., 0.)
            };
            let (a, b) = if matches!(k, 'F' | 'U') {
                (bit(f.next())?, bit(f.next())?)
            } else {
                (false, false)
            };
            if f.next().is_some() || t < 0. {
                return Err(err);
            }
            events.push(event(k, t, x, y, a, b));
        }
    } else {
        let mut t = 0.;
        for segment in text.split('#').next().unwrap_or("").split(';') {
            let fields: Vec<_> = segment.split(',').collect();
            if !(3..=4).contains(&fields.len()) {
                return Err(err);
            }
            let num = |i: usize| {
                fields[i]
                    .parse::<f64>()
                    .ok()
                    .filter(|n| n.is_finite())
                    .ok_or(err)
            };
            let (x, y, sec) = (num(0)?, num(1)?, num(2)?);
            if sec <= 0. {
                return Err(err);
            }
            events.push(event(
                'F',
                t,
                x,
                y,
                true,
                fields.get(3).is_some_and(|s| s.contains('j')),
            ));
            t += sec * 1000. * scale;
            events.push(event('X', t, 0., 0., false, false));
            if events.len() > 30000 {
                return Err(err);
            }
        }
    }
    normalize_trace(events)
}
fn import(nav: &mut Navigation, text: &str) -> Result<(), &'static str> {
    if text.len() > 2 * 1024 * 1024 {
        return Err("길 기록이 너무 큽니다.");
    }
    let map: std::collections::BTreeMap<_, _> = text
        .lines()
        .filter_map(|l| l.trim().split_once('='))
        .collect();
    let mut parsed = Vec::new();
    for (label, place) in [("fish", Place::Fish), ("sell", Place::Sell)] {
        let vip = nav.options.vip;
        for (suffix, scale) in [
            (if vip { "_vip" } else { "_free" }, 1.),
            (
                if vip { "_free" } else { "_vip" },
                if vip { 0.8 } else { 1.25 },
            ),
            ("", 1.),
        ] {
            if let Some(data) = map.get(format!("{label}{suffix}").as_str()) {
                parsed.push((place, decode(data, scale)?));
                break;
            }
        }
    }
    if parsed.is_empty() {
        return Err("클립보드에 Acrux 길이 없습니다.");
    }
    for (place, trace) in parsed {
        *nav.trace(place) = trace;
        nav.route(place).clear();
    }
    Ok(())
}
#[tauri::command]
pub(crate) fn mobile_routes(action: String, text: Option<String>) -> Result<Value, String> {
    let mut state = crate::runtime();
    if action == "copy" {
        let nav = &state.navigation;
        let suffix = if nav.options.vip { "vip" } else { "free" };
        let mut lines = Vec::new();
        for (name, trace, strides) in [
            ("fish", &nav.fish_trace, &nav.fish),
            ("sell", &nav.sell_trace, &nav.sell),
        ] {
            let value = if !trace.is_empty() {
                encode(trace)
            } else if !strides.is_empty() {
                strides
                    .iter()
                    .map(|s| {
                        format!(
                            "{},{},{},{}",
                            s.x,
                            s.y,
                            s.ms as f64 / 1000.,
                            if s.jump { "j" } else { "" }
                        )
                    })
                    .collect::<Vec<_>>()
                    .join(";")
            } else {
                continue;
            };
            lines.push(format!("{name}_{suffix}={value}"));
        }
        if lines.is_empty() {
            return Err("복사할 길이 없습니다. 먼저 길을 기록하세요.".into());
        }
        return Ok(json!({"text":format!("# Acrux routes\n{}",lines.join("\n"))}));
    }
    if state.phase().active() {
        return Err("길을 바꾸기 전에 매크로를 중지하세요.".into());
    }
    state.edit_navigation(|nav| match action.as_str() {
        "paste" => import(nav, text.as_deref().unwrap_or("")),
        "default" => {
            nav.sell.clear();
            nav.sell_trace.clear();
            Ok(())
        }
        "clear" => {
            nav.sell.clear();
            nav.sell_trace.clear();
            nav.fish.clear();
            nav.fish_trace.clear();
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
    fn mobile_route_clipboard_preserves_timing_and_rejects_partial_imports() {
        let source = default_sale();
        let mut nav = Navigation::default();
        import(&mut nav, &format!("sell_free={}", encode(&source))).unwrap();
        assert_eq!(encode(&nav.sell_trace), encode(&source));
        let previous = encode(&nav.sell_trace);
        assert!(import(&mut nav, "fish=T:F,0,0,-1,1,0;X,100\nsell=T:F,0,broken").is_err());
        assert!(nav.fish_trace.is_empty());
        assert_eq!(previous, encode(&nav.sell_trace));
    }
}
