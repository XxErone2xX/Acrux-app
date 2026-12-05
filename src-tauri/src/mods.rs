//! Read only the versioned manifest from a mod package. Paths in the archive
//! are never extracted or used as local filesystem paths.
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    fs,
    io::{Cursor, Read, Write},
    path::Path,
    sync::Mutex,
    time::Duration,
};
use tauri::Manager;

const MAX_FILE: usize = 6 * 1024 * 1024;
const MAX_MANIFEST: u64 = 64 * 1024;
static PACKAGES: Mutex<()> = Mutex::new(());

#[derive(Serialize, Deserialize)]
struct Manifest {
    #[serde(rename = "apiVersion")]
    api_version: u32,
    id: String,
    name: String,
    version: String,
    #[serde(default)]
    author: String,
    #[serde(default)]
    description: String,
    actions: Vec<Control>,
}
#[derive(Serialize, Deserialize)]
struct Control {
    label: String,
    action: String,
}

fn valid_id(id: &str) -> bool {
    (2..=31).contains(&id.len())
        && id.as_bytes()[0].is_ascii_lowercase()
        && id
            .bytes()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'_')
}
fn parse(data: &[u8]) -> Result<Manifest, String> {
    if data.len() > MAX_FILE {
        return Err("모드 파일이 너무 큽니다.".into());
    }
    let mut zip =
        zip::ZipArchive::new(Cursor::new(data)).map_err(|_| "올바른 모드 파일을 선택하세요.")?;
    if zip.len() > 2048 {
        return Err("모드 파일에 항목이 너무 많습니다.".into());
    }
    let mut candidates = zip
        .file_names()
        .filter(|n| *n == "mod.json" || n.ends_with("/mod.json") && n.matches('/').count() == 1)
        .map(str::to_owned);
    let path = candidates.next().ok_or("mod.json이 없습니다.")?;
    if candidates.next().is_some() {
        return Err("모드 정보가 중복됩니다.".into());
    }
    drop(candidates);
    let file = zip.by_name(&path).map_err(|e| e.to_string())?;
    if file.size() > MAX_MANIFEST {
        return Err("모드 정보가 너무 큽니다.".into());
    }
    let mut raw = Vec::new();
    file.take(MAX_MANIFEST + 1)
        .read_to_end(&mut raw)
        .map_err(|e| e.to_string())?;
    if raw.len() as u64 > MAX_MANIFEST {
        return Err("모드 정보가 너무 큽니다.".into());
    }
    let manifest: Value =
        serde_json::from_slice(&raw).map_err(|_| "모드 정보를 읽을 수 없습니다.")?;
    if manifest["apiVersion"] != 1 || manifest.get("entry").is_some() {
        return Err("이 모드는 새 Acrux 모드 API와 호환되지 않습니다.".into());
    }
    let m: Manifest =
        serde_json::from_value(manifest).map_err(|_| "모드 정보 형식을 확인하세요.")?;
    if !valid_id(&m.id)
        || m.name.trim().is_empty()
        || m.name.len() > 256
        || m.version.is_empty()
        || m.version.len() > 64
        || m.actions.is_empty()
        || m.actions.len() > 32
        || m.actions.iter().any(|a| {
            a.label.trim().is_empty()
                || a.label.len() > 256
                || !matches!(
                    a.action.as_str(),
                    "mfish_check"
                        | "mpop_ocr_test"
                        | "mfish_autocal"
                        | "sell_test"
                        | "mmerch_check"
                        | "mcraft_test"
                        | "mmatch_test"
                        | "mitem_test"
                        | "move_base"
                        | "move_stop"
                )
        })
    {
        return Err("모드 이름, 버튼 또는 동작을 확인하세요.".into());
    }
    Ok(m)
}

fn directory(app: &tauri::AppHandle) -> Result<std::path::PathBuf, String> {
    Ok(app
        .path()
        .app_data_dir()
        .map_err(|e| e.to_string())?
        .join("mods"))
}

fn listing(dir: &Path) -> Result<Vec<Value>, String> {
    let entries = match fs::read_dir(dir) {
        Ok(e) => e,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(e.to_string()),
    };
    let flags = crate::runtime().macro_config()["mods"].clone();
    let mut result = Vec::new();
    for entry in entries {
        let entry = entry.map_err(|e| e.to_string())?;
        let path = entry.path();
        let Some(id) = path
            .file_stem()
            .and_then(|f| f.to_str())
            .filter(|id| valid_id(id))
        else {
            continue;
        };
        if path.extension().and_then(|v| v.to_str()) != Some("acxm")
            || !entry.file_type().map_err(|e| e.to_string())?.is_file()
        {
            continue;
        }
        let file = fs::File::open(&path).map_err(|e| e.to_string())?;
        let mut data = Vec::new();
        file.take(MAX_FILE as u64 + 1)
            .read_to_end(&mut data)
            .map_err(|e| e.to_string())?;
        let enabled = flags[id]["enabled"].as_bool().unwrap_or(true);
        match parse(&data) {
            Ok(m) if m.id==id => result.push(json!({"id":id,"name":m.name,"version":m.version,"author":m.author,"description":m.description,"type":"mod","loaded":enabled,"enabled":enabled,"actions":m.actions})),
            _=>result.push(json!({"id":id,"name":id,"type":"mod","loaded":false,"enabled":false,"error":"호환되지 않는 파일입니다."}))
        }
    }
    result.sort_by(|a, b| a["id"].as_str().cmp(&b["id"].as_str()));
    Ok(result)
}

#[tauri::command]
pub(crate) fn mods_list(app: tauri::AppHandle) -> Result<Value, String> {
    let _guard = PACKAGES.lock().unwrap_or_else(|e| e.into_inner());
    Ok(json!({"mods":listing(&directory(&app)?)?}))
}

fn install(app: &tauri::AppHandle, bytes: &[u8], expected: Option<&str>) -> Result<Value, String> {
    let m = parse(bytes)?;
    if expected.is_some_and(|id| !id.is_empty() && id != m.id) {
        return Err("받은 파일의 모드 ID가 일치하지 않습니다.".into());
    }
    let dir = directory(app)?;
    let _guard = PACKAGES.lock().unwrap_or_else(|e| e.into_inner());
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let mut file = tempfile::NamedTempFile::new_in(&dir).map_err(|e| e.to_string())?;
    file.write_all(bytes)
        .and_then(|_| file.as_file().sync_all())
        .map_err(|e| e.to_string())?;
    file.persist(dir.join(format!("{}.acxm", m.id)))
        .map_err(|e| e.to_string())?;
    Ok(json!({"ok":true,"name":m.name,"mods":listing(&dir)?}))
}
#[tauri::command]
pub(crate) fn mods_install(
    app: tauri::AppHandle,
    request: tauri::ipc::Request<'_>,
) -> Result<Value, String> {
    match request.body() {
        tauri::ipc::InvokeBody::Raw(data) => install(&app, data, None),
        _ => Err("설치할 파일을 선택하세요.".into()),
    }
}
#[tauri::command]
pub(crate) fn mods_remove(app: tauri::AppHandle, id: String) -> Result<Value, String> {
    if !valid_id(&id) {
        return Err("모드 ID를 확인하세요.".into());
    }
    let _guard = PACKAGES.lock().unwrap_or_else(|e| e.into_inner());
    let dir = directory(&app)?;
    fs::remove_file(dir.join(format!("{id}.acxm"))).map_err(|e| e.to_string())?;
    Ok(json!({"ok":true,"mods":listing(&dir)?}))
}

async fn fetch(endpoint: &str, params: &[(&str, String)]) -> Result<Vec<u8>, String> {
    let client = reqwest::Client::builder()
        .user_agent("AcruxMacro")
        .timeout(Duration::from_secs(20))
        .build()
        .map_err(|e| e.to_string())?;
    let mut response = client
        .get(format!("https://acruxmacro.com/api/forum/{endpoint}"))
        .query(params)
        .send()
        .await
        .and_then(|r| r.error_for_status())
        .map_err(|e| e.to_string())?;
    let mut bytes = Vec::new();
    while let Some(chunk) = response.chunk().await.map_err(|e| e.to_string())? {
        if chunk.len() > MAX_FILE - bytes.len() {
            return Err("응답 파일이 너무 큽니다.".into());
        }
        bytes.extend_from_slice(&chunk);
    }
    Ok(bytes)
}
#[tauri::command]
pub(crate) async fn mods_store(
    app: tauri::AppHandle,
    page: u32,
    q: String,
) -> Result<Value, String> {
    let page = page.clamp(1, 500);
    let data = fetch(
        "list",
        &[
            ("board", "mods".into()),
            ("page", page.to_string()),
            ("q", q.chars().take(40).collect()),
        ],
    )
    .await?;
    let list: Value = serde_json::from_slice(&data).map_err(|e| e.to_string())?;
    let posts: Vec<_> = list["posts"]
        .as_array()
        .ok_or("모드 목록을 읽을 수 없습니다.")?
        .iter()
        .filter(|post| post["file_size"].as_u64().unwrap_or(0) > 0 && post["id"].as_u64().is_some())
        .collect();
    let installed: BTreeMap<_, _> = listing(&directory(&app)?)?
        .into_iter()
        .filter_map(|m| Some((m["id"].as_str()?.to_owned(), m["version"].clone())))
        .collect();
    Ok(json!({"posts":posts,"page":page,"pages":list["pages"],"installed":installed}))
}
#[tauri::command]
pub(crate) async fn mods_get(
    app: tauri::AppHandle,
    id: u64,
    mod_id: Option<String>,
) -> Result<Value, String> {
    if id == 0 {
        return Err("올바른 게시글을 선택하세요.".into());
    }
    let params = [("id", id.to_string())];
    let post: Value =
        serde_json::from_slice(&fetch("post", &params).await?).map_err(|e| e.to_string())?;
    let expected = post["post"]["file_sha"]
        .as_str()
        .ok_or("게시글에 파일 해시가 없습니다.")?;
    let bytes = fetch("file", &params).await?;
    if format!("{:x}", Sha256::digest(&bytes)) != expected {
        return Err("받은 파일이 게시글의 파일과 일치하지 않습니다.".into());
    }
    install(&app, &bytes, mod_id.as_deref())
}

#[cfg(test)]
mod tests {
    use super::*;
    use zip::write::SimpleFileOptions;

    fn package(manifest: Value) -> Vec<u8> {
        let mut writer = zip::ZipWriter::new(Cursor::new(Vec::<u8>::new()));
        writer
            .start_file("example/mod.json", SimpleFileOptions::default())
            .unwrap();
        writer.write_all(manifest.to_string().as_bytes()).unwrap();
        writer.finish().unwrap().into_inner()
    }
    #[test]
    fn declarative_controls_load_and_python_packages_do_not() {
        let manifest = json!({"apiVersion":1,"id":"sample_mod","name":"Sample","version":"1","actions":[{"label":"Check","action":"mfish_check"}]});
        assert_eq!(
            parse(&package(manifest.clone())).unwrap().actions[0].action,
            "mfish_check"
        );
        let mut old = manifest.clone();
        old["entry"] = "main".into();
        assert!(parse(&package(old)).is_err());
        let mut invalid = manifest;
        invalid["actions"][0]["action"] = "clear_desktop_install".into();
        assert!(parse(&package(invalid)).is_err());
    }
}
