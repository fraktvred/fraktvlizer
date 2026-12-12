//! The 3D workspace's Info View texts: the view, sources, the tree, New, 3D Jam.

use super::Text;

pub const TEXTS: &[Text] = &[
    // the View strip and the view
    (
        "3d-view-mode",
        "View",
        "Picks what the view shows.\n- *Alone* the picked object; turning it is never saved\n- *In composition* what the output shows",
        &[],
    ),
    ("3d-layer", "On", "Picks the layer *Add to layer* puts the object's clip on.", &[]),
    ("3d-view", "View", "Shows the picked object, lit by its light, see-through round it.", &[]),
    ("3d-reset-view", "Reset view", "Goes back to the output's view: from the front, not framed.", &[]),
    ("3d-frame", "Frame", "Centres the object alone in the view, wherever X, Y and Depth put it.", &[]),
    (
        "3d-move-object",
        "Move object",
        "Makes dragging the view turn the object itself: *Turn* across, *Tilt* up and down. The output shows it.",
        &[("⇧ Drag", "Roll")],
    ),
    ("3d-pause", "Pause", "Holds the animation still in this view only. The output plays on.", &[]),
    ("3d-clip", "Clip", "Picks which of the file's animations it plays.", &[]),
    ("3d-loop", "Loop", "Sets how long one pass of the animation takes, started on the bar.", &[]),
    // the sources column and New
    (
        "3d-new",
        "New",
        "Makes a 3D source: 3D text, an extruded SVG, a shape or a Generative sculpture. It starts white, in the middle.",
        &[("Click", "Open")],
    ),
    (
        "3d-import",
        "Import",
        "Makes a 3D source from a .glb, .gltf or .obj file. Its animations play as a Clip.",
        &[("Drop a file", "Import")],
    ),
    (
        "3d-add-to-layer",
        "Add to layer",
        "Puts a clip of it in the first empty slot of the layer you pick, and plays it.",
        &[("Click", "Pick a layer")],
    ),
    ("3d-text", "3D text", "Makes your words solid letters, in a bundled font or one in the show folder.", &[]),
    ("3d-svg", "Extrude an SVG", "Makes a logo or drawing one solid: holes stay holes, outlines become thin solids.", &[]),
    ("3d-logo", "Fraktvred logo", "Makes the Fraktvred logo one solid, as *Extrude an SVG* does.", &[]),
    // the tree
    ("3d-show-in-perform", "Show in Perform", "Puts this value as a slider on the object's clips in Perform, where it can be mapped.", &[]),
    ("3d-add", "Add", "Adds a preset below the picked row. Typing filters the list.", &[("Click", "Open"), ("Enter", "Add the first")]),
    ("3d-eye", "Eye", "Switches the row off and on. Off, it draws nothing and costs nothing.", &[("⌘B", "Switch off")]),
    (
        "3d-dice-preset",
        "Dice",
        "Throws random values for this preset, stepped ones on a step. Colour, mapped and modulated values stay.",
        &[],
    ),
    ("3d-which", "Which", "Picks which of the file's animations it plays, by the file's names.", &[]),
    // what text, an SVG, a shape or a sculpture is made of
    ("3d-words", "Words", "Sets what the letters say. Fixed words: no {time} or {bpm}.", &[("Enter", "New line")]),
    (
        "3d-font",
        "Font",
        "Picks a bundled font or a font file in the show or media folder. Never the computer's own, so the show looks the \
         same everywhere.",
        &[],
    ),
    (
        "3d-bevel",
        "Bevel",
        "Rounds the front and back edges so they catch the light. Held to half the thinnest stroke, so letters never close up.",
        &[],
    ),
    ("3d-spacing", "Spacing", "Spreads the letters apart.", &[]),
    (
        "3d-subdivision",
        "Subdivision",
        "Makes the surface finer, so deformers bend it smoothly. Each step is up to four times the triangles.",
        &[],
    ),
    (
        "3d-own-pivot",
        "Pivot from file",
        "Turns the model round the origin set in its file, not the middle of its bounds. Off, it is centred.",
        &[],
    ),
    ("3d-dice-sculpture", "Dice", "Picks a new Seed: another sculpture of the same kind.", &[("⌘Z", "Bring the last back")]),
    ("3d-seed", "Seed", "Picks which sculpture grows: the same Seed always grows the same one.", &[]),
    ("3d-density", "Density", "Sets how many curves, bands, branches or splinters it grows.", &[]),
    ("3d-swirl", "Swirl", "Sets how much the flow curls, the branches bend or the burst spirals.", &[]),
    // 3D Jam
    (
        "3d-jam",
        "Jam",
        "Switches how the source is worked on.\n- *Edit* build it by hand\n- *Jam* eight tiles round it; a pick makes it that tile",
        &[("⌘Z", "Undo a pick")],
    ),
    (
        "3d-heat",
        "Heat",
        "Sets how far the tiles go: a little when cool, far values and a second or third change when hot.",
        &[("Double-click", "Reset")],
    ),
    (
        "3d-colour",
        "Colour",
        "Sets the tiles' mood.\n- *Up* colourful lights, neon, RGB delay, moving colours\n- *Down* silver, greys, black and white, \
         colour taken out",
        &[("Double-click", "Reset")],
    ),
    (
        "3d-transition",
        "Transition",
        "Shows the transition once a layer plays this source (*Add to layer*). Every pick then comes in through it.",
        &[],
    ),
    ("3d-reroll", "Reroll", "Deals eight other tiles round the same source, which stays as it is.", &[("R", "Reroll")]),
    ("3d-back", "Back", "Goes back to the round before: the source and its eight tiles before the last pick or Reroll.", &[]),
    ("3d-forward", "Forward", "Redoes what Back undid. A new pick or Reroll ends it.", &[]),
];
