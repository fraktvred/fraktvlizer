//! The inspector's Near / Far preview for a source reading the depth (`view::inspector::DepthBand`).
use super::*;

/// Pointing at Depth dust's Near asks for a lone Depth picture of the whole reach with Depth dust's Near and Far as
/// its band; pointing elsewhere asks for none. With `FRAKTVLIZER_SHOT=path` it also saves the inspector as a picture.
#[test]
fn pointing_at_near_asks_for_the_depth_band() {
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
    assert!(band(&harness).is_none(), "no band before Near is pointed at");
    harness.get_by_label("Near").hover();
    harness.run_steps(3);
    if let Ok(path) = std::env::var("FRAKTVLIZER_SHOT") {
        harness.render().expect("a GPU to render with").save(path).unwrap();
    }
    let clip = band(&harness).expect("the band asked for");
    let values: Vec<f32> = clip.params.iter().map(|param| param.value).collect();
    let dust = &engine::GENERATORS.iter().find(|def| def.name == "Depth dust").unwrap().params;
    // the whole reach, then Depth dust's Near and Far as the band
    assert_eq!((values[2], values[3]), (0.0, 1.0));
    assert_eq!((values[7], values[8]), (dust[0].1, dust[1].1));
    assert_eq!(clip.colours.len(), 1, "tinted");
}
