//! The inspector's Near / Far preview for a source reading the depth (`view::inspector::DepthBand`).
use super::*;

/// Holding Depth dust's Near asks for a lone Depth picture of the whole reach with Depth dust's Near and Far as its
/// band; pointing at it without a press, or letting go, asks for none. With `FRAKTVLIZER_SHOT=path` it also saves
/// the inspector mid-drag as a picture.
#[test]
fn dragging_near_asks_for_the_depth_band() {
    let mut harness = whole_app(crate::Workspace::Perform);
    {
        let state = harness.state_mut();
        state.selected = 1;
        let mut shared = state.show.lock().unwrap();
        let show = std::sync::Arc::make_mut(&mut shared);
        show.layers[1].clips[5] = Some(engine::Clip::new("Depth dust"));
        show.layers[1].playing = Some(5);
    }
    harness.run_steps(2);
    let band = |harness: &Harness<'_, crate::App>| {
        let asked = harness.state().preview.lock().unwrap().wanted.clips.clone();
        asked.into_iter().find(|(_, clip)| clip.feed == Some(engine::Feed::Depth)).map(|(_, clip)| clip)
    };
    let near = harness.get_by_label("Near").rect().center();
    harness.event(Event::PointerMoved(near));
    harness.run_steps(2);
    assert!(band(&harness).is_none(), "no band while Near is only pointed at");
    press(&harness, near, true, Modifiers::NONE);
    for step in 1..=4 {
        harness.event(Event::PointerMoved(near + Vec2::new(step as f32 * 4.0, 0.0)));
        harness.run_steps(1);
    }
    if let Ok(path) = std::env::var("FRAKTVLIZER_SHOT") {
        harness.render().expect("a GPU to render with").save(path).unwrap();
    }
    let clip = band(&harness).expect("the band asked for while Near is held");
    let values: Vec<f32> = clip.params.iter().map(|param| param.value).collect();
    let dust = harness.state().show.lock().unwrap().layers[1].clips[5].clone().unwrap();
    // the whole reach, then Depth dust's Near and Far (as the drag left them) as the band
    assert_eq!((values[2], values[3]), (0.0, 1.0));
    assert_eq!((values[7], values[8]), (dust.params[0].value, dust.params[1].value));
    assert_eq!(clip.colours.len(), 1, "tinted");
    press(&harness, near + Vec2::new(16.0, 0.0), false, Modifiers::NONE);
    harness.run_steps(2);
    assert!(band(&harness).is_none(), "gone once Near is let go");
}
