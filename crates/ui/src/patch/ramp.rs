//! The Ramp node's inspector, as Blender's Color Ramp (user, 2026-12-02): its colours on a bar with a handle per
//! stop to pick and drag, Add, Remove and Flip, the Blend, and the picked stop's colour. The picked stop's Position
//! row is the inspector's own value row (`node_inspector` shows only that one); its colour is only the swatch
//! (user, 2026-12-03: rows beside the picker said the same twice).

use super::*;
use crate::colour_picker::{Offers, colour_button_shown, colour32};
use engine::{MOST_STOPS, Node, RAMP_BLEND, RAMP_BLENDS, RampStop, Reading, Signals, ramp_colour, ramp_port, ramp_stops};

/// What the bar asks of the patch: changes that move other ports or the snapshots, made after the node's borrow.
pub(crate) enum RampAct {
    Add(f32),
    Remove(usize),
    Flip,
}

const BAR: f32 = 24.0;
const HANDLE: Vec2 = Vec2::new(9.0, 12.0);

/// Draws the bar and its controls; returns what to do to the patch and a port to map to a control.
pub(crate) fn ramp_block(
    ui: &mut Ui,
    node: &mut Node,
    picked: &mut usize,
    signals: &Signals,
    width: f32,
) -> (Option<RampAct>, Option<usize>) {
    let (stops, blend) = ramp_stops(node, signals);
    *picked = (*picked).min(stops.len() - 1);
    let mut act = None;
    // inset by half a handle, so the handles at 0 and 1 stay inside the panel
    let (row, _) = ui.allocate_exact_size(Vec2::new(width, BAR), Sense::hover());
    let bar = row.shrink2(Vec2::new(HANDLE.x / 2.0, 0.0));
    let bar_response = ui.interact(bar, ui.scope_id().with(("ramp bar", node.id)), Sense::click());
    for x in 0..bar.width().ceil() as usize {
        let t = (x as f32 + 0.5) / bar.width();
        let left = bar.left() + x as f32;
        ui.painter().rect_filled(Rect::from_x_y_ranges(left..=left + 1.0, bar.y_range()), 0.0, colour32(ramp_colour(&stops, blend, t)));
    }
    ui.painter().rect_stroke(bar, 0.0, Stroke::new(1.0, LINE_STRONG), StrokeKind::Outside);
    let along = |x: f32| ((x - bar.left()) / bar.width()).clamp(0.0, 1.0);
    if bar_response.hint(ui, "patch-ramp-bar").double_clicked()
        && let Some(pointer) = ui.ctx().pointer_interact_pos()
    {
        act = Some(RampAct::Add(along(pointer.x)));
    }
    let (lane, _) = ui.allocate_exact_size(Vec2::new(width, HANDLE.y + 2.0), Sense::hover());
    // the picked handle last, so it sits on top where two meet
    let first = *picked;
    let order: Vec<usize> = (0..stops.len()).filter(|stop| *stop != first).chain([first]).collect();
    for stop in order {
        let centre = Pos2::new(bar.left() + stops[stop].at.clamp(0.0, 1.0) * bar.width(), lane.top() + 2.0 + HANDLE.y / 2.0);
        let rect = Rect::from_center_size(centre, HANDLE);
        let response =
            ui.interact(rect.expand2(Vec2::new(2.0, 2.0)), ui.scope_id().with(("ramp stop", node.id, stop)), Sense::click_and_drag());
        if response.clicked() || response.drag_started() {
            *picked = stop;
        }
        if response.dragged()
            && let Some(pointer) = response.interact_pointer_pos()
        {
            node.ports[ramp_port(stop, 0)].param.value = along(pointer.x);
        }
        ui.painter().rect_filled(rect, 0.0, colour32(stops[stop].rgb));
        let edge = if stop == *picked { Stroke::new(2.0, focus()) } else { Stroke::new(1.0, LINE_STRONG) };
        ui.painter().rect_stroke(rect, 0.0, edge, StrokeKind::Outside);
        reachable(ui, &response, || WidgetInfo::labeled(Role::Button, true, format!("Stop {}", stop + 1)));
        let response = response.hint(ui, "patch-ramp-stop");
        if stops.len() > 2 {
            menu::context(&response, |ui| {
                if menu::danger(ui, "Remove stop", "", "Takes this stop off the ramp.") {
                    act = Some(RampAct::Remove(stop));
                }
            });
        }
    }
    ui.add_space(4.0);
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        if Button::icon(Icon::Plus, "Add stop").enabled(stops.len() < MOST_STOPS).show(ui).hint(ui, "patch-ramp-add").clicked() {
            act = Some(RampAct::Add(beside(&stops, *picked)));
        }
        if Button::new("Remove").enabled(stops.len() > 2).show(ui).hint(ui, "patch-ramp-remove").clicked() {
            act = Some(RampAct::Remove(*picked));
        }
        if Button::new("Flip").quiet().show(ui).hint(ui, "patch-ramp-flip").clicked() {
            act = Some(RampAct::Flip);
        }
    });
    ui.add_space(4.0);
    if let Some(way) = segmented_sized(ui, &RAMP_BLENDS, blend, Some(width), ROW)
        && let Some(Reading::Steps(steps)) = node.readings().get(RAMP_BLEND)
    {
        node.ports[RAMP_BLEND].param.value = steps.value(way);
    }
    ui.add_space(4.0);
    // the picked stop's colour as one swatch with the app's picker, which carries its three ports' modulation,
    // mapping and Show in Perform; only Position is a value row below
    let channels = [1, 2, 3].map(|value| ramp_port(*picked, value));
    let [hue, saturation, brightness] = channels.map(|port| node.ports[port].param.clone());
    let mut colour = engine::Colour { hue, saturation, brightness };
    let mut shown = channels.map(|port| node.ports[port].exposed);
    let size = Vec2::new(width, ROW);
    let mapped =
        colour_button_shown(ui, ("ramp colour", node.id, *picked), &mut colour, signals, size, Offers::ALL, Some(&mut shown), || {
            info::text("patch-ramp-colour")
        });
    for ((port, param), shown) in channels.into_iter().zip([colour.hue, colour.saturation, colour.brightness]).zip(shown) {
        if node.ports[port].param != param {
            node.ports[port].param = param;
        }
        node.ports[port].exposed = shown;
    }
    ui.add_space(4.0);
    (act, mapped.map(|channel| channels[channel]))
}

/// Where Add puts a stop: halfway from the picked one to the next one up, or down to the one before from the top
/// stop, as Blender does.
fn beside(stops: &[RampStop], picked: usize) -> f32 {
    let at = stops[picked].at;
    let up = stops.iter().map(|stop| stop.at).filter(|other| *other > at).reduce(f32::min);
    let down = stops.iter().map(|stop| stop.at).filter(|other| *other < at).reduce(f32::max);
    (at + up.or(down).unwrap_or(at)) / 2.0
}
