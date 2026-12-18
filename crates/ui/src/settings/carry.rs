//! Settings › System › Move to another computer: the settings folder's files that make the app
//! yours, in one file to carry to the venue laptop. Jam's log goes along with its taste: a taste
//! profile of another `FORMAT` is made again from the favourites and the log, so a profile carried
//! without its log would be lost at the next such update (user, 2026-11-16).
use crate::files::Settings;
use crate::jam::{log, profile};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::Path;

/// What a carried file says it is, so any other JSON is refused.
const KIND: &str = "fraktvlizer-settings";
/// The settings folder's files carried, by their names there, beside the log's rolled-over parts
/// (`log::parts`). Nothing else is ever written.
const CARRIED: [&str; 7] = [
    "settings.json",
    crate::favourites::FILE,
    crate::folders::FILE,
    profile::FILE,
    "templates.json",
    log::FILE,
    crate::lfo_editor::PRESETS_FILE,
];
/// The file extension the export dialog offers.
pub const EXTENSION: &str = "fraktvlizer-settings";

#[derive(Serialize, Deserialize)]
struct Carried {
    kind: String,
    format: u32,
    /// Each carried file's text, by its name in the settings folder.
    files: BTreeMap<String, String>,
}

/// The settings with what belongs to this computer only left out: the last show's rig, the
/// devices, the GPU, the ffmpeg program and plugin folders are another computer's names, and the Benchmark offer
/// answered was for this computer (`benchmark.json` is never carried at all), as are the phone
/// companion's pairing token and the floating monitors, placed by this computer's displays.
fn portable(settings: Settings) -> Settings {
    Settings {
        last_setup: None,
        last_mappings: None,
        audio_input: None,
        camera: None,
        gpu: None,
        benchmark_asked: None,
        midi_off: Vec::new(),
        ffmpeg: None,
        plugin_folders: Vec::new(),
        phone_token: String::new(),
        floating: Vec::new(),
        capture: crate::capture::Prefs { folder: None, ..settings.capture },
        ..settings
    }
}

/// The carried files of the settings folder `dir` as one text; those not there are left out.
pub fn export(dir: &Path) -> Result<String, String> {
    let mut files = BTreeMap::new();
    for name in CARRIED.map(String::from).into_iter().chain(log::parts(dir)) {
        // a packed part is carried unpacked, under its plain name
        let Some(text) = log::text(dir, &name) else { continue };
        let name = log::plain(&name);
        let text = if name == "settings.json" {
            let settings: Settings = serde_json::from_str(&text).unwrap_or_default();
            serde_json::to_string_pretty(&portable(settings)).map_err(|e| e.to_string())?
        } else {
            text
        };
        files.insert(name.to_string(), text);
    }
    serde_json::to_string(&Carried { kind: KIND.into(), format: 1, files }).map_err(|e| e.to_string())
}

/// Put the files of an exported `text` into the settings folder `dir`, each file there before
/// kept beside it as `<name>.before-import-<seconds>.<ext>`. This computer's own settings
/// (`portable` leaves them out) stay as `here` has them. Returns the files put in.
pub fn import(dir: &Path, text: &str, here: &Settings) -> Result<Vec<String>, String> {
    let carried: Carried = serde_json::from_str(text).map_err(|_| "This is not a Fraktvlizer settings file".to_string())?;
    if carried.kind != KIND {
        return Err("This is not a Fraktvlizer settings file".into());
    }
    let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |since| since.as_secs());
    let mut put = Vec::new();
    let carried_parts = carried.files.keys().filter(|name| log::part(name).is_some()).cloned();
    // a carried log replaces the whole log, so this computer's parts are kept aside with the rest
    let carries_log = carried.files.keys().any(|name| name == log::FILE || log::part(name).is_some());
    let own_parts = if carries_log { log::parts(dir) } else { Vec::new() };
    let mut names: Vec<String> = CARRIED.map(String::from).into_iter().chain(carried_parts).chain(own_parts).collect();
    names.sort();
    names.dedup();
    for name in &names {
        let name = name.as_str();
        let file = dir.join(name);
        let Some(text) = carried.files.get(name) else {
            if log::part(name).is_some() && file.is_file() {
                std::fs::rename(&file, dir.join(aside(name, stamp))).map_err(|e| format!("Could not keep the {name} there was: {e}"))?;
            }
            continue;
        };
        let text = if name == "settings.json" {
            let settings: Settings = serde_json::from_str(text).map_err(|e| format!("Its settings do not read: {e}"))?;
            let ours = Settings {
                last_setup: here.last_setup.clone(),
                last_mappings: here.last_mappings.clone(),
                audio_input: here.audio_input.clone(),
                camera: here.camera.clone(),
                gpu: here.gpu.clone(),
                benchmark_asked: here.benchmark_asked.clone(),
                midi_off: here.midi_off.clone(),
                ffmpeg: here.ffmpeg.clone(),
                plugin_folders: here.plugin_folders.clone(),
                phone_token: here.phone_token.clone(),
                floating: here.floating.clone(),
                capture: crate::capture::Prefs { folder: here.capture.folder.clone(), ..settings.capture },
                ..settings
            };
            serde_json::to_string_pretty(&ours).map_err(|e| e.to_string())?
        } else {
            text.clone()
        };
        if file.is_file() {
            std::fs::rename(&file, dir.join(aside(name, stamp))).map_err(|e| format!("Could not keep the {name} there was: {e}"))?;
        }
        engine::write_whole(&file, &text).map_err(|e| format!("Could not write {name}: {e}"))?;
        put.push(name.to_string());
    }
    Ok(put)
}

/// Where a file there before an import is kept: `<name>.before-import-<seconds>.<ext>`, which
/// `log::part` does not read as a part of the log.
fn aside(name: &str, stamp: u64) -> String {
    let path = Path::new(name);
    let (stem, extension) =
        (path.file_stem().unwrap_or_default().to_string_lossy(), path.extension().unwrap_or_default().to_string_lossy());
    format!("{stem}.before-import-{stamp}.{extension}")
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Everything carried arrives as it was, but this computer's own settings; what was there
    /// is kept beside it; other JSON is refused.
    #[test]
    fn settings_taste_and_the_log_move_to_another_computer() {
        let base = std::env::temp_dir().join(format!("fraktvlizer-carry-{}", std::process::id()));
        let (from, to) = (base.join("from"), base.join("to"));
        let _ = std::fs::remove_dir_all(&base);
        std::fs::create_dir_all(&from).unwrap();
        std::fs::create_dir_all(&to).unwrap();
        let mine = Settings { zoom: 1.25, gpu: Some("Studio GPU".into()), camera: Some("Studio cam".into()), ..Settings::default() };
        std::fs::write(from.join("settings.json"), serde_json::to_string(&mine).unwrap()).unwrap();
        for name in [crate::favourites::FILE, profile::FILE, log::FILE, log::OLD] {
            std::fs::write(from.join(name), format!("{name} from the studio")).unwrap();
        }
        let venue = Settings { gpu: Some("Laptop GPU".into()), ..Settings::default() };
        std::fs::write(to.join(profile::FILE), "the laptop's taste").unwrap();
        std::fs::write(to.join("jam-log.5.jsonl"), "the laptop's log").unwrap();

        let carried = export(&from).unwrap();
        let put = import(&to, &carried, &venue).unwrap();
        assert_eq!(put.len(), 5, "no templates.json was there to carry: {put:?}");
        let arrived: Settings = serde_json::from_str(&std::fs::read_to_string(to.join("settings.json")).unwrap()).unwrap();
        assert_eq!((arrived.zoom, arrived.gpu.as_deref(), arrived.camera), (1.25, Some("Laptop GPU"), None));
        for name in [crate::favourites::FILE, profile::FILE, log::FILE, log::OLD] {
            assert_eq!(std::fs::read_to_string(to.join(name)).unwrap(), format!("{name} from the studio"));
        }
        let kept =
            std::fs::read_dir(&to).unwrap().flatten().find(|entry| entry.file_name().to_string_lossy().starts_with("taste.before-import-"));
        assert_eq!(std::fs::read_to_string(kept.unwrap().path()).unwrap(), "the laptop's taste");
        assert_eq!(log::parts(&to), [log::OLD], "the laptop's own part is kept aside, out of the log");
        assert!(import(&to, "{\"zoom\": 1.0}", &venue).is_err());
        std::fs::remove_dir_all(&base).unwrap();
    }
}
