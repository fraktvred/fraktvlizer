//! The keyboard overview's keys as the active keyboard layout labels them (user, 2026-11-14).
//!
//! The overview draws keys by their place on the keyboard (`keys::ROWS`, a US board); what a key
//! types depends on the layout. Here each place gets the character the layout gives it, and the
//! name its mappings use: egui names a key by that character where it has a name for it ("z" is
//! `Z` on a German keyboard, "+" is `Plus`), else by the place ("ü" stays `OpenBracket`), the
//! same rule as egui-winit's, so a cap shows what its mappings are on.
//!
//! The characters come from the system: Windows' active input language (`ToUnicodeEx` per scan
//! code), macOS's current keyboard layout (`UCKeyTranslate` per key code), Linux's configured
//! layout (xkbcommon per key code, `configured_layout`).

/// One key of the overview: its label, its width in key units, its mapping name ("" for a key
/// that maps nothing: modifiers).
pub type Cap = (String, f32, String);

/// The scan code (PC set 1) of each key `keys::ROWS` names by its US place.
const SCAN_CODES: [(&str, u32); 46] = [
    ("1", 0x02),
    ("2", 0x03),
    ("3", 0x04),
    ("4", 0x05),
    ("5", 0x06),
    ("6", 0x07),
    ("7", 0x08),
    ("8", 0x09),
    ("9", 0x0A),
    ("0", 0x0B),
    ("Minus", 0x0C),
    ("Equals", 0x0D),
    ("Q", 0x10),
    ("W", 0x11),
    ("E", 0x12),
    ("R", 0x13),
    ("T", 0x14),
    ("Y", 0x15),
    ("U", 0x16),
    ("I", 0x17),
    ("O", 0x18),
    ("P", 0x19),
    ("OpenBracket", 0x1A),
    ("CloseBracket", 0x1B),
    ("A", 0x1E),
    ("S", 0x1F),
    ("D", 0x20),
    ("F", 0x21),
    ("G", 0x22),
    ("H", 0x23),
    ("J", 0x24),
    ("K", 0x25),
    ("L", 0x26),
    ("Semicolon", 0x27),
    ("Quote", 0x28),
    ("Backslash", 0x2B),
    ("Z", 0x2C),
    ("X", 0x2D),
    ("C", 0x2E),
    ("V", 0x2F),
    ("B", 0x30),
    ("N", 0x31),
    ("M", 0x32),
    ("Comma", 0x33),
    ("Period", 0x34),
    ("Slash", 0x35),
];

/// The extra key of an ISO keyboard, between left Shift and the first letter ("<" in Germany).
const ISO_KEY: u32 = 0x56;

/// The name egui gives that key when it types nothing egui has a name for. On a Mac the key sends
/// the grave key's code (0x32: Apple swaps it with the key left of 1 on ISO boards), which
/// winit calls Backquote.
const ISO_PLACE: &str = if cfg!(target_os = "macos") { "Backtick" } else { "IntlBackslash" };

/// The overview's rows for the active layout: `us` (the US board) with every character key
/// relabelled. None where the system cannot say (then the caller draws `us` as it is).
pub fn rows(us: &[&[(&str, f32, &str)]]) -> Option<Vec<Vec<Cap>>> {
    let lookup = system()?;
    Some(relabel(us, lookup))
}

/// `us` relabelled by `typed`, which says what character a scan code types in the layout.
fn relabel(us: &[&[(&str, f32, &str)]], typed: impl Fn(u32) -> Option<char>) -> Vec<Vec<Cap>> {
    let key = |place: &str, at: u32| -> Option<Cap> {
        let c = typed(at)?;
        // capitals, as key caps print them; "ß" stays, since its capital is two letters ("SS")
        let label: String = if c.to_uppercase().count() == 1 { c.to_uppercase().collect() } else { c.to_string() };
        // egui's name for what it types, else for where it sits (egui-winit's own order)
        let name = eframe::egui::Key::from_name(&c.to_string()).map_or_else(|| place.to_string(), |key| key.name().to_string());
        Some((label, 1.0, name))
    };
    let mut rows: Vec<Vec<Cap>> = us
        .iter()
        .map(|row| {
            row.iter()
                .map(|(cap, width, name)| {
                    let at = SCAN_CODES.iter().find(|(place, _)| place == name).map(|(_, at)| *at);
                    match at.and_then(|at| key(name, at)) {
                        Some((label, _, mapped)) => (label, *width, mapped),
                        None => (cap.to_string(), *width, name.to_string()),
                    }
                })
                .collect()
        })
        .collect();
    // An ISO board has a key more, by left Shift, and the US backslash key sits by Enter, under
    // the tall Enter key. The system does not tell the board's shape, only the layout's: a layout
    // for ISO boards gives the two keys different characters ("<" and "#" in Germany), a US one
    // the same ("\").
    let iso = typed(ISO_KEY).filter(|c| Some(*c) != typed(0x2B)).and_then(|_| key(ISO_PLACE, ISO_KEY));
    // relabelling moves no key, so the US row says where the backslash key is
    if let Some(extra) = iso
        && rows.len() >= 4
        && let Some(hash) = us[1].iter().position(|(_, _, name)| *name == "Backslash")
    {
        let (label, _, name) = rows[1].remove(hash);
        // the top of the tall Enter key ends the row, at the backslash key's width
        rows[1].push(("↵".into(), 1.3, "Enter".into()));
        if let Some(enter) = rows[2].iter().position(|cap| cap.2 == "Enter") {
            rows[2][enter].1 = 1.0;
            rows[2].insert(enter, (label, 1.0, name));
        }
        if let Some(shift) = rows[3].first_mut() {
            shift.1 = 1.3;
        }
        rows[3].insert(1, (extra.0, 1.1, extra.2));
    }
    rows
}

/// What a scan code types in the active layout, without Shift. None on systems with no lookup.
#[cfg(windows)]
fn system() -> Option<impl Fn(u32) -> Option<char>> {
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetKeyboardLayout, MAPVK_VSC_TO_VK_EX, MapVirtualKeyExW, ToUnicodeEx};
    // the input language of this thread, which runs the control window
    // SAFETY: no arguments to get wrong; 0 asks for the calling thread
    let layout = unsafe { GetKeyboardLayout(0) };
    Some(move |scan: u32| {
        // SAFETY: plain values in; the buffer and the key state are ours and as long as said
        unsafe {
            let virtual_key = MapVirtualKeyExW(scan, MAPVK_VSC_TO_VK_EX, layout);
            if virtual_key == 0 {
                return None;
            }
            let state = [0u8; 256];
            let mut typed = [0u16; 4];
            // flag 4: leave the keyboard's state alone, so a dead key (^ ´ on a German board)
            // does not change what the next real key press types
            let count = ToUnicodeEx(virtual_key, scan, state.as_ptr(), typed.as_mut_ptr(), typed.len() as i32, 4, layout);
            // a dead key reports -1 with its own character in the buffer
            if count == 0 {
                return None;
            }
            char::decode_utf16(typed.iter().copied().take_while(|unit| *unit != 0)).next()?.ok().filter(|c| !c.is_control())
        }
    })
}

/// What a scan code types in the current keyboard layout, without modifiers. Only on the main
/// thread (the text input services want it), which runs the control window.
#[cfg(target_os = "macos")]
fn system() -> Option<impl Fn(u32) -> Option<char>> {
    use std::ffi::c_void;
    #[link(name = "Carbon", kind = "framework")]
    unsafe extern "C" {
        static kTISPropertyUnicodeKeyLayoutData: *const c_void;
        fn TISCopyCurrentKeyboardLayoutInputSource() -> *mut c_void;
        fn TISGetInputSourceProperty(source: *mut c_void, key: *const c_void) -> *const c_void;
        fn LMGetKbdType() -> u8;
        fn KBGetLayoutType(keyboard_type: i16) -> u32;
        #[allow(clippy::too_many_arguments)]
        fn UCKeyTranslate(
            layout: *const c_void,
            code: u16,
            action: u16,
            modifiers: u32,
            keyboard_type: u32,
            options: u32,
            dead_keys: *mut u32,
            length: usize,
            actual: *mut usize,
            text: *mut u16,
        ) -> i32;
    }
    #[link(name = "CoreFoundation", kind = "framework")]
    unsafe extern "C" {
        fn CFDataGetBytePtr(data: *const c_void) -> *const u8;
        fn CFDataGetLength(data: *const c_void) -> isize;
        fn CFRelease(object: *const c_void);
    }
    // macOS's key code of each place in SCAN_CODES, by its scan code
    const MAC_CODES: [(u32, u16); 46] = [
        (0x02, 0x12),
        (0x03, 0x13),
        (0x04, 0x14),
        (0x05, 0x15),
        (0x06, 0x17),
        (0x07, 0x16),
        (0x08, 0x1A),
        (0x09, 0x1C),
        (0x0A, 0x19),
        (0x0B, 0x1D),
        (0x0C, 0x1B),
        (0x0D, 0x18),
        (0x10, 0x0C),
        (0x11, 0x0D),
        (0x12, 0x0E),
        (0x13, 0x0F),
        (0x14, 0x11),
        (0x15, 0x10),
        (0x16, 0x20),
        (0x17, 0x22),
        (0x18, 0x1F),
        (0x19, 0x23),
        (0x1A, 0x21),
        (0x1B, 0x1E),
        (0x1E, 0x00),
        (0x1F, 0x01),
        (0x20, 0x02),
        (0x21, 0x03),
        (0x22, 0x05),
        (0x23, 0x04),
        (0x24, 0x26),
        (0x25, 0x28),
        (0x26, 0x25),
        (0x27, 0x29),
        (0x28, 0x27),
        (0x2B, 0x2A),
        (0x2C, 0x06),
        (0x2D, 0x07),
        (0x2E, 0x08),
        (0x2F, 0x09),
        (0x30, 0x0B),
        (0x31, 0x2D),
        (0x32, 0x2E),
        (0x33, 0x2B),
        (0x34, 0x2F),
        (0x35, 0x2C),
    ];
    // SAFETY: Carbon calls without arguments to get wrong; the layout data is copied out below
    // before the input source is released, so nothing outlives it
    let (layout, keyboard_type) = unsafe {
        let source = TISCopyCurrentKeyboardLayoutInputSource();
        if source.is_null() {
            return None;
        }
        let data = TISGetInputSourceProperty(source, kTISPropertyUnicodeKeyLayoutData);
        // an input method (Japanese, Chinese) has no key layout of its own: keep the US board
        if data.is_null() {
            CFRelease(source);
            return None;
        }
        let layout = std::slice::from_raw_parts(CFDataGetBytePtr(data), CFDataGetLength(data) as usize).to_vec();
        CFRelease(source);
        (layout, LMGetKbdType())
    };
    // the extra key exists only on an ISO board (kKeyboardISO); an ANSI board's 0x32 is the grave key
    // SAFETY: a plain value in
    let iso = unsafe { KBGetLayoutType(keyboard_type as i16) } == u32::from_be_bytes(*b"ISO ");
    Some(move |scan: u32| {
        let code = if scan == ISO_KEY {
            if !iso {
                return None;
            }
            0x32
        } else {
            MAC_CODES.iter().find(|(at, _)| *at == scan)?.1
        };
        let mut text = [0u16; 4];
        let (mut dead_keys, mut actual) = (0u32, 0usize);
        // SAFETY: the layout bytes are ours and alive; the buffers are as long as said.
        // kUCKeyActionDisplay (3) with kUCKeyTranslateNoDeadKeysMask (1): a dead key gives its own character
        let status = unsafe {
            UCKeyTranslate(
                layout.as_ptr().cast(),
                code,
                3,
                0,
                keyboard_type as u32,
                1,
                &mut dead_keys,
                text.len(),
                &mut actual,
                text.as_mut_ptr(),
            )
        };
        if status != 0 || actual == 0 {
            return None;
        }
        char::decode_utf16(text[..actual].iter().copied()).next()?.ok().filter(|c| !c.is_control())
    })
}

/// What a scan code types in the system's keyboard layout, without modifiers: `XKB_DEFAULT_LAYOUT`
/// when set, else the layout of the system's keyboard setting (`configured_layout`), compiled by
/// xkbcommon (loaded at run time, as winit loads it). shortcut: a desktop's own per-user layout
/// (GNOME's input sources, KDE's) and a layout switched to while running are not seen; reading the
/// keymap winit gets from the compositor would need winit to hand it out.
#[cfg(all(unix, not(target_os = "macos")))]
fn system() -> Option<impl Fn(u32) -> Option<char>> {
    use std::ffi::CString;
    use xkbcommon_dl::{xkb_context_flags, xkb_keymap_compile_flags, xkb_rule_names, xkbcommon_option};
    let xkb = xkbcommon_option()?;
    let (layout, variant) = if std::env::var_os("XKB_DEFAULT_LAYOUT").is_some() {
        (None, None)
    } else {
        let (layout, variant) = ["/etc/default/keyboard", "/etc/vconsole.conf", "/etc/X11/xorg.conf.d/00-keyboard.conf"]
            .iter()
            .find_map(|file| configured_layout(&std::fs::read_to_string(file).ok()?))?;
        // the US board as drawn; xkbcommon would give a US layout the ISO key too ("<"), which an ANSI board does not have
        if layout == "us" && variant.is_empty() {
            return None;
        }
        (Some(CString::new(layout).ok()?), Some(CString::new(variant).ok()?))
    };
    let pointer = |name: &Option<CString>| name.as_ref().map_or(std::ptr::null(), |name| name.as_ptr());
    // left null, a name comes from XKB_DEFAULT_* or xkbcommon's own default
    let names = xkb_rule_names {
        rules: std::ptr::null(),
        model: std::ptr::null(),
        layout: pointer(&layout),
        variant: pointer(&variant),
        options: std::ptr::null(),
    };
    // a dead key types nothing by itself: its spacing character, as macOS and Windows show it
    let dead = |sym: u32| match sym {
        0xfe50 => Some('`'),
        0xfe51 => Some('´'),
        0xfe52 => Some('^'),
        0xfe53 => Some('~'),
        0xfe57 => Some('¨'),
        0xfe58 => Some('°'),
        0xfe5b => Some('¸'),
        _ => None,
    };
    // SAFETY: the names' strings live until the keymap is made; each object is checked for null
    // and released once, after the characters are read
    let typed: Vec<(u32, char)> = unsafe {
        let context = (xkb.xkb_context_new)(xkb_context_flags::XKB_CONTEXT_NO_FLAGS);
        if context.is_null() {
            return None;
        }
        let keymap = (xkb.xkb_keymap_new_from_names)(context, &names, xkb_keymap_compile_flags::XKB_KEYMAP_COMPILE_NO_FLAGS);
        (xkb.xkb_context_unref)(context);
        if keymap.is_null() {
            return None;
        }
        let state = (xkb.xkb_state_new)(keymap);
        (xkb.xkb_keymap_unref)(keymap);
        if state.is_null() {
            return None;
        }
        let typed = SCAN_CODES
            .iter()
            .map(|(_, scan)| *scan)
            .chain([ISO_KEY])
            .filter_map(|scan| {
                // xkb's key codes are evdev's plus 8, and evdev's are the scan codes for these keys
                let sym = (xkb.xkb_state_key_get_one_sym)(state, scan + 8);
                let c = dead(sym).or_else(|| char::from_u32((xkb.xkb_keysym_to_utf32)(sym)))?;
                (c != '\0' && !c.is_control()).then_some((scan, c))
            })
            .collect();
        (xkb.xkb_state_unref)(state);
        typed
    };
    Some(move |scan: u32| typed.iter().find(|(at, _)| *at == scan).map(|(_, c)| *c))
}

/// The first layout and its variant in a system keyboard setting: `/etc/default/keyboard` and
/// `/etc/vconsole.conf` (`XKBLAYOUT="de,us"`) or an X11 config (`Option "XkbLayout" "de"`).
#[cfg_attr(any(windows, target_os = "macos"), allow(dead_code))]
fn configured_layout(text: &str) -> Option<(String, String)> {
    let value = |shell: &str, x11: &str| {
        text.lines().map(str::trim).find_map(|line| {
            let rest = line
                .strip_prefix(shell)
                .and_then(|rest| rest.strip_prefix('='))
                .or_else(|| line.strip_prefix("Option")?.trim_start().strip_prefix(&format!("\"{x11}\"")))?;
            Some(rest.trim().trim_matches(['"', '\'']).split(',').next()?.trim().to_string())
        })
    };
    let layout = value("XKBLAYOUT", "XkbLayout").filter(|layout| !layout.is_empty())?;
    Some((layout, value("XKBVARIANT", "XkbVariant").unwrap_or_default()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_linux_layout_is_read_from_the_systems_setting() {
        let debian = "XKBMODEL=\"pc105\"\nXKBLAYOUT=\"de,us\"\nXKBVARIANT=\"nodeadkeys,\"\nXKBOPTIONS=\"\"\n";
        assert_eq!(configured_layout(debian), Some(("de".into(), "nodeadkeys".into())));
        let x11 = "Section \"InputClass\"\n        Identifier \"system-keyboard\"\n        Option \"XkbLayout\" \"fr\"\nEndSection\n";
        assert_eq!(configured_layout(x11), Some(("fr".into(), String::new())));
        assert_eq!(configured_layout("KEYMAP=de\n"), None);
    }

    /// A German layout as Windows reports it, by scan code.
    fn german(at: u32) -> Option<char> {
        let us = SCAN_CODES.iter().find(|(_, code)| *code == at).map(|(place, _)| *place);
        Some(match (at, us) {
            (0x0C, _) => 'ß',
            (0x0D, _) => '´',
            (0x15, _) => 'z',
            (0x1A, _) => 'ü',
            (0x1B, _) => '+',
            (0x27, _) => 'ö',
            (0x28, _) => 'ä',
            (0x2B, _) => '#',
            (0x2C, _) => 'y',
            (0x35, _) => '-',
            (ISO_KEY, _) => '<',
            (_, Some(place)) if place.len() == 1 => place.to_lowercase().chars().next()?,
            (0x33, _) => ',',
            (0x34, _) => '.',
            _ => return None,
        })
    }

    fn us(at: u32) -> Option<char> {
        let place = SCAN_CODES.iter().find(|(_, code)| *code == at).map(|(place, _)| *place);
        Some(match place {
            Some(place) if place.len() == 1 => place.to_lowercase().chars().next()?,
            Some("Minus") => '-',
            Some("Equals") => '=',
            Some("OpenBracket") => '[',
            Some("CloseBracket") => ']',
            Some("Semicolon") => ';',
            Some("Quote") => '\'',
            Some("Backslash") => '\\',
            Some("Comma") => ',',
            Some("Period") => '.',
            Some("Slash") => '/',
            _ if at == ISO_KEY => '\\',
            _ => return None,
        })
    }

    fn find<'a>(rows: &'a [Vec<Cap>], label: &str) -> Option<&'a Cap> {
        rows.iter().flatten().find(|cap| cap.0 == label)
    }

    #[test]
    fn a_german_layout_relabels_the_keys_and_names_them_as_egui_does() {
        let rows = relabel(&crate::keys::ROWS, german);
        // Y and Z swap: the cap says Z and its mappings are on Z, as egui names the key typed
        assert_eq!(rows[1][6], ("Z".into(), 1.0, "Z".into()));
        assert_eq!(rows[3].iter().find(|cap| cap.0 == "Y").map(|cap| cap.2.as_str()), Some("Y"));
        // characters egui has no name for keep the place's name, which egui falls back to
        assert_eq!(find(&rows, "Ü").map(|cap| cap.2.as_str()), Some("OpenBracket"));
        assert_eq!(find(&rows, "ß").map(|cap| cap.2.as_str()), Some("Minus"));
        assert_eq!(find(&rows, "+").map(|cap| cap.2.as_str()), Some("Plus"));
        assert_eq!(find(&rows, "-").map(|cap| cap.2.as_str()), Some("Minus"));
        // ISO: "<" by left Shift, "#" by Enter, Enter's top ends the letter row above
        assert_eq!(rows[3][1], ("<".into(), 1.1, ISO_PLACE.into()));
        let home = &rows[2];
        assert_eq!((home[home.len() - 2].0.as_str(), home[home.len() - 1].2.as_str()), ("#", "Enter"));
        assert_eq!(rows[1].last().map(|cap| cap.2.as_str()), Some("Enter"));
        // every row keeps its width, so the keys line up
        let units = |row: &Vec<Cap>| row.iter().map(|cap| cap.1).sum::<f32>();
        for row in &rows[..4] {
            assert!((units(row) - units(&rows[0])).abs() < 0.01, "{row:?}");
        }
    }

    #[test]
    fn a_us_layout_draws_the_us_board() {
        let rows = relabel(&crate::keys::ROWS, us);
        for (row, us_row) in rows.iter().zip(crate::keys::ROWS) {
            let names: Vec<&str> = row.iter().map(|cap| cap.2.as_str()).collect();
            let us_names: Vec<&str> = us_row.iter().map(|cap| cap.2).collect();
            assert_eq!(names, us_names);
        }
        assert_eq!(find(&rows, "[").map(|cap| cap.2.as_str()), Some("OpenBracket"));
    }
}
