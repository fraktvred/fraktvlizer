//! What the show's playing shape effects do to each slice this frame: how much of its picture
//! shows, how much it fills with white, how strong its edge line is. The render thread works it
//! out from the show and the setup and hands it to the mapper, so the engine never sees slices.
use engine::{ShapeKind, Show, Signals};

use crate::setup::Setup;

/// A slice's light.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Light {
    /// 0..1, how much of its picture shows (1 is untouched).
    pub picture: f32,
    /// 0..1 white over it.
    pub fill: f32,
    /// 0..1, a line all along its outline.
    pub edge: f32,
    /// A light running round its outline (Trace, Dashes): where its head is (0..1 round from the
    /// first corner), its length as a share of the border (negative when it runs backward),
    /// dashes on the border (0 is one light with a trail), strength 0..1.
    pub run: [f32; 4],
}

/// A slice no shape effect touches.
pub const UNTOUCHED: Light = Light { picture: 1.0, fill: 0.0, edge: 0.0, run: [0.0; 4] };

/// Dashes round one slice's border.
// shortcut: a fixed count, the same on a small slice as on a wall; make it a setting if a show wants another
const DASHES: f32 = 12.0;

impl Light {
    /// As the slice shader's `light` and `run` uniforms.
    pub fn uniform(&self) -> [f32; 8] {
        let [head, length, dashes, strength] = self.run;
        [self.picture, self.fill, self.edge, 0.0, head, length, dashes, strength]
    }
}

/// Per screen, per slice (hidden ones too, so indices match the setup), its light now.
pub fn lights(show: &Show, setup: &Setup, signals: &Signals) -> Vec<Vec<Light>> {
    let mut lights: Vec<Vec<Light>> = setup.screens.iter().map(|screen| vec![UNTOUCHED; screen.slices.len()]).collect();
    let soloing = show.layers.iter().any(|layer| layer.solo);
    for layer in show.layers.iter().filter(|layer| layer.shown(soloing)) {
        let Some(effect) = layer.live().and_then(|clip| clip.shape.as_ref()) else { continue };
        // the layer's opacity and crossfader side mix the effect in, as for any effect clip
        let amount = (layer.opacity.at(signals) * show.crossfader.weight(layer.side) * effect.level.at(signals)).clamp(0.0, 1.0);
        if amount <= 0.0 {
            continue;
        }
        let slices: Vec<(usize, usize)> = setup
            .screens
            .iter()
            .enumerate()
            .flat_map(|(screen, s)| {
                s.slices
                    .iter()
                    .enumerate()
                    .filter(|(_, slice)| !slice.hidden && effect.group.as_ref().is_none_or(|group| slice.group.as_ref() == Some(group)))
                    .map(move |(slice, _)| (screen, slice))
            })
            .collect();
        for (place, (screen, slice)) in slices.iter().enumerate() {
            let lit = effect.lit(place, slices.len(), signals) * amount;
            let light = &mut lights[*screen][*slice];
            match effect.kind {
                ShapeKind::Chase | ShapeKind::Strobe | ShapeKind::Pulse => light.picture *= 1.0 - amount + lit,
                ShapeKind::Gap => light.picture *= 1.0 - lit,
                ShapeKind::Fill | ShapeKind::Flash => light.fill = light.fill.max(lit),
                ShapeKind::Outline => light.edge = light.edge.max(lit),
                // shortcut: one running light a slice, the strongest wins; keep a list if two on one slice must both show
                ShapeKind::Trace | ShapeKind::Dashes if lit >= light.run[3] => {
                    let (head, way) = effect.run(signals.beat);
                    let dashes = if effect.kind == ShapeKind::Dashes { DASHES } else { 0.0 };
                    // a trail of nothing is still a dot; dashes need a gap
                    let tail = effect.tail.at(signals);
                    let length = if dashes > 0.0 { tail.clamp(0.05, 0.95) } else { tail.clamp(0.02, 1.0) };
                    light.run = [head, way * length, dashes, lit];
                }
                ShapeKind::Trace | ShapeKind::Dashes => {}
            }
        }
    }
    lights
}

/// Per DMX light (`Rig::fixtures` order), how much of its picture shows and how much white fills it:
/// a playing shape effect on a group lights the group's lights in turn as it does its slices (Chase,
/// Strobe, Pulse, Gap, Fill, Flash). Outlines and running lights have nothing to draw on a light.
pub fn fixture_lights(show: &Show, rig: &crate::Rig, signals: &Signals) -> Vec<Light> {
    let mut lights = vec![UNTOUCHED; rig.fixtures.len()];
    let soloing = show.layers.iter().any(|layer| layer.solo);
    for layer in show.layers.iter().filter(|layer| layer.shown(soloing)) {
        let Some(effect) = layer.live().and_then(|clip| clip.shape.as_ref()) else { continue };
        let Some(group) = &effect.group else { continue };
        let amount = (layer.opacity.at(signals) * show.crossfader.weight(layer.side) * effect.level.at(signals)).clamp(0.0, 1.0);
        let members: Vec<usize> = (0..rig.fixtures.len()).filter(|&i| rig.fixtures[i].group.as_ref() == Some(group)).collect();
        for (place, &index) in members.iter().enumerate() {
            let lit = effect.lit(place, members.len(), signals) * amount;
            let light = &mut lights[index];
            match effect.kind {
                ShapeKind::Chase | ShapeKind::Strobe | ShapeKind::Pulse => light.picture *= 1.0 - amount + lit,
                ShapeKind::Gap => light.picture *= 1.0 - lit,
                ShapeKind::Fill | ShapeKind::Flash => light.fill = light.fill.max(lit),
                ShapeKind::Outline | ShapeKind::Trace | ShapeKind::Dashes => {}
            }
        }
    }
    lights
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Screen, Slice};
    use engine::{Clip, Layer, Param};

    #[test]
    fn a_chase_on_a_group_lights_its_slices_in_turn() {
        let slice = |group: Option<&str>| Slice { group: group.map(Into::into), ..Slice::default() };
        let setup = Setup {
            screens: vec![Screen { slices: vec![slice(Some("Pillars")), slice(None), slice(Some("Pillars"))], ..Screen::new("A") }],
            ..Setup::default()
        };
        let mut clip = Clip::shape_effect(ShapeKind::Chase);
        clip.shape.as_mut().unwrap().group = Some("Pillars".into());
        let layer = Layer { clips: vec![Some(clip)], playing: Some(0), ..Layer::new("Shapes", 1) };
        let mut show = Show { layers: vec![layer], ..Show::new() };
        let at = |show: &Show, beat| lights(show, &setup, &Signals { beat, ..Signals::default() })[0].clone();
        let dark = Light { picture: 0.0, ..UNTOUCHED };
        assert_eq!(at(&show, 0.5), [UNTOUCHED, UNTOUCHED, dark]);
        assert_eq!(at(&show, 1.5), [dark, UNTOUCHED, UNTOUCHED]);
        // at half opacity the unlit pillar keeps half its picture
        show.layers[0].opacity = Param::new(0.5);
        assert_eq!(at(&show, 1.5)[0], Light { picture: 0.5, ..UNTOUCHED });
        // the effect's own level at half does the same
        show.layers[0].opacity = Param::new(1.0);
        show.layers[0].clips[0].as_mut().unwrap().shape.as_mut().unwrap().level = Param::new(0.5);
        assert_eq!(at(&show, 1.5)[0], Light { picture: 0.5, ..UNTOUCHED });
        show.layers[0].clips[0].as_mut().unwrap().shape.as_mut().unwrap().level = Param::new(1.0);
        // an outline adds a line and leaves the picture; a stopped layer does nothing
        show.layers[0].opacity = Param::new(1.0);
        show.layers[0].clips[0].as_mut().unwrap().shape.as_mut().unwrap().kind = ShapeKind::Outline;
        assert_eq!(at(&show, 0.5)[0], Light { edge: 1.0, ..UNTOUCHED });
        // a trace runs round both pillars at once, a quarter lap in at a quarter beat; the chase's tail of 0 is a dot
        show.layers[0].clips[0].as_mut().unwrap().shape.as_mut().unwrap().kind = ShapeKind::Trace;
        let traced = at(&show, 0.25);
        assert_eq!((traced[0].run, traced[2].run, traced[1]), ([0.25, 0.02, 0.0, 1.0], [0.25, 0.02, 0.0, 1.0], UNTOUCHED));
        show.layers[0].stop();
        assert_eq!(at(&show, 0.5), [UNTOUCHED; 3]);
    }

    #[test]
    fn a_chase_on_a_group_runs_over_its_lights_too() {
        let light = |group: Option<&str>| crate::Fixture { group: group.map(Into::into), ..crate::Fixture::default() };
        let rig = crate::Rig { fixtures: vec![light(Some("Pars")), light(None), light(Some("Pars"))], ..crate::Rig::default() };
        let mut clip = Clip::shape_effect(ShapeKind::Chase);
        clip.shape.as_mut().unwrap().group = Some("Pars".into());
        let show = Show { layers: vec![Layer { clips: vec![Some(clip)], playing: Some(0), ..Layer::new("Shapes", 1) }], ..Show::new() };
        let lit = fixture_lights(&show, &rig, &Signals { beat: 0.5, ..Signals::default() });
        let dark = Light { picture: 0.0, ..UNTOUCHED };
        assert_eq!(lit, [UNTOUCHED, UNTOUCHED, dark]);
    }
}
