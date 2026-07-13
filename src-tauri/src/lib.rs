use serde::Serialize;
use std::fs;
use std::io::Cursor;
use std::path::{Path, PathBuf};
use tauri_plugin_dialog::DialogExt;

const GAME_ID: u64 = 20674;
const API: &str = "https://gamebanana.com/apiv11";

#[derive(Serialize, Clone)]
struct ModEntry {
    id: u64,
    name: String,
    author: String,
    category: String,
    thumb: String,
    profile_url: String,
}

#[derive(Serialize)]
struct ModPage {
    mods: Vec<ModEntry>,
    total: u64,
}

#[derive(Serialize)]
struct GameInfo {
    path: String,
    packs: Vec<String>,
}

fn client() -> reqwest::Client {
    reqwest::Client::builder()
        .user_agent("tcv-mod-manager")
        .build()
        .unwrap()
}

fn game_dir() -> Option<PathBuf> {
    let base = dirs::config_dir()?;
    let p = base.join("YeahMaybe").join("ChoicerVoicer").join("game");
    if p.is_dir() {
        Some(p)
    } else {
        None
    }
}

fn sanitize(name: &str) -> String {
    let cleaned: String = name
        .chars()
        .map(|c| if "\\/:*?\"<>|".contains(c) { '_' } else { c })
        .collect();
    let trimmed = cleaned.trim().to_string();
    if trimmed.is_empty() {
        "pack".to_string()
    } else {
        trimmed
    }
}

fn target_folder(dir: &Path, category: &str) -> String {
    let c = category.to_lowercase();
    let keyword = if c.contains("player") || c.contains("contestant") {
        "player"
    } else if c.contains("studio") {
        "studio"
    } else if c.contains("judge") {
        "judge"
    } else if c.contains("menu") {
        "menu"
    } else if c.contains("host") {
        "host"
    } else if c.contains("chatter") {
        "chatter"
    } else {
        "voice"
    };

    if let Ok(entries) = fs::read_dir(dir) {
        for e in entries.flatten() {
            if e.path().is_dir() {
                if let Some(n) = e.file_name().to_str() {
                    if n.starts_with("packs_") && n.to_lowercase().contains(keyword) {
                        return n.to_string();
                    }
                }
            }
        }
    }

    let fallback = match keyword {
        "judge" => "packs_judges",
        _ => return format!("packs_{}", keyword),
    };
    fallback.to_string()
}

fn first_thumb(images: &serde_json::Value) -> String {
    if let Some(arr) = images.as_array() {
        if let Some(first) = arr.first() {
            let base = first["_sBaseUrl"].as_str().unwrap_or("");
            let file = first["_sFile220"]
                .as_str()
                .or_else(|| first["_sFile530"].as_str())
                .or_else(|| first["_sFile100"].as_str())
                .or_else(|| first["_sFile"].as_str())
                .unwrap_or("");
            if !base.is_empty() && !file.is_empty() {
                return format!("{}/{}", base, file);
            }
        }
    }
    String::new()
}

fn copy_dir(src: &Path, dest: &Path) -> std::io::Result<()> {
    fs::create_dir_all(dest)?;
    for entry in fs::read_dir(src)? {
        let entry = entry?;
        let path = entry.path();
        let d = dest.join(entry.file_name());
        if path.is_dir() {
            copy_dir(&path, &d)?;
        } else {
            fs::copy(&path, &d)?;
        }
    }
    Ok(())
}

fn state_file() -> PathBuf {
    let base = dirs::config_dir().unwrap().join("tcv-mod-manager");
    let _ = fs::create_dir_all(&base);
    base.join("installed.json")
}

fn load_state() -> serde_json::Map<String, serde_json::Value> {
    if let Ok(s) = fs::read_to_string(state_file()) {
        if let Ok(v) = serde_json::from_str::<serde_json::Value>(&s) {
            if let Some(m) = v.as_object() {
                return m.clone();
            }
        }
    }
    serde_json::Map::new()
}

fn save_state(m: &serde_json::Map<String, serde_json::Value>) {
    let v = serde_json::Value::Object(m.clone());
    let _ = fs::write(state_file(), serde_json::to_string_pretty(&v).unwrap());
}

fn settings_file() -> PathBuf {
    let base = dirs::config_dir().unwrap().join("tcv-mod-manager");
    let _ = fs::create_dir_all(&base);
    base.join("settings.json")
}

fn load_setting(key: &str) -> Option<String> {
    let s = fs::read_to_string(settings_file()).ok()?;
    let v: serde_json::Value = serde_json::from_str(&s).ok()?;
    v.get(key)?.as_str().map(|x| x.to_string())
}

fn save_setting(key: &str, val: &str) {
    let mut v: serde_json::Value = fs::read_to_string(settings_file())
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_else(|| serde_json::json!({}));
    v[key] = serde_json::Value::String(val.to_string());
    let _ = fs::write(settings_file(), serde_json::to_string_pretty(&v).unwrap());
}

fn detect_format(bytes: &[u8]) -> &'static str {
    if bytes.len() >= 6 && &bytes[0..6] == b"\x37\x7A\xBC\xAF\x27\x1C" {
        return "7z";
    }
    if bytes.len() >= 2 && &bytes[0..2] == b"PK" {
        return "zip";
    }
    if bytes.len() >= 4 && &bytes[0..4] == b"Rar!" {
        return "rar";
    }
    "unknown"
}

fn extract_archive(bytes: &[u8], out: &Path, name: &str) -> Result<(), String> {
    fs::create_dir_all(out).map_err(|e| e.to_string())?;
    match detect_format(bytes) {
        "zip" => {
            let mut z = zip::ZipArchive::new(Cursor::new(bytes)).map_err(|e| e.to_string())?;
            z.extract(out).map_err(|e| e.to_string())?;
        }
        "7z" => {
            let tmp_arc = std::env::temp_dir().join(format!("tcv_{}.7z", sanitize(name)));
            fs::write(&tmp_arc, bytes).map_err(|e| e.to_string())?;
            let res = sevenz_rust::decompress_file(&tmp_arc, out).map_err(|e| e.to_string());
            let _ = fs::remove_file(&tmp_arc);
            res?;
        }
        "rar" => {
            let tmp_arc = std::env::temp_dir().join(format!("tcv_{}.rar", sanitize(name)));
            fs::write(&tmp_arc, bytes).map_err(|e| e.to_string())?;
            let result = (|| -> Result<(), String> {
                let mut archive = unrar::Archive::new(&tmp_arc)
                    .open_for_processing()
                    .map_err(|e| e.to_string())?;
                while let Some(header) = archive.read_header().map_err(|e| e.to_string())? {
                    archive = if header.entry().is_file() {
                        header.extract_with_base(out).map_err(|e| e.to_string())?
                    } else {
                        header.skip().map_err(|e| e.to_string())?
                    };
                }
                Ok(())
            })();
            let _ = fs::remove_file(&tmp_arc);
            result?;
        }
        _ => return Err("Unsupported archive format (not zip, rar, or 7z)".into()),
    }
    Ok(())
}

fn extract_pack(bytes: &[u8], target: &Path, mod_name: &str) -> Result<String, String> {
    let tmp = std::env::temp_dir().join(format!("tcv_ex_{}", sanitize(mod_name)));
    if tmp.exists() {
        let _ = fs::remove_dir_all(&tmp);
    }
    extract_archive(bytes, &tmp, mod_name)?;

    let entries: Vec<PathBuf> = fs::read_dir(&tmp)
        .map_err(|e| e.to_string())?
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.file_name().map(|n| n != "__MACOSX").unwrap_or(true))
        .collect();

    let dirs: Vec<&PathBuf> = entries.iter().filter(|p| p.is_dir()).collect();
    let files: Vec<&PathBuf> = entries.iter().filter(|p| p.is_file()).collect();

    let final_name = if dirs.len() == 1 && files.is_empty() {
        let src = dirs[0];
        let name = src.file_name().unwrap().to_string_lossy().to_string();
        let dest = target.join(&name);
        if dest.exists() {
            fs::remove_dir_all(&dest).map_err(|e| e.to_string())?;
        }
        copy_dir(src, &dest).map_err(|e| e.to_string())?;
        name
    } else {
        let name = sanitize(mod_name);
        let dest = target.join(&name);
        if dest.exists() {
            fs::remove_dir_all(&dest).map_err(|e| e.to_string())?;
        }
        fs::create_dir_all(&dest).map_err(|e| e.to_string())?;
        for p in &entries {
            let d = dest.join(p.file_name().unwrap());
            if p.is_dir() {
                copy_dir(p, &d).map_err(|e| e.to_string())?;
            } else {
                fs::copy(p, &d).map_err(|e| e.to_string())?;
            }
        }
        name
    };

    let _ = fs::remove_dir_all(&tmp);
    Ok(final_name)
}

#[tauri::command]
fn get_game_path() -> Result<GameInfo, String> {
    let dir = game_dir()
        .ok_or("Could not find the Choicer Voicer game folder. Is the game installed?")?;
    let mut packs = Vec::new();
    if let Ok(entries) = fs::read_dir(&dir) {
        for e in entries.flatten() {
            if e.path().is_dir() {
                if let Some(name) = e.file_name().to_str() {
                    if name.starts_with("packs_") {
                        packs.push(name.to_string());
                    }
                }
            }
        }
    }
    packs.sort();
    Ok(GameInfo {
        path: dir.to_string_lossy().to_string(),
        packs,
    })
}

#[tauri::command]
async fn list_mods(page: u32) -> Result<ModPage, String> {
    let url = format!("{}/Game/{}/Subfeed?_nPage={}", API, GAME_ID, page);
    let json: serde_json::Value = client()
        .get(&url)
        .send()
        .await
        .map_err(|e| e.to_string())?
        .json()
        .await
        .map_err(|e| e.to_string())?;

    let total = json["_aMetadata"]["_nRecordCount"].as_u64().unwrap_or(0);
    let mut mods = Vec::new();

    if let Some(records) = json["_aRecords"].as_array() {
        for r in records {
            if r["_sModelName"].as_str() != Some("Mod") {
                continue;
            }
            if !r["_bHasFiles"].as_bool().unwrap_or(false) {
                continue;
            }
            mods.push(ModEntry {
                id: r["_idRow"].as_u64().unwrap_or(0),
                name: r["_sName"].as_str().unwrap_or("Untitled").to_string(),
                author: r["_aSubmitter"]["_sName"].as_str().unwrap_or("Unknown").to_string(),
                category: r["_aRootCategory"]["_sName"].as_str().unwrap_or("").to_string(),
                thumb: first_thumb(&r["_aPreviewMedia"]["_aImages"]),
                profile_url: r["_sProfileUrl"].as_str().unwrap_or("").to_string(),
            });
        }
    }

    Ok(ModPage { mods, total })
}

async fn download_url(id: u64) -> Result<String, String> {
    let url = format!("{}/Mod/{}/DownloadPage", API, id);
    let json: serde_json::Value = client()
        .get(&url)
        .send()
        .await
        .map_err(|e| e.to_string())?
        .json()
        .await
        .map_err(|e| e.to_string())?;

    let files = json["_aFiles"]
        .as_array()
        .ok_or_else(|| format!("Unexpected download response: {}", json))?;

    let pick = files
        .iter()
        .find(|f| {
            f["_sFile"]
                .as_str()
                .map(|s| {
                    let l = s.to_lowercase();
                    l.ends_with(".zip") || l.ends_with(".rar") || l.ends_with(".7z")
                })
                .unwrap_or(false)
        })
        .or_else(|| files.first())
        .ok_or("This mod has no downloadable files")?;

    pick["_sDownloadUrl"]
        .as_str()
        .map(|s| s.to_string())
        .ok_or_else(|| "No download URL in file entry".to_string())
}

#[tauri::command]
async fn install_mod(id: u64, name: String, category: String) -> Result<String, String> {
    let dir = game_dir().ok_or("Game folder not found")?;
    let packs = target_folder(&dir, &category);
    let target = dir.join(&packs);
    if !target.is_dir() {
        fs::create_dir_all(&target).map_err(|e| e.to_string())?;
    }

    let dl = download_url(id).await?;
    let bytes = client()
        .get(&dl)
        .send()
        .await
        .map_err(|e| e.to_string())?
        .bytes()
        .await
        .map_err(|e| e.to_string())?;

    let folder = extract_pack(bytes.as_ref(), &target, &name)?;

    let mut state = load_state();
    state.insert(
        id.to_string(),
        serde_json::json!({ "packs": packs, "folder": folder }),
    );
    save_state(&state);

    Ok(folder)
}

#[tauri::command]
fn list_installed() -> Vec<u64> {
    load_state().keys().filter_map(|k| k.parse().ok()).collect()
}

#[tauri::command]
fn uninstall_mod(id: u64) -> Result<(), String> {
    let dir = game_dir().ok_or("Game folder not found")?;
    let mut state = load_state();
    if let Some(v) = state.get(&id.to_string()) {
        let (packs, folder) = match v {
            serde_json::Value::String(s) => ("packs_voice".to_string(), s.clone()),
            _ => (
                v["packs"].as_str().unwrap_or("packs_voice").to_string(),
                v["folder"].as_str().unwrap_or("").to_string(),
            ),
        };
        if !folder.is_empty() {
            let p = dir.join(&packs).join(&folder);
            if p.is_dir() {
                fs::remove_dir_all(&p).map_err(|e| e.to_string())?;
            }
        }
    }
    state.remove(&id.to_string());
    save_state(&state);
    Ok(())
}

#[tauri::command]
async fn launch_game(app: tauri::AppHandle) -> Result<(), String> {
    let exe = match load_setting("game_exe") {
        Some(p) if Path::new(&p).is_file() => PathBuf::from(p),
        _ => {
            let picked = app
                .dialog()
                .file()
                .add_filter("Game executable", &["exe"])
                .set_title("Select The Choicer Voicer .exe")
                .blocking_pick_file()
                .ok_or("No file selected")?;
            let p = picked.into_path().map_err(|e| e.to_string())?;
            save_setting("game_exe", &p.to_string_lossy());
            p
        }
    };

    let dir = exe.parent().ok_or("Invalid executable path")?;
    std::process::Command::new(&exe)
        .current_dir(dir)
        .spawn()
        .map_err(|e| e.to_string())?;
    Ok(())
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        .invoke_handler(tauri::generate_handler![
            get_game_path,
            list_mods,
            install_mod,
            list_installed,
            uninstall_mod,
            launch_game
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}