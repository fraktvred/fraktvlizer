//! The app as a whole: closing, autosave, settings, the Agent pane, which previews it asks for, narrow windows.

use super::*;

/// Closing the control window asks while there are unsaved changes, and always with File › Ask
/// before quitting on; it quits only on a yes. Off and saved, a close goes straight through.
#[test]
fn closing_the_control_window_asks_first() {
    let mut harness = whole_app(crate::Workspace::Perform);
    harness.state_mut().prefs.ask_before_quit = false;
    let close = |harness: &mut Harness<crate::App>| {
        harness.input_mut().viewports.get_mut(&egui::ViewportId::ROOT).unwrap().events.push(egui::ViewportEvent::Close);
        harness.run_steps(2);
    };
    close(&mut harness);
    assert!(harness.state().asking.is_none(), "saved and the setting off: no question");
    harness.state_mut().edits.dirty = true;
    close(&mut harness);
    assert!(harness.state().asking == Some(crate::files::Ask::Quit) && !harness.state().quitting);
    harness.get_by_label("Cancel").click();
    harness.run_steps(2);
    assert!(harness.state().asking.is_none() && !harness.state().quitting);
    (harness.state_mut().edits.dirty, harness.state_mut().prefs.ask_before_quit) = (false, true);
    close(&mut harness);
    harness.get_by_label("Quit").click();
    harness.run_steps(2);
    assert!(harness.state().quitting);
}

/// `FRAKTVLIZER_SHOT=<file>.png`: the unsaved-changes question over Perform, the window dimmed but
/// for the Program and Preview monitors.
#[test]
#[ignore]
fn render_a_modal_over_perform() {
    let Ok(file) = std::env::var("FRAKTVLIZER_SHOT") else { return };
    let mut harness = whole_app(crate::Workspace::Perform);
    harness.set_size(Vec2::new(1440.0, 900.0));
    harness.run_steps(3);
    (harness.state_mut().edits.dirty, harness.state_mut().asking) = (true, Some(crate::files::Ask::Quit));
    harness.run_steps(4);
    harness.render().expect("a GPU to render with").save(file).unwrap();
}

/// Closing during a take ends it and says in the status bar that the app quits once it is written.
#[test]
fn closing_while_recording_finishes_the_take_first() {
    let mut harness = whole_app(crate::Workspace::Perform);
    harness.state_mut().prefs.ask_before_quit = false;
    // no output in tests, so no frame comes and no file is made
    harness.state_mut().record(Some(15));
    harness.input_mut().viewports.get_mut(&egui::ViewportId::ROOT).unwrap().events.push(egui::ViewportEvent::Close);
    harness.run_steps(2);
    assert!(harness.state().quitting);
    assert!(harness.state().status().is_ok_and(|said| said.starts_with("Finishing the recording")), "{:?}", harness.state().status());
    // the recorder thread asks ffmpeg for its encoders first: over 2 s while the whole suite ran (2026-11-24), so a
    // deadline far past its time on an idle machine (well under a second)
    let waited = std::time::Instant::now();
    while harness.state().capture.recorder.busy() {
        assert!(waited.elapsed() < std::time::Duration::from_secs(20), "the take was never stopped");
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
}

/// An autosave as the frame hands it over, waited for: the writer's thread writes it, and its
/// failure is told as the next frame tells it.
fn autosave(app: &mut crate::App, show: &engine::Show) {
    app.autosave_now(std::sync::Arc::new(show.clone()));
    app.writer.flush();
    app.tell_failed_writes();
}

/// Autosaves kept: older ones move back a place, the count is held, Recover can take an older
/// one, and Save forgets them all, one handed over just before it too.
#[test]
fn older_autosaves_are_kept_and_can_be_recovered() {
    let dir = std::env::temp_dir().join(format!("fraktvlizer-autosaves-kept-test-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let mut app = crate::test_app(crate::Workspace::Perform);
    (app.settings, app.path, app.setup_path, app.prefs.autosaves_kept) =
        (Some(dir.clone()), dir.join("kept.json"), dir.join("output.json"), 2);
    let mut show = engine::Show::demo();
    for name in ["First", "Second", "Third"] {
        show.layers[0].name = name.into();
        (app.edits.dirty, app.autosaved_at) = (true, f64::NEG_INFINITY);
        autosave(&mut app, &show);
    }
    assert_eq!(app.autosave_files().len(), 2, "two kept");
    assert!(app.autosave_note().is_some(), "the status bar says when");
    // an unchanged show, still dirty, is not written again, so the older one stays different
    app.autosaved_at = f64::NEG_INFINITY;
    autosave(&mut app, &show);
    let kept = app.autosave_files();
    let at = |back: usize| std::fs::read_to_string(&kept[back]).unwrap();
    assert!(at(0).contains("\"Third\"") && at(1).contains("\"Second\""), "nothing rotated");
    // a write that fails (a folder where it writes aside) moves none of the kept ones
    let aside = kept[0].with_extension("next.json");
    std::fs::create_dir_all(&aside).unwrap();
    show.layers[0].name = "Fourth".into();
    app.autosaved_at = f64::NEG_INFINITY;
    autosave(&mut app, &show);
    assert!(app.status().is_err_and(|said| said.starts_with("Autosave failed")), "{:?}", app.status());
    assert!(at(0).contains("\"Third\"") && at(1).contains("\"Second\""), "the newest is still Recover's");
    std::fs::remove_dir(&aside).unwrap();
    show.layers[0].name = "Third".into();
    app.answer(crate::files::Ask::Recover(1), &mut show);
    assert_eq!(show.layers[0].name, "Second", "the one before the newest");
    app.no_file = false;
    let setup = output::Setup::default();
    app.save_show(&show, &setup);
    assert!(app.autosave_files().is_empty(), "Save forgets them");
    assert!(app.autosave_note().is_none());
    // a copy handed over right before a Save, written or still waiting then, is gone after it
    for name in ["Fifth", "Sixth", "Seventh"] {
        show.layers[0].name = name.into();
        (app.edits.dirty, app.autosaved_at) = (true, f64::NEG_INFINITY);
        app.autosave_now(std::sync::Arc::new(show.clone()));
        app.save_show(&show, &setup);
        app.writer.flush();
        assert!(app.autosave_files().is_empty(), "an autosave written after Save brought back {name}");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn an_autosave_is_written_while_dirty_and_can_be_recovered() {
    let dir = std::env::temp_dir().join(format!("fraktvlizer-settings-test-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let mut app = crate::test_app(crate::Workspace::Perform);
    app.settings = Some(dir.clone());
    let mut show = engine::Show::demo();
    show.layers[0].name = "Changed".into();
    app.edits.dirty = true;
    app.autosaved_at = f64::NEG_INFINITY;
    autosave(&mut app, &show);
    let autosaves =
        || std::fs::read_dir(&dir).unwrap().flatten().filter(|entry| entry.file_name().to_string_lossy().starts_with("autosave-")).count();
    assert_eq!(autosaves(), 1);
    // another show has its own autosave file: working on it neither sees nor overwrites this one
    let mut other = crate::test_app(crate::Workspace::Perform);
    (other.settings, other.path, other.edits.dirty, other.autosaved_at) =
        (Some(dir.clone()), "unused-other.json".into(), true, f64::NEG_INFINITY);
    other.load_settings(&engine::Show::demo());
    assert!(!other.recoverable);
    autosave(&mut other, &engine::Show::demo());
    assert_eq!(autosaves(), 2);
    let mut fresh = crate::test_app(crate::Workspace::Perform);
    fresh.settings = Some(dir.clone());
    let mut opened = engine::Show::demo();
    fresh.load_settings(&opened);
    assert!(fresh.recoverable, "the autosave differs from the show just opened");
    fresh.answer(crate::files::Ask::Recover(0), &mut opened);
    assert_eq!(opened.layers[0].name, "Changed");
    fresh.save_show(&opened, &output::Setup::default()); // saving forgets the autosave
    assert_eq!(autosaves(), 1, "the other show's stays");
    let _ = std::fs::remove_file("unused.json");
    let _ = std::fs::remove_file("unused-output.json");
}

/// Settings › Thumbnails Still asks for the deck's thumbnails as stills, none moving.
#[test]
fn still_thumbnails_ask_for_no_moving_ones() {
    let mut harness = whole_app(crate::Workspace::Perform);
    harness.state_mut().prefs.thumbnails = crate::files::Thumbnails::Still;
    harness.run_steps(2);
    let asked = harness.state().preview.lock().unwrap().wanted.clone();
    assert!(asked.slots.is_empty() && !asked.stills.is_empty(), "{:?} {:?}", asked.slots, asked.stills);
}

/// The UI asks the render thread only for the previews it shows: in Perform the program monitor
/// and the thumbnails of the clips on screen (every demo clip with a picture), in Output the
/// program for its canvases and no thumbnails, in Control nothing. A request carries its time,
/// so one the UI stops renewing goes stale.
#[test]
fn the_ui_asks_only_for_the_previews_it_shows() {
    let wanted = |harness: &Harness<crate::App>| harness.state().preview.lock().unwrap().wanted.clone();
    let mut harness = whole_app(crate::Workspace::Perform);
    // Live, so every thumbnail on screen is asked for as moving (the default is On hover)
    harness.state_mut().prefs.thumbnails = crate::files::Thumbnails::Live;
    harness.run_steps(2);
    let asked = wanted(&harness);
    let mut slots = asked.slots.clone();
    slots.sort();
    slots.dedup();
    let clips: Vec<(usize, usize)> = show(&harness)
        .layers
        .iter()
        .enumerate()
        .flat_map(|(layer, l)| l.clips.iter().enumerate().filter(|(_, clip)| clip.is_some()).map(move |(column, _)| (layer, column)))
        .collect();
    assert!(asked.program && asked.at.is_some());
    assert_eq!(slots, clips, "every clip of the demo deck is on screen and has a picture");
    harness.state_mut().workspace = crate::Workspace::Output;
    harness.run_steps(2);
    let asked = wanted(&harness);
    assert!(asked.program && asked.slots.is_empty() && asked.patch.is_none() && asked.nodes.is_empty());
    harness.state_mut().workspace = crate::Workspace::Control;
    harness.run_steps(2);
    let asked = wanted(&harness);
    assert!(!asked.program && asked.slots.is_empty());
    // a deck switch renumbers the slots: the epoch moves on, so pictures drawn before are dropped
    let epoch = asked.epoch;
    harness.state_mut().forget_pictures();
    harness.run_steps(1);
    assert_eq!(wanted(&harness).epoch, epoch + 1);
}

#[test]
fn patch_nodes_in_view_ask_for_their_pictures() {
    let mut harness = whole_app(crate::Workspace::Patch);
    harness.run_steps(3);
    let asked = harness.state().preview.lock().unwrap().wanted.nodes.clone();
    let shown = patch(&harness);
    assert_eq!(asked.len(), shown.nodes.len(), "both nodes of the demo patch are in view");
    for (id, alone) in &asked {
        let output = alone.nodes.iter().find(|node| node.kind == engine::OUTPUT).unwrap().id;
        assert!(*id == output || alone.wires.iter().any(|wire| wire.from == *id && wire.to == output), "node {id} drawn into the output");
    }
    harness.state_mut().workspace = crate::Workspace::Perform;
    harness.run_steps(2);
    assert!(harness.state().preview.lock().unwrap().wanted.nodes.is_empty());
}

#[test]
fn a_hovered_generator_asks_for_its_picture() {
    let mut harness = whole_app(crate::Workspace::Perform);
    harness.run_steps(2);
    harness.get_by_label("Solid").hover();
    harness.run_steps(2);
    let index = engine::GENERATORS.iter().position(|def| def.name == "Solid");
    assert_eq!(harness.state().preview.lock().unwrap().wanted.source, index);
}

/// Not a check: Capture with HAP picked, to the PNG named by FRAKTVLIZER_SHOT; with an ffmpeg that
/// cannot write HAP (Homebrew's) it shows the warning under Format.
#[test]
#[ignore]
fn render_capture_with_hap() {
    let Ok(path) = std::env::var("FRAKTVLIZER_SHOT") else { return };
    let mut harness = whole_app(crate::Workspace::Capture);
    harness.state_mut().prefs.capture.format = crate::capture::Format::Hap;
    // the recorder thread asks ffmpeg for its encoders as it starts
    std::thread::sleep(std::time::Duration::from_secs(1));
    harness.run_steps(4);
    harness.render().expect("a GPU to render with").save(path).unwrap();
}

/// S switches the strobe on and off from any workspace but Output (whose snap S is) as no edit, and
/// the top bar's STROBE chip turns it off; favourites lose the Strobe in their looks once, as read.
#[test]
fn s_switches_the_strobe_and_favourites_lose_theirs() {
    let mut harness = whole_app(crate::Workspace::Perform);
    let undo = harness.state().edits.history.depth();
    harness.key_press(Key::S);
    harness.run_steps(2);
    assert!(show(&harness).master.strobe);
    assert_eq!(harness.state().edits.history.depth(), undo, "the strobe is no undo step");
    // the top bar's, above the Composition panel's button of the same words
    let chip = harness.get_all_by_label("STROBE").min_by(|a, b| a.rect().top().total_cmp(&b.rect().top())).unwrap();
    chip.click();
    harness.run_steps(2);
    assert!(!show(&harness).master.strobe, "the chip turns it off");
    let strobed = engine::Clip { effects: vec![engine::Effect::new("Strobe").unwrap()], ..engine::Clip::new("Tunnel") };
    let app = harness.state_mut();
    crate::favourites::toggle(&mut app.favourites, &strobed, "Jam", "", None);
    app.favourites_without_strobe();
    assert!(app.favourites.iter().all(|favourite| favourite.clip.effects.is_empty()));
}

/// Perform with the strobe on, at 1440, 720 and 480 wide: `perform-<width>.png` in the folder
/// `FRAKTVLIZER_SHOT` names, to check the Composition panel's Strobe row by eye.
#[test]
#[ignore]
fn render_perform_with_the_strobe_on() {
    let Ok(dir) = std::env::var("FRAKTVLIZER_SHOT") else { return };
    for (width, height) in [(1440.0, 900.0), (720.0, 900.0), (480.0, 400.0)] {
        let mut harness = whole_app(crate::Workspace::Perform);
        harness.set_size(Vec2::new(width, height));
        edit_show(&mut harness, |show| show.master.strobe = true);
        harness.run_steps(4);
        harness.render().expect("a GPU to render with").save(format!("{dir}/perform-{width}.png")).unwrap();
    }
}

/// The top bar with Blackout off and on (the orange chip and the line under the whole bar), at
/// 1440, 1000 (`NARROW`) and 720, to compare with the TopBar board.
#[test]
#[ignore]
fn render_the_top_bar_with_blackout_off_and_on() {
    let Ok(dir) = std::env::var("FRAKTVLIZER_SHOT") else { return };
    for width in [1440.0, 1000.0, 720.0] {
        let mut harness = whole_app(crate::Workspace::Perform);
        harness.set_size(Vec2::new(width, 900.0));
        harness.run_steps(4);
        harness.render().expect("a GPU to render with").save(format!("{dir}/top-bar-{width}.png")).unwrap();
        edit_show(&mut harness, |show| show.master.blackout = true);
        harness.run_steps(4);
        harness.render().expect("a GPU to render with").save(format!("{dir}/top-bar-blackout-{width}.png")).unwrap();
    }
}

/// Each workspace with a toolbar at 720, 1000 (`NARROW`), 1100 (the middle at `MIDDLE_MIN`) and 1440,
/// to see which controls leave the toolbars first.
#[test]
#[ignore]
fn render_the_toolbars_where_they_narrow() {
    let Ok(dir) = std::env::var("FRAKTVLIZER_SHOT") else { return };
    use crate::Workspace::*;
    let workspaces = [("output", Output), ("lights", Lights), ("capture", Capture), ("control", Control), ("3d", ThreeD), ("patch", Patch)];
    for (name, workspace) in workspaces {
        for width in [720.0, 1000.0, 1100.0, 1440.0] {
            let mut harness = whole_app(workspace);
            harness.set_size(Vec2::new(width, 800.0));
            harness.run_steps(4);
            harness.render().expect("a GPU to render with").save(format!("{dir}/{name}-{width}.png")).unwrap();
        }
    }
}

/// File › Settings… (⌘,): a category per view, This computer's settings apply at once, This
/// show's go into the show, Reset page puts one page of this computer's back, a search finds settings by what
/// they do and opens their category, Esc clears the search and then closes.
#[test]
fn a_theme_tile_recolours_the_window_at_once_and_reset_brings_violet_back() {
    use crate::settings::Category;
    let mut harness = whole_app(crate::Workspace::Perform);
    harness.state_mut().settings_open = true;
    harness.state_mut().settings_category = Category::Theme;
    harness.run_steps(8);
    harness.get_by_label("Cyan").click();
    harness.run_steps(2);
    assert_eq!(harness.state().prefs.accent, "Cyan");
    assert_eq!(style::focus(), style::ACCENTS[2].focus, "the accent applies at once");
    assert_eq!(harness.ctx.style_of(egui::Theme::Dark).visuals.selection.bg_fill, style::ACCENTS[2].on, "egui's own colours follow");
    harness.get_by_label("Reset page").click();
    harness.run_steps(2);
    harness.get_by_label("Sure? Reset 1").click();
    harness.run_steps(2);
    assert_eq!((harness.state().prefs.accent.as_str(), style::accent().name), ("Violet", "Violet"));
}

/// Settings › Theme over Perform in every accent (`theme-<name>.png` in `FRAKTVLIZER_SHOT`), for judging the pairs.
#[test]
#[ignore]
fn render_the_theme_page_in_every_accent() {
    let Ok(dir) = std::env::var("FRAKTVLIZER_SHOT") else { return };
    let mut harness = whole_app(crate::Workspace::Perform);
    harness.state_mut().settings_open = true;
    harness.state_mut().settings_category = crate::settings::Category::Theme;
    harness.run_steps(8);
    for accent in style::ACCENTS {
        // the Accent row's value says the picked name too
        harness.get_by_role_and_label(egui::accesskit::Role::Button, accent.name).click();
        harness.run_steps(3);
        let path = std::path::Path::new(&dir).join(format!("theme-{}.png", accent.name.to_lowercase()));
        harness.render().expect("a GPU to render with").save(path).unwrap();
    }
}

#[test]
fn the_settings_window_changes_this_computer_and_this_show() {
    use crate::settings::Category;
    let mut harness = whole_app(crate::Workspace::Perform);
    harness.key_press_modifiers(Modifiers::COMMAND, Key::Comma);
    harness.run_steps(8);
    assert!(harness.state().settings_open);
    for label in ["Last show", "5 min", "Interface", "125 %", "Slow"] {
        harness.get_by_label(label).click();
        harness.run_steps(2);
    }
    // "Agent" is in the top bar too
    harness.state_mut().settings_category = Category::Agent;
    harness.run_steps(2);
    harness.get_by_label("Opus").click();
    harness.run_steps(2);
    let prefs = harness.state().prefs.clone();
    assert!(prefs.open_last && prefs.slow_previews, "{prefs:?}");
    assert_eq!((prefs.autosave, prefs.zoom, prefs.model.as_str()), (300, 1.25, "opus"));
    assert_eq!(harness.ctx.zoom_factor(), 1.25, "the interface size applies at once");
    // a changed setting has a dot that puts it back, and a search for "changed" lists them
    harness.state_mut().settings_find = "changed".into();
    harness.run_steps(2);
    assert!(harness.query_by_label("Undo steps").is_none());
    harness.get_by_label("Autosave back to default").click();
    harness.run_steps(2);
    assert_eq!(harness.state().prefs.autosave, crate::files::Settings::default().autosave);
    assert!(harness.query_by_label("Autosave").is_none(), "no longer changed");
    harness.state_mut().settings_find.clear();
    harness.run_steps(2);
    harness.get_by_label("Interface").click();
    harness.run_steps(2);
    harness.get_by_label("Full rate").click();
    harness.run_steps(2);
    assert!(!harness.state().prefs.slow_previews);
    // Reset page asks with a second press and puts back this page's settings only
    harness.get_by_label("Reset page").click();
    harness.run_steps(2);
    assert_eq!(harness.state().prefs.zoom, 1.25, "not before the second press");
    harness.get_by_label("Sure? Reset 2").click();
    harness.run_steps(3);
    assert_eq!(harness.ctx.zoom_factor(), 1.0);
    assert!(harness.state().prefs.slow_previews);
    assert!(harness.state().prefs.open_last && harness.state().prefs.model == "opus", "other pages keep theirs");
    assert!(harness.query_by_label("Reset page").is_none(), "nothing left to reset here");
    // the show's own settings, and no Reset for them
    harness.get_by_label("Show").click();
    harness.run_steps(2);
    assert!(harness.query_by_label("Reset page").is_none());
    harness.get_by_label("120").click();
    harness.run_steps(2);
    harness.get_by_label("1920 × 1080, Full HD").click();
    harness.run_steps(2);
    harness.get_by_label("3840 × 2160").click();
    harness.run_steps(3);
    harness.get_by_label("Playback").click();
    harness.run_steps(2);
    harness.get_by_label("Fade").click();
    harness.run_steps(2);
    let changed = show(&harness);
    assert_eq!((changed.fps, changed.crossfader.curve, changed.width, changed.height), (120, engine::Crossfade::Fade, 3840, 2160));
    // a search lists what it finds across categories, changeable there, and opens a category
    harness.state_mut().settings_find = "whole bpm".into();
    harness.run_steps(2);
    assert!(harness.query_by_label("Interface size").is_none());
    // Whole BPM, the only setting found: one switch, named by its state
    let whole = harness.state().prefs.auto_tempo.whole;
    harness.get_by_label(if whole { "On" } else { "Off" }).click();
    harness.run_steps(2);
    assert_eq!(harness.state().prefs.auto_tempo.whole, !whole);
    harness.get_by_label("Open Audio & tempo").click();
    harness.run_steps(2);
    assert_eq!((harness.state().settings_category, harness.state().settings_find.as_str()), (Category::AudioTempo, ""));
    harness.state_mut().settings_find = "nothing like this".into();
    harness.run_steps(2);
    harness.key_press(Key::Escape);
    harness.run_steps(2);
    assert!(harness.state().settings_open && harness.state().settings_find.is_empty(), "Esc clears the search first");
    harness.key_press(Key::Escape);
    harness.run_steps(2);
    assert!(!harness.state().settings_open);
}

/// Settings with the Info View folded into the footer beside Done, a row pointed at
/// (`settings-card-top.png` in `FRAKTVLIZER_SHOT`), another category's (`settings-card-bottom.png`),
/// and the Benchmark, whose chart the footer leaves out (`settings-card-chart.png`).
#[test]
#[ignore]
fn render_the_settings_info_card() {
    let Ok(dir) = std::env::var("FRAKTVLIZER_SHOT") else { return };
    let mut harness = whole_app(crate::Workspace::Perform);
    harness.set_size(Vec2::new(1440.0, 900.0));
    harness.state_mut().settings_open = true;
    harness.state_mut().settings_category = crate::settings::Category::Output;
    harness.run_steps(4);
    let here = harness.state().computer();
    let costs = [("Mandelbox", 40.0), ("Oil paint", 12.0), ("Rings", 3.0), ("Plasma", 2.0)];
    harness.state_mut().benchmark.results = Some(crate::benchmark::Results {
        computer: here,
        size: (1920, 1080),
        date: "2026-11-24".into(),
        costs: costs.iter().map(|(name, ms)| (name.to_string(), *ms)).collect(),
    });
    use crate::settings::Category;
    for (name, category, label) in [
        ("top", Category::Output, "Draw smaller"),
        ("chart", Category::Output, "1 too heavy"),
        ("bottom", Category::AudioTempo, "Tempo and beats"),
    ] {
        harness.state_mut().settings_category = category;
        harness.run_steps(2);
        harness.get_by_label(label).hover();
        harness.run_steps(30);
        harness.render().expect("a GPU to render with").save(format!("{dir}/settings-card-{name}.png")).unwrap();
    }
}

/// The open Info View with a value's own text and its Reset default (moved by an envelope, the longest case),
/// and with a text tagged as changing the output and one as leaving it (`info-value.png`, `info-output.png`,
/// `info-stays.png` in `FRAKTVLIZER_SHOT`).
#[test]
#[ignore]
fn render_the_info_view_texts() {
    let Ok(dir) = std::env::var("FRAKTVLIZER_SHOT") else { return };
    let mut harness = whole_app(crate::Workspace::Perform);
    harness.set_size(Vec2::new(1440.0, 900.0));
    harness.state_mut().prefs.info_view = crate::files::InfoView::Open;
    let envelope = engine::Envelope { attack: 120, decay: 400, sustain: 60, release: 800, trigger: 0 };
    let moved = engine::Param {
        value: 0.3,
        modulation: Some(engine::Modulation {
            source: engine::Source::Envelope(envelope),
            amount: 0.5,
            shape: engine::Shape::Sine,
            beats: 1.0,
            gate: 0.0,
            ..Default::default()
        }),
    };
    let about = crate::params::about_value("Rings", 0, "");
    let value = crate::params::info("Count", &moved, (0.5, engine::Reading::Plain, about), false, &engine::Signals::default());
    for (name, info) in [("value", value), ("output", crate::info::text("column")), ("stays", crate::info::text("jamheat"))] {
        crate::info::set(&harness.ctx, info);
        harness.run_steps(2);
        harness.render().expect("a GPU to render with").save(format!("{dir}/info-{name}.png")).unwrap();
    }
}

/// Every category of the Settings window, and a search, lay out in a wide, a short and the
/// smallest window, with Done and the last category inside the window.
#[test]
fn every_settings_category_lays_out() {
    for (width, height) in [(1440.0, 900.0), (720.0, 900.0), (720.0, 500.0), (480.0, 400.0)] {
        let mut harness = whole_app(crate::Workspace::Perform);
        harness.set_size(Vec2::new(width, height));
        harness.state_mut().settings_open = true;
        let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, Vec2::new(width, height));
        for category in crate::settings::Category::ALL {
            harness.state_mut().settings_category = category;
            harness.run_steps(3);
            let done = harness.get_all_by_label("Done").collect::<Vec<_>>();
            assert!(done.len() == 1 && screen.contains_rect(done[0].rect()), "{category:?} at {width}×{height}");
        }
        // the last category can be reached: the list scrolls to it, or narrow, the picker opens on it
        let (first, last) = (crate::settings::Category::ALL[0], *crate::settings::Category::ALL.last().unwrap());
        harness.state_mut().settings_category = first;
        harness.run_steps(2);
        if width < 600.0 {
            harness.get_by_label(&format!("Category: {}", first.name())).click();
            harness.run_steps(2);
        }
        harness.get_by_label(last.name()).scroll_to_me();
        harness.run_steps(3);
        assert!(screen.contains_rect(harness.get_by_label(last.name()).rect()), "{last:?} at {width}×{height}");
        harness.get_by_label(last.name()).click();
        harness.run_steps(2);
        assert_eq!(harness.state().settings_category, last, "at {width}×{height}");
        for find in ["tempo", "zzz"] {
            harness.state_mut().settings_find = find.into();
            harness.run_steps(3);
        }
    }
}

/// The status bar's CPU and GPU charts in the Info View, written as cpu.png and gpu.png into the
/// folder FRAKTVLIZER_SHOT names: hover is the only way to see them, and a screenshot has none. A
/// layer drawn smaller over budget shows too, and its readout's text as smaller.png.
#[test]
#[ignore]
fn render_the_load_charts() {
    let Ok(dir) = std::env::var("FRAKTVLIZER_SHOT") else { return };
    // as `readout` pads them
    for (name, label) in [("cpu", " CPU 47%"), ("gpu", " GPU 2.2 ms"), ("smaller", " Drawn at 75 %")] {
        let mut harness = whole_app(crate::Workspace::Perform);
        {
            let state = harness.state_mut();
            let mut previews = state.preview.lock().unwrap();
            previews.gpu = output::GpuTimes {
                passes: vec![
                    ("Warp".into(), 0.67),
                    ("Tunnel".into(), 0.57),
                    ("Add onto composition".into(), 0.19),
                    ("Kaleido".into(), 0.12),
                    ("Mirror".into(), 0.08),
                ],
                frame: Some(2.24),
                mapping: vec![0.31],
                thumbnails: Some((0.80, 26)),
                lowered: vec![(0, 0.75)],
                ..Default::default()
            };
            drop(previews);
            state.cpu.percent = 47.0;
            state.cpu.main = 18.0;
            state.cpu.frame_rate = 47.0;
            for i in 0..60 {
                state.cpu.history.push_back(40.0 + 10.0 * (i as f32 * 0.3).sin());
                state.cpu.gpu_history.push_back(2.0 + 0.4 * (i as f32 * 0.2).cos());
            }
        }
        harness.run_steps(2);
        harness.get_by_label(label).hover();
        harness.run_steps(2);
        harness.render().expect("a GPU").save(format!("{dir}/{name}.png")).unwrap();
    }
}

/// The status bar keeps an error a later message replaced: "1 error" says so, and a click on the message lists the
/// session's messages, newest first, which counts the error as read. Two problems fold behind "+1 more". With
/// FRAKTVLIZER_SHOT (a folder) the bar and the open list are saved as status.png and status-list.png.
#[test]
fn an_error_a_later_message_replaced_is_listed() {
    let mut harness = whole_app(crate::Workspace::Perform);
    {
        let app = harness.state_mut();
        app.say(Err("The replay buffer stopped: disk full".into()));
        app.refuse("Pick a clip first: click it in the deck");
        // the frame copies them from the previews
        app.preview.lock().unwrap().gpu_problems = vec![("The GPU is slow".into(), false), ("The GPU was lost".into(), true)];
    }
    harness.run_steps(2);
    let shot = std::env::var("FRAKTVLIZER_SHOT").ok();
    if let Some(dir) = &shot {
        harness.render().expect("a GPU").save(format!("{dir}/status.png")).unwrap();
    }
    harness.get_by_label("The GPU was lost");
    harness.get_by_label("+1 more");
    harness.get_by_label("1 error").click();
    harness.run_steps(2);
    if let Some(dir) = &shot {
        harness.render().expect("a GPU").save(format!("{dir}/status-list.png")).unwrap();
    }
    harness.get_by_label("The replay buffer stopped: disk full");
    harness.get_by_label("1 error");
    harness.key_press(egui::Key::Escape);
    harness.run_steps(2);
    let app = harness.state();
    assert_eq!(app.messages.unseen(app.start.elapsed().as_secs_f64()), 0, "closing the list has read the error");
    assert_eq!(
        app.messages.newest_first().map(|message| message.kind).collect::<Vec<_>>(),
        [crate::messages::Kind::Refused, crate::messages::Kind::Failed]
    );
}

/// Opening the Agent pane puts the keys in its field; Shift+Enter breaks the line instead of
/// sending. (Enter itself would start `claude`, so it is not pressed here.)
#[test]
fn the_agent_field_takes_the_keys_when_the_pane_opens() {
    let mut harness = whole_app(crate::Workspace::Output);
    harness.get_by_label("Agent").click();
    harness.run_steps(2);
    harness.event(egui::Event::Text("make it red".into()));
    harness.key_press_modifiers(egui::Modifiers::SHIFT, egui::Key::Enter);
    harness.event(egui::Event::Text("and faster".into()));
    harness.run_steps(2);
    let agent = &harness.state().agent;
    assert_eq!((agent.draft.as_str(), agent.log.len()), ("make it red\nand faster", 0));
}

/// An answer that changes the show waits under Keep / Discard with what it changes and its
/// suggestions; Keep puts it in, Undo takes it out again, Discard leaves the show alone. Ask agent
/// about this… on a layer opens the pane about that layer.
#[test]
fn agent_answers_wait_for_keep_and_can_be_undone() {
    let mut harness = whole_app(crate::Workspace::Output);
    harness.state_mut().agent.open = true;
    harness.run_steps(2);
    assert!(harness.query_by_label("Build me a deck for tonight").is_some(), "starters while the chat is empty");
    let answer = |harness: &mut Harness<crate::App>, bpm: f64| {
        let reply: crate::agent::Reply = serde_json::from_value(serde_json::json!({
            "bpm": bpm, "blackout": true, "say": "Faster.", "suggestions": ["Even faster", ""]
        }))
        .unwrap();
        let app = harness.state_mut();
        app.agent.sent += 1;
        app.agent.waiting = Some(app.agent.sent);
        app.agent.message.send((app.agent.sent, crate::agent::Message::Done(Ok(reply)))).unwrap();
        harness.run_steps(2);
    };
    answer(&mut harness, 140.0);
    let shown = |harness: &Harness<crate::App>| (harness.state().tempo.lock().unwrap().bpm, show(harness).master.blackout);
    assert_eq!(shown(&harness), (120.0, false), "nothing changes before Keep");
    assert!(harness.query_by_label("120 → 140").is_some() && harness.query_by_label("Even faster").is_some());
    harness.get_by_label("Keep").click();
    harness.run_steps(2);
    assert_eq!(shown(&harness), (140.0, true));
    assert!(harness.state().agent.log.last().unwrap().1.starts_with("Kept: BPM 120 → 140; Blackout on"));
    harness.get_by_label("Undo").click();
    harness.run_steps(2);
    assert_eq!(shown(&harness), (120.0, false));

    answer(&mut harness, 90.0);
    harness.get_by_label("Discard").click();
    harness.run_steps(2);
    assert_eq!((shown(&harness), harness.state().agent.proposal.is_none()), ((120.0, false), true));

    harness.get_by_label("New chat").click();
    harness.run_steps(2);
    let agent = &harness.state().agent;
    assert!(agent.log.is_empty() && agent.suggestions.is_empty() && agent.undo.is_none() && agent.sent == 2);
    assert!(harness.query_by_label("Build me a deck for tonight").is_some(), "starters again");

    harness.state_mut().workspace = crate::Workspace::Perform;
    harness.state_mut().agent.open = false;
    harness.run_steps(2);
    let name = show(&harness).layers[0].name.clone();
    // on the layer's name line: the rest of the header is its own controls
    let at = harness.get_by_label(&format!("Layer {name}")).rect().left_top() + Vec2::new(60.0, 10.0);
    harness.event(Event::PointerMoved(at));
    harness.event(Event::PointerButton { pos: at, button: PointerButton::Secondary, pressed: true, modifiers: Modifiers::NONE });
    harness.event(Event::PointerButton { pos: at, button: PointerButton::Secondary, pressed: false, modifiers: Modifiers::NONE });
    harness.run_steps(2);
    harness.get_by_label("Ask agent about this…").click();
    harness.run_steps(2);
    assert_eq!(harness.state().agent.about, Some(format!("layer 1 › {name}")));
    assert!(harness.state().agent.open);
}

/// The Agent pane in Perform with an answer waiting for Keep, written to FRAKTVLIZER_SHOT (see
/// `render_the_video_inspector`).
#[test]
#[ignore]
fn render_the_agent_proposal() {
    let Ok(path) = std::env::var("FRAKTVLIZER_SHOT") else { return };
    let mut harness = whole_app(crate::Workspace::Perform);
    let mut show = show(&harness);
    show.layers[0].clips[7] = Some(engine::Clip { name: Some("Red tunnel".into()), ..engine::Clip::new("Tunnel") });
    let reply: crate::agent::Reply = serde_json::from_value(serde_json::json!({
        "show": show, "bpm": 128.0,
        "say": "Column 8 is a red tunnel on Base; fire it when the drop comes.",
        "suggestions": ["Make it pulse with the bass", "Add a strobe on the kick", "Build the next look"]
    }))
    .unwrap();
    let app = harness.state_mut();
    (app.agent.open, app.agent.about) = (true, Some("layer 1 › Base".into()));
    app.agent.log.push((true, "Make a red tunnel look for the drop".into()));
    app.agent.sent += 1;
    app.agent.waiting = Some(app.agent.sent);
    app.agent.message.send((app.agent.sent, crate::agent::Message::Done(Ok(reply)))).unwrap();
    harness.run_steps(4);
    harness.render().expect("a GPU to render with").save(path).unwrap();
}

/// An Agent answer kept in Patch is one undo step of the patch.
#[test]
fn an_agent_change_kept_in_patch_is_undone_with_cmd_z() {
    let mut harness = whole_app(crate::Workspace::Patch);
    harness.state_mut().agent.open = true;
    harness.run_steps(2);
    let at = harness.state().patch_at;
    let patch = |harness: &Harness<crate::App>| crate::patch::patch_at(&mut show(harness), at).cloned().unwrap();
    let old = patch(&harness);
    let mut proposed = show(&harness);
    crate::patch::patch_at(&mut proposed, at).unwrap().nodes[0].pos[0] += 40.0;
    let reply: crate::agent::Reply =
        serde_json::from_value(serde_json::json!({ "say": "Moved.", "suggestions": [], "show": proposed })).unwrap();
    let app = harness.state_mut();
    app.agent.sent += 1;
    app.agent.waiting = Some(app.agent.sent);
    app.agent.message.send((app.agent.sent, crate::agent::Message::Done(Ok(reply)))).unwrap();
    harness.run_steps(2);
    harness.get_by_label("Keep").click();
    harness.run_steps(2);
    assert_ne!(patch(&harness), old, "kept");
    harness.key_press_modifiers(Modifiers::COMMAND, Key::Z);
    harness.run_steps(2);
    assert_eq!(patch(&harness), old, "⌘Z takes the Agent's change back");
}

/// Between `NARROW` and room for three columns the left column folds into the right one behind a
/// switch: both stay reachable.
#[test]
fn a_window_too_narrow_for_three_columns_folds_the_left_one_into_the_right() {
    let mut harness = whole_app(crate::Workspace::Perform);
    harness.set_size(Vec2::new(1100.0, 900.0));
    harness.run_steps(3);
    let tab = |harness: &Harness<crate::App>, label: &str| harness.query_by_role_and_label(egui::accesskit::Role::Tab, label).is_some();
    // the browser's Sources tab and the inspector's Transition in Beats
    let (browser, inspector) = (|h: &Harness<crate::App>| tab(h, "Sources"), |h: &Harness<crate::App>| tab(h, "Beats"));
    assert!(inspector(&harness) && !browser(&harness), "the inspector shows first, the browser behind the switch");
    harness.get_by_role_and_label(egui::accesskit::Role::Tab, "Browser").click();
    harness.run_steps(3);
    assert!(browser(&harness) && !inspector(&harness), "the browser shows in its place");
    harness.get_by_role_and_label(egui::accesskit::Role::Tab, "Inspector").click();
    harness.run_steps(3);
    assert!(inspector(&harness) && !browser(&harness), "back to the inspector");
}

/// Blackout is the panic button: on a narrow window the top bar puts other parts in its overflow
/// menu, never Blackout off the window (2026-11-20: below 1000 wide it was).
#[test]
fn blackout_stays_in_the_top_bar_at_every_width() {
    for width in [480.0, 1024.0] {
        let mut harness = whole_app(crate::Workspace::Perform);
        harness.set_size(Vec2::new(width, 640.0));
        harness.run_steps(3);
        // the Composition section has a Blackout of its own lower down
        let top = harness.get_all_by_label("Blackout").map(|node| node.rect()).find(|rect| rect.top() < 40.0);
        assert!(top.is_some_and(|rect| rect.right() <= width), "Blackout off the top bar at {width}");
        harness.get_by_label("More").click();
        harness.run_steps(2);
        assert!(harness.query_by_label("Launch").is_some(), "Launch not in the overflow menu at {width}");
    }
}

/// The keyboard overview fits a small window: its close cross stays on screen and closes it.
#[test]
fn the_keyboard_overview_closes_in_a_small_window() {
    let mut harness = whole_app(crate::Workspace::Perform);
    harness.state_mut().keyboard = true;
    harness.set_size(Vec2::new(720.0, 500.0));
    harness.run_steps(4);
    let close = harness.get_by_label("Close dialog").rect();
    assert!(egui::Rect::from_min_size(Pos2::ZERO, Vec2::new(720.0, 500.0)).contains_rect(close), "the cross at {close:?}");
    harness.get_by_label("Close dialog").click();
    harness.run_steps(2);
    assert!(!harness.state().keyboard);
}

/// The MASTER lane folds and opens by its name, and M opens the Master panel and goes back to the layer.
#[test]
fn the_master_lane_folds_and_m_opens_the_master_panel() {
    let mut harness = whole_app(crate::Workspace::Perform);
    harness.set_size(Vec2::new(1440.0, 900.0));
    harness.run_steps(4);
    assert!(!harness.state().prefs.master_folded, "open at first");
    harness.get_by_label("Fold the master lane").click();
    harness.run_steps(2);
    assert!(harness.state().prefs.master_folded && harness.query_by_label("Open the master lane").is_some());
    harness.key_press(egui::Key::M);
    harness.run_steps(2);
    assert_eq!(harness.state().inspect, crate::view::Inspect::Composition);
    harness.key_press(egui::Key::M);
    harness.run_steps(2);
    assert_eq!(harness.state().inspect, crate::view::Inspect::Layer);
}

/// A master cell dragged onto another moves its effect there in the chain, as a card does in the inspector.
#[test]
fn a_master_cell_dragged_onto_another_moves_in_the_chain() {
    let mut harness = whole_app(crate::Workspace::Perform);
    harness.set_size(Vec2::new(1440.0, 900.0));
    edit_show(&mut harness, |show| show.effects = engine::Effect::correction());
    harness.run_steps(2);
    let kinds = |harness: &Harness<'_, crate::App>| show(harness).effects.iter().map(|effect| effect.kind.clone()).collect::<Vec<_>>();
    // by its name, then back by its body under the values, as a hand grabs a card anywhere
    let grade = harness.get_by_label("Grade").rect();
    let other = harness.get_by_label("Brightness / contrast").rect();
    drag(&mut harness, grade.center(), other.center() - grade.center(), Modifiers::NONE);
    harness.run_steps(2);
    assert_eq!(kinds(&harness), ["Brightness / contrast", "Grade"]);
    // the pick opened the Master panel, whose cards carry the same names: the lane's are the leftmost
    let leftmost = |harness: &Harness<'_, crate::App>, name: &str| {
        harness.get_all_by_label(name).map(|node| node.rect()).min_by(|a, b| a.left().total_cmp(&b.left())).unwrap()
    };
    let (grade, other) = (leftmost(&harness, "Grade"), leftmost(&harness, "Brightness / contrast"));
    // the cell's foot, below its value rows (6 px margin, a name row, two value rows)
    let foot = Vec2::new(0.0, 60.0);
    drag(&mut harness, grade.center() + foot, other.center() - grade.center(), Modifiers::NONE);
    harness.run_steps(2);
    assert_eq!(kinds(&harness), ["Grade", "Brightness / contrast"]);
}

/// Settings › Master layer off hides the lane and tells the render thread to skip the chain, which stays in the show.
#[test]
fn the_master_layer_off_hides_the_lane_and_skips_the_chain() {
    let mut harness = whole_app(crate::Workspace::Perform);
    harness.set_size(Vec2::new(1440.0, 900.0));
    edit_show(&mut harness, |show| show.effects = engine::Effect::correction());
    assert!(harness.query_by_label("Fold the master lane").is_some());
    harness.state_mut().prefs.master_layer = false;
    harness.run_steps(2);
    assert!(harness.query_by_label("Fold the master lane").is_none() && harness.query_by_label("Grade").is_none());
    assert!(harness.state().preview.lock().unwrap().wanted.master_off, "the render thread is told");
    assert_eq!(show(&harness).effects.len(), 2, "the chain stays in the show");
}

/// A click picks a master cell, and ⌫ then removes that effect from the chain.
#[test]
fn a_picked_master_cell_is_removed_by_backspace() {
    let mut harness = whole_app(crate::Workspace::Perform);
    harness.set_size(Vec2::new(1440.0, 900.0));
    edit_show(&mut harness, |show| show.effects = engine::Effect::correction());
    harness.get_by_label("Grade").click();
    harness.run_steps(2);
    assert_eq!(harness.state().master_picked, Some(0));
    harness.key_press(egui::Key::Backspace);
    harness.run_steps(2);
    let kinds: Vec<String> = show(&harness).effects.iter().map(|effect| effect.kind.clone()).collect();
    assert_eq!(kinds, ["Brightness / contrast"]);
    assert_eq!(harness.state().master_picked, None);
}

/// Draws Perform with the MASTER lane open, or folded with `FRAKTVLIZER_FOLDED`, to `FRAKTVLIZER_SHOT`.
#[test]
#[ignore]
fn render_the_master_lane() {
    let Ok(path) = std::env::var("FRAKTVLIZER_SHOT") else { return };
    let mut harness = whole_app(crate::Workspace::Perform);
    harness.set_size(Vec2::new(1440.0, 900.0));
    harness.state_mut().prefs.master_folded = std::env::var("FRAKTVLIZER_FOLDED").is_ok();
    edit_show(&mut harness, |show| show.effects = engine::Effect::correction());
    harness.state_mut().master_picked = Some(1);
    harness.run_steps(4);
    harness.render().expect("a GPU to render with").save(path).unwrap();
}

/// In a narrow window the Jam bar's rows wrap: every button stays in the window and none lies over another.
#[test]
fn the_jam_bar_wraps_in_a_narrow_window() {
    let mut harness = whole_app(crate::Workspace::Perform);
    harness.state_mut().jam.on = true;
    harness.set_size(Vec2::new(720.0, 500.0));
    harness.run_steps(4);
    let names = ["Reroll", "Favourite", "Keep", "Breakdown", "Steer", "Back", "Forward"];
    let rects: Vec<egui::Rect> = names.iter().map(|name| harness.get_by_label(name).rect()).collect();
    for (name, rect) in names.iter().zip(&rects) {
        assert!(rect.right() <= 720.0 && rect.bottom() <= 500.0, "{name} runs out of the window: {rect:?}");
    }
    for (i, a) in rects.iter().enumerate() {
        for (j, b) in rects.iter().enumerate().skip(i + 1) {
            assert!(!a.shrink(1.0).intersects(*b), "{} lies over {}", names[i], names[j]);
        }
    }
    harness.get_by_label("Keep").click();
    harness.run_steps(2);
    assert!(harness.state().status().is_err_and(|said| said.starts_with("Nothing to keep")), "{:?}", harness.state().status());
}
