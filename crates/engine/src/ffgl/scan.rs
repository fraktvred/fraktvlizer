//! Finding plugins: the folders looked in, the plugin files in them, whether each is built for this
//! computer (read from the file, never by loading it), and what each says about itself (loaded in
//! a helper, never in the app). A plugin built for another computer is listed with why, not worked
//! round (user, 2026-12-04).
use super::{Found, PluginInfo};
use std::path::{Path, PathBuf};

/// The folders looked in by default: the FreeFrame folders Resolume reads, then `own` (the
/// settings folder's, `own_folder`). On Windows: the shared FreeFrame folders in Common Files (the
/// 32-bit one too, so its plugins are listed with why they don't run) and Resolume's Extra Effects
/// in Documents (shortcut: Documents under the user's profile, not a moved Documents folder).
pub fn default_folders(own: &Path) -> Vec<PathBuf> {
    let mut folders = Vec::new();
    if cfg!(target_os = "macos") {
        folders.push(PathBuf::from("/Library/Graphics/FreeFrame Plug-Ins"));
        if let Some(home) = std::env::var_os("HOME") {
            folders.push(Path::new(&home).join("Library/Graphics/FreeFrame Plug-Ins"));
        }
    }
    if cfg!(windows) {
        for common in ["CommonProgramFiles", "CommonProgramFiles(x86)"] {
            if let Some(common) = std::env::var_os(common) {
                folders.push(Path::new(&common).join("FreeFrame"));
            }
        }
        if let Some(profile) = std::env::var_os("USERPROFILE") {
            for app in ["Resolume Arena", "Resolume Avenue"] {
                folders.push(Path::new(&profile).join("Documents").join(app).join("Extra Effects"));
            }
        }
    }
    folders.dedup();
    folders.push(own.to_path_buf());
    folders
}

/// How deep in a folder plugins are looked for: vendors put theirs in a folder of their own.
const DEPTH: usize = 3;

/// The plugin files in `folders`, in order, each once.
fn plugin_files(folders: &[PathBuf]) -> Vec<PathBuf> {
    fn walk(folder: &Path, depth: usize, into: &mut Vec<PathBuf>) {
        let Ok(entries) = std::fs::read_dir(folder) else { return };
        let mut entries: Vec<PathBuf> = entries.filter_map(|entry| Some(entry.ok()?.path())).collect();
        entries.sort();
        for path in entries {
            let extension = path.extension().and_then(|e| e.to_str()).map(str::to_ascii_lowercase);
            if matches!(extension.as_deref(), Some("bundle" | "dll" | "so")) || super::is_scene(&path) {
                into.push(path);
            } else if depth > 1 && path.is_dir() {
                walk(&path, depth - 1, into);
            }
        }
    }
    let mut files = Vec::new();
    for folder in folders {
        // a scene dropped into the app is looked for by itself, not everything in its folder (Downloads, mostly)
        if super::is_scene(folder) && folder.is_file() {
            files.push(folder.clone());
        } else {
            walk(folder, DEPTH, &mut files);
        }
    }
    let mut seen = std::collections::HashSet::new();
    files.retain(|path| seen.insert(path.clone()));
    files
}

fn modified(path: &Path) -> u64 {
    let binary = if cfg!(target_os = "macos") { super_binary(path) } else { path.to_path_buf() };
    let time = std::fs::metadata(&binary).or_else(|_| std::fs::metadata(path)).and_then(|meta| meta.modified());
    time.ok().and_then(|time| time.duration_since(std::time::UNIX_EPOCH).ok()).map_or(0, |since| since.as_secs())
}

/// The program inside a macOS `.bundle`.
fn super_binary(bundle: &Path) -> PathBuf {
    bundle.join("Contents/MacOS").join(bundle.file_stem().unwrap_or_default())
}

/// Why the plugin at `path` cannot run on this computer, read from the file alone; None when it can.
pub fn not_for_this_computer(path: &Path) -> Option<String> {
    if super::is_scene(path) {
        return (!cfg!(target_os = "macos")).then(|| "A three.js scene, which plays only in the app for macOS so far".into());
    }
    let extension = path.extension().and_then(|e| e.to_str()).map(str::to_ascii_lowercase);
    let system = match extension.as_deref() {
        Some("bundle") => "macOS",
        Some("dll") => "Windows",
        _ => "Linux",
    };
    if cfg!(windows) {
        if system != "Windows" {
            return Some(format!("A plugin for {system}, which cannot run on Windows"));
        }
        return not_for_this_windows(path);
    }
    if cfg!(target_os = "linux") {
        if system != "Linux" {
            return Some(format!("A plugin for {system}, which cannot run on Linux"));
        }
        return not_for_this_linux(path);
    }
    if !cfg!(target_os = "macos") {
        return Some("FFGL plugins do not run on this system yet".into());
    }
    if system != "macOS" {
        return Some(format!("A plugin for {system}, which cannot run on a Mac"));
    }
    let Ok(bytes) = read_head(&super_binary(path)) else {
        return Some("Not an FFGL plugin: the bundle holds no program".into());
    };
    let kinds = cpu_kinds(&bytes);
    if kinds.is_empty() {
        return Some("Not an FFGL plugin: the bundle's program is not one for a Mac".into());
    }
    let here = if cfg!(target_arch = "aarch64") { ARM64 } else { X86_64 };
    if kinds.contains(&here) {
        return None;
    }
    Some(match (kinds.contains(&X86_64), kinds.contains(&ARM64)) {
        (true, false) => "Built for Intel Macs only: ask its maker for an Apple silicon version".into(),
        (false, true) => "Built for Apple silicon only".into(),
        _ => "Built for another kind of processor".into(),
    })
}

const ARM64: u32 = 0x0100_000c;
const X86_64: u32 = 0x0100_0007;

/// Why the `.dll` at `path` cannot run in this app, read from its PE header; None when it can.
fn not_for_this_windows(path: &Path) -> Option<String> {
    let Ok(bytes) = read_head(path) else {
        return Some("The plugin's file could not be read".into());
    };
    let Some(machine) = pe_machine(&bytes) else {
        return Some("Not an FFGL plugin: not a Windows program library".into());
    };
    let here = if cfg!(target_arch = "aarch64") { PE_ARM64 } else { PE_X64 };
    if machine == here {
        return None;
    }
    Some(match machine {
        PE_X86 => "A 32-bit plugin, which cannot run in a 64-bit app: ask its maker for a 64-bit version".into(),
        PE_X64 => "Built for Intel and AMD processors only".into(),
        PE_ARM64 => "Built for Windows on Arm only".into(),
        _ => "Built for another kind of processor".into(),
    })
}

const PE_X86: u16 = 0x014c;
const PE_X64: u16 = 0x8664;
const PE_ARM64: u16 = 0xaa64;

/// The processor a PE file (a Windows `.dll`) is built for: the COFF header's machine, found
/// through the DOS header's offset to it at 0x3c; None for anything else.
fn pe_machine(bytes: &[u8]) -> Option<u16> {
    if bytes.get(..2)? != b"MZ" {
        return None;
    }
    let at = u32::from_le_bytes(bytes.get(0x3c..0x40)?.try_into().ok()?) as usize;
    if bytes.get(at..at + 4)? != b"PE\0\0" {
        return None;
    }
    Some(u16::from_le_bytes(bytes.get(at + 4..at + 6)?.try_into().ok()?))
}

/// Why the `.so` at `path` cannot run in this app, read from its ELF header; None when it can.
fn not_for_this_linux(path: &Path) -> Option<String> {
    let Ok(bytes) = read_head(path) else {
        return Some("The plugin's file could not be read".into());
    };
    let Some((bits, machine)) = elf_machine(&bytes) else {
        return Some("Not an FFGL plugin: not a Linux program library".into());
    };
    let here = if cfg!(target_arch = "aarch64") { ELF_ARM64 } else { ELF_X64 };
    if bits == 64 && machine == here {
        return None;
    }
    Some(match (bits, machine) {
        (32, _) => "A 32-bit plugin, which cannot run in a 64-bit app: ask its maker for a 64-bit version".into(),
        (_, ELF_X64) => "Built for Intel and AMD processors only".into(),
        (_, ELF_ARM64) => "Built for Arm processors only".into(),
        _ => "Built for another kind of processor".into(),
    })
}

const ELF_X64: u16 = 0x3e;
const ELF_ARM64: u16 = 0xb7;

/// Whether an ELF file (a Linux `.so`) is 32- or 64-bit, and the processor it is built for (the
/// header's machine at 18, little-endian as on every processor the app runs on); None for anything
/// else.
fn elf_machine(bytes: &[u8]) -> Option<(u8, u16)> {
    if bytes.get(..4)? != b"\x7fELF" {
        return None;
    }
    let bits = match bytes.get(4)? {
        1 => 32,
        2 => 64,
        _ => return None,
    };
    Some((bits, u16::from_le_bytes(bytes.get(18..20)?.try_into().ok()?)))
}

/// The first bytes of `path`: enough for a Mach-O header and a fat header's slices.
fn read_head(path: &Path) -> std::io::Result<Vec<u8>> {
    use std::io::Read;
    let mut head = Vec::with_capacity(4096);
    std::fs::File::open(path)?.take(4096).read_to_end(&mut head)?;
    Ok(head)
}

/// The processor kinds a Mach-O file's header names: one for a thin file, each slice's for a
/// universal ("fat") one; none for anything else.
fn cpu_kinds(bytes: &[u8]) -> Vec<u32> {
    let word = |at: usize, big: bool| -> Option<u32> {
        let four: [u8; 4] = bytes.get(at..at + 4)?.try_into().ok()?;
        Some(if big { u32::from_be_bytes(four) } else { u32::from_le_bytes(four) })
    };
    match word(0, true) {
        // fat: slices of 20 bytes (32-bit) or 32 (64-bit) after an 8-byte header, big-endian
        Some(magic @ (0xcafe_babe | 0xcafe_babf)) => {
            let step = if magic == 0xcafe_babe { 20 } else { 32 };
            let count = word(4, true).unwrap_or(0).min(16) as usize;
            (0..count).filter_map(|slice| word(8 + slice * step, true)).collect()
        }
        // thin 64-bit or 32-bit, little-endian on every Mac
        Some(0xcffa_edfe | 0xcefa_edfe) => word(4, false).into_iter().collect(),
        _ => Vec::new(),
    }
}

/// The plugins in `folders`, each built for this computer loaded in a helper to read what it is;
/// `known` (the last scan) is kept for files that have not changed. Waits for every helper: call it
/// off the UI and render threads.
pub fn scan(folders: &[PathBuf], known: &[Found]) -> Vec<Found> {
    plugin_files(folders)
        .into_iter()
        .map(|path| {
            let modified = modified(&path);
            if let Some(same) = known.iter().find(|found| found.path == path && found.modified == modified) {
                return same.clone();
            }
            let info = match not_for_this_computer(&path) {
                Some(why) => Err(why),
                None => describe(&path),
            };
            Found { path, modified, info }
        })
        .collect()
}

#[cfg(any(target_os = "macos", windows, target_os = "linux"))]
fn describe(path: &Path) -> Result<PluginInfo, String> {
    let helper = super::Helper::start(path)?;
    match helper.info.kind {
        super::PluginKind::Mixer => Err("A mixer, which takes two pictures: not offered".into()),
        _ => Ok(helper.info.clone()),
    }
}

#[cfg(not(any(target_os = "macos", windows, target_os = "linux")))]
fn describe(_: &Path) -> Result<PluginInfo, String> {
    Err("FFGL plugins do not run on this system yet".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_scene_is_found_by_itself_and_in_a_folder() {
        let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/scenes");
        let scene = folder.join("Test_Scene.three.js");
        assert_eq!(plugin_files(&[scene.clone(), folder]), [scene]);
    }

    #[test]
    fn a_plugins_processors_are_read_from_its_header() {
        let mut thin_arm = vec![0xcf, 0xfa, 0xed, 0xfe];
        thin_arm.extend(ARM64.to_le_bytes());
        assert_eq!(cpu_kinds(&thin_arm), [ARM64]);
        let mut fat = vec![0xca, 0xfe, 0xba, 0xbe, 0, 0, 0, 2];
        for kind in [X86_64, ARM64] {
            fat.extend(kind.to_be_bytes());
            fat.extend([0; 16]);
        }
        assert_eq!(cpu_kinds(&fat), [X86_64, ARM64]);
        assert!(cpu_kinds(b"MZ\x90\0").is_empty());
    }

    /// A PE header's start: the DOS header pointing at `PE\0\0` and the machine after it.
    fn pe(machine: u16) -> Vec<u8> {
        let mut bytes = vec![0; 0x80];
        bytes[..2].copy_from_slice(b"MZ");
        bytes[0x3c..0x40].copy_from_slice(&0x40u32.to_le_bytes());
        bytes[0x40..0x44].copy_from_slice(b"PE\0\0");
        bytes[0x44..0x46].copy_from_slice(&machine.to_le_bytes());
        bytes
    }

    #[test]
    fn a_windows_plugins_processor_is_read_from_its_header() {
        assert_eq!(pe_machine(&pe(PE_X64)), Some(PE_X64));
        assert_eq!(pe_machine(&pe(PE_X86)), Some(PE_X86));
        assert_eq!(pe_machine(b"MZ"), None);
        assert_eq!(pe_machine(&[0xcf, 0xfa, 0xed, 0xfe]), None);
    }

    /// An ELF header's start: the magic, the class (1 for 32-bit, 2 for 64), little-endian, the
    /// machine at 18.
    fn elf(class: u8, machine: u16) -> Vec<u8> {
        let mut bytes = vec![0; 64];
        bytes[..4].copy_from_slice(b"\x7fELF");
        bytes[4] = class;
        bytes[5] = 1;
        bytes[18..20].copy_from_slice(&machine.to_le_bytes());
        bytes
    }

    #[test]
    fn a_linux_plugins_processor_is_read_from_its_header() {
        assert_eq!(elf_machine(&elf(2, ELF_X64)), Some((64, ELF_X64)));
        assert_eq!(elf_machine(&elf(1, 3)), Some((32, 3)));
        assert_eq!(elf_machine(&pe(PE_X64)), None);
    }

    #[test]
    #[cfg(target_os = "linux")]
    fn a_32_bit_linux_plugin_says_so() {
        let dir = std::env::temp_dir().join(format!("fraktvlizer-ffgl-scan-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("Old.so"), elf(1, 3)).unwrap();
        std::fs::write(dir.join("Win.dll"), pe(PE_X64)).unwrap();
        let found = scan(std::slice::from_ref(&dir), &[]);
        let whys: Vec<_> = found.iter().map(|found| (found.file(), found.info.clone().err().unwrap_or_default())).collect();
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(whys.len(), 2, "{whys:?}");
        assert!(whys[0].0 == "Old.so" && whys[0].1.starts_with("A 32-bit plugin"), "{whys:?}");
        assert!(whys[1].0 == "Win.dll" && whys[1].1.contains("for Windows"), "{whys:?}");
    }

    #[test]
    #[cfg(windows)]
    fn a_32_bit_plugin_says_so() {
        let dir = std::env::temp_dir().join(format!("fraktvlizer-ffgl-scan-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("Vendor")).unwrap();
        std::fs::write(dir.join("Old.dll"), pe(PE_X86)).unwrap();
        std::fs::write(dir.join("Vendor/Text.dll"), b"not a program").unwrap();
        std::fs::create_dir_all(dir.join("Mac.bundle")).unwrap();
        let found = scan(std::slice::from_ref(&dir), &[]);
        let whys: Vec<_> = found.iter().map(|found| (found.file(), found.info.clone().err().unwrap_or_default())).collect();
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(whys.len(), 3, "{whys:?}");
        assert!(whys[0].0 == "Mac.bundle" && whys[0].1.contains("for macOS"), "{whys:?}");
        assert!(whys[1].0 == "Old.dll" && whys[1].1.starts_with("A 32-bit plugin"), "{whys:?}");
        assert!(whys[2].0 == "Text.dll" && whys[2].1.contains("not a Windows program"), "{whys:?}");
    }

    #[test]
    #[cfg(target_os = "macos")]
    fn an_intel_only_plugin_says_so() {
        let dir = std::env::temp_dir().join(format!("fraktvlizer-ffgl-scan-{}", std::process::id()));
        let program = dir.join("Old.bundle/Contents/MacOS");
        std::fs::create_dir_all(&program).unwrap();
        let mut intel = vec![0xcf, 0xfa, 0xed, 0xfe];
        intel.extend(X86_64.to_le_bytes());
        std::fs::write(program.join("Old"), &intel).unwrap();
        std::fs::create_dir_all(dir.join("Vendor/Empty.bundle")).unwrap();
        let found = scan(std::slice::from_ref(&dir), &[]);
        let whys: Vec<_> = found.iter().map(|found| (found.file(), found.info.clone().err().unwrap_or_default())).collect();
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(whys.len(), 2, "{whys:?}");
        assert!(whys[0].0 == "Old.bundle" && whys[0].1.starts_with("Built for Intel Macs only"), "{whys:?}");
        assert!(whys[1].0 == "Empty.bundle" && whys[1].1.contains("no program"), "{whys:?}");
    }
}
