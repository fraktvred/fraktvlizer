//! What "back to default" means for each row of This computer: a row's dot when it differs from
//! `Settings::default()`, its right-click Back to default, and a page's Reset. A row not listed has
//! no default to go back to: devices (audio input, GPU, MIDI, camera), files and folders (ffmpeg,
//! Capture's folder, the last setup and mappings; Import keeps the same ones, `carry.rs`) and
//! Jam's taste, which has Forget.
use super::Category;
use crate::files::Settings;

/// Puts one setting of `from` into `to`.
type Reset = fn(&mut Settings, &Settings);

/// A row by its Info name, with its category and how it goes back. A new row with a default gets a line here.
const DEFAULTS: &[(Category, &str, Reset)] = &[
    (Category::General, "set-start", |to, from| to.open_last = from.open_last),
    (Category::General, "set-quit", |to, from| to.ask_before_quit = from.ask_before_quit),
    (Category::General, "set-autosave", |to, from| to.autosave = from.autosave),
    (Category::General, "set-autosave-keep", |to, from| to.autosaves_kept = from.autosaves_kept),
    (Category::General, "set-undo", |to, from| to.undo_steps = from.undo_steps),
    (Category::General, "set-effect-changes", |to, from| to.effect_transition = from.effect_transition),
    (Category::General, "set-master-layer", |to, from| to.master_layer = from.master_layer),
    (Category::Interface, "set-scale", |to, from| to.zoom = from.zoom),
    (Category::Interface, "set-slow", |to, from| to.slow_previews = from.slow_previews),
    (Category::Interface, "set-preview-rate", |to, from| to.preview_rate = from.preview_rate),
    (Category::Interface, "set-thumbnails", |to, from| to.thumbnails = from.thumbnails),
    (Category::Interface, "set-thumbnails-3d", |to, from| to.thumbnails_3d = from.thumbnails_3d),
    (Category::Interface, "set-info-view", |to, from| to.info_view = from.info_view),
    (Category::Interface, "set-hover-help", |to, from| to.hover_help = from.hover_help),
    (Category::Interface, "set-dim", |to, from| to.brightness = from.brightness),
    (Category::Theme, "set-accent", |to, from| to.accent.clone_from(&from.accent)),
    (Category::Output, "set-dark-start", |to, from| to.dark_at_start = from.dark_at_start),
    (Category::Output, "set-screens-start", |to, from| to.screens_nowhere_at_start = from.screens_nowhere_at_start),
    (Category::Output, "set-heavy", |to, from| to.heavy_at_half = from.heavy_at_half),
    (Category::Output, "set-lower", |to, from| to.lower_over_budget = from.lower_over_budget),
    (Category::Output, "set-jam-fits", |to, from| to.jam_fits = from.jam_fits),
    (Category::Output, "set-hdr", |to, from| to.hdr_output = from.hdr_output),
    (Category::Output, "set-cursor", |to, from| to.hide_cursor = from.hide_cursor),
    (Category::Output, "set-vsync", |to, from| to.sync_display = from.sync_display),
    (Category::AudioTempo, "set-bands", |to, from| to.crossovers = from.crossovers),
    (Category::AudioTempo, "set-bar", |to, from| to.beats_per_bar = from.beats_per_bar),
    (Category::AudioTempo, "set-tap", |to, from| to.tap_window = from.tap_window),
    (Category::AudioTempo, "set-auto-range", |to, from| {
        (to.auto_tempo.min, to.auto_tempo.max) = (from.auto_tempo.min, from.auto_tempo.max)
    }),
    (Category::AudioTempo, "set-auto-window", |to, from| to.auto_tempo.window = from.auto_tempo.window),
    (Category::AudioTempo, "set-auto-whole", |to, from| to.auto_tempo.whole = from.auto_tempo.whole),
    (Category::AudioTempo, "set-auto-phase", |to, from| to.auto_tempo.phase = from.auto_tempo.phase),
    (Category::AudioTempo, "set-auto-offset", |to, from| to.auto_tempo.offset = from.auto_tempo.offset),
    (Category::Inputs, "set-pickup", |to, from| to.pickup = from.pickup),
    (Category::Inputs, "set-osc", |to, from| to.osc_port = from.osc_port),
    (Category::Inputs, "set-osc-from", |to, from| to.osc_local = from.osc_local),
    (Category::Inputs, "set-camera-size", |to, from| to.camera_height = from.camera_height),
    (Category::Kinect, "set-people-start", |to, from| to.people_at_start = from.people_at_start),
    (Category::Phone, "set-phone", |to, from| to.phone = from.phone),
    (Category::Autopilot, "set-auto-heat", |to, from| to.autopilot.heat_from_music = from.autopilot.heat_from_music),
    (Category::Autopilot, "set-auto-colour", |to, from| to.autopilot.colour_from_music = from.autopilot.colour_from_music),
    (Category::Autopilot, "set-auto-light", |to, from| to.autopilot.light_from_music = from.autopilot.light_from_music),
    (Category::Autopilot, "set-auto-time", |to, from| to.autopilot.time_from_music = from.autopilot.time_from_music),
    (Category::Autopilot, "set-auto-catch", |to, from| to.autopilot.catch_drops = from.autopilot.catch_drops),
    (Category::Autopilot, "set-auto-strobe", |to, from| to.autopilot.strobe_drops = from.autopilot.strobe_drops),
    (Category::Autopilot, "set-auto-every-jam", |to, from| {
        (to.autopilot.every_jam, to.autopilot.seconds_jam) = (from.autopilot.every_jam, from.autopilot.seconds_jam)
    }),
    (Category::Autopilot, "set-auto-every-classic", |to, from| {
        (to.autopilot.every_classic, to.autopilot.seconds_classic) = (from.autopilot.every_classic, from.autopilot.seconds_classic)
    }),
    (Category::Autopilot, "set-auto-order", |to, from| to.autopilot.order = from.autopilot.order),
    // a quality is an index into its format's list, so the two go back together
    (Category::Capture, "set-cap-format", |to, from| (to.capture.format, to.capture.quality) = (from.capture.format, from.capture.quality)),
    (Category::Capture, "set-cap-quality", |to, from| to.capture.quality = from.capture.quality),
    (Category::Capture, "set-cap-fps", |to, from| to.capture.fps = from.capture.fps),
    (Category::Capture, "set-cap-sound", |to, from| to.capture.sound = from.capture.sound),
    (Category::Capture, "set-cap-buffer", |to, from| to.capture.buffer = from.capture.buffer),
    (Category::Capture, "set-cap-gif", |to, from| (to.capture.gif, to.capture.gif_only) = (from.capture.gif, from.capture.gif_only)),
    (Category::Capture, "set-cap-gif-size", |to, from| to.capture.gif_size = from.capture.gif_size),
    (Category::Capture, "set-cap-loop", |to, from| {
        (to.capture.looped, to.capture.loop_only) = (from.capture.looped, from.capture.loop_only)
    }),
    (Category::Capture, "set-cap-loop-smooth", |to, from| to.capture.loop_smooth = from.capture.loop_smooth),
    (Category::Capture, "set-cap-stills", |to, from| to.capture.stills_whole = from.capture.stills_whole),
    (Category::Capture, "set-cap-still-scale", |to, from| to.capture.still_scale = from.capture.still_scale),
    (Category::Agent, "set-model", |to, from| to.model = from.model.clone()),
    (Category::Agent, "set-look-check", |to, from| to.look_check = from.look_check),
    (Category::Agent, "set-agent-sees", |to, from| to.send_picture = from.send_picture),
];

/// The rows of `category` whose setting differs from its default, by Info name.
pub fn changed(category: Category, prefs: &Settings) -> Vec<&'static str> {
    let default = Settings::default();
    DEFAULTS
        .iter()
        .filter(|(of, _, reset)| {
            let mut back = prefs.clone();
            reset(&mut back, &default);
            *of == category && back != *prefs
        })
        .map(|(_, hint, _)| *hint)
        .collect()
}

/// Puts the setting of the row named `hint` back to its default.
pub fn reset(prefs: &mut Settings, hint: &str) {
    let default = Settings::default();
    for (_, _, reset) in DEFAULTS.iter().filter(|(_, of, _)| *of == hint) {
        reset(prefs, &default);
    }
}

/// Puts every setting of `category` that has a default back to it.
pub fn reset_page(prefs: &mut Settings, category: Category) {
    for hint in changed(category, prefs) {
        reset(prefs, hint);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every row named has a help text (an unknown one panics) and is named once.
    #[test]
    fn every_default_is_a_known_row() {
        let mut hints: Vec<&str> = DEFAULTS
            .iter()
            .map(|(category, hint, _)| {
                assert!(!category.is_show(), "{hint}: the show's settings are not this computer's");
                crate::info::text(hint);
                *hint
            })
            .collect();
        hints.sort();
        let all = hints.len();
        hints.dedup();
        assert_eq!(hints.len(), all, "a row named twice");
    }

    /// A page's reset puts its own settings back and leaves the devices and other pages alone.
    #[test]
    fn a_page_resets_only_its_own_settings() {
        let mut prefs = Settings {
            autosave: 300,
            open_last: false,
            zoom: 1.25,
            audio_input: Some("Interface".into()),
            last_setup: Some("venue.json".into()),
            ..Settings::default()
        };
        assert_eq!(changed(Category::General, &prefs), ["set-start", "set-autosave"]);
        reset_page(&mut prefs, Category::General);
        assert!(changed(Category::General, &prefs).is_empty());
        assert_eq!(prefs.zoom, 1.25, "another page's");
        assert_eq!((prefs.audio_input.as_deref(), prefs.last_setup.as_deref()), (Some("Interface"), Some("venue.json".as_ref())));
        reset(&mut prefs, "set-scale");
        assert_eq!(prefs, Settings { audio_input: Some("Interface".into()), last_setup: Some("venue.json".into()), ..Settings::default() });
    }
}
