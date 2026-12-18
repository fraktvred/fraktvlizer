//! Info View texts of the LFO editor, its curve editor and the LFO rows in a value's modulation row.

use super::Text;

pub const TEXTS: &[Text] = &[
    // the value's modulation row
    ("lfo-strip", "LFO wave", "Shows two cycles of the wave and where the value is now.", &[("Double-click", "Open the LFO editor")]),
    ("lfo-preset", "LFO preset", "Puts a ready wave, rate and amount on the value. *edited* means it was changed since.", &[]),
    ("lfo-edit", "Edit LFO", "Opens the LFO editor on this value: every shape, preset and timing.", &[("⌥-click wave", "The same")]),
    // the editor's header
    ("lfo-close", "Close", "Closes the LFO editor. The value keeps its LFO.", &[("Esc", "Close")]),
    ("lfo-follow", "Follow picked value", "Moves the editor to each LFO value you use in an inspector.", &[]),
    ("lfo-use", "Use LFO", "Puts an LFO on the value, keeping its amount.", &[]),
    // the catalogue
    ("lfo-search", "Search presets", "Finds presets by name or folder.", &[("⌘F", "Search")]),
    ("lfo-save", "Save as preset", "Keeps this LFO among your presets, in Settings' folder.", &[]),
    ("lfo-preset-name", "Preset name", "Names the preset. A built-in's name can't be taken.", &[("↵", "Save"), ("Esc", "Cancel")]),
    ("lfo-save-confirm", "Save", "Saves this LFO under the name typed, in Your presets.", &[("↵", "Save")]),
    ("lfo-save-cancel", "Cancel", "Leaves the preset unsaved.", &[("Esc", "Cancel")]),
    (
        "lfo-rename",
        "Rename preset",
        "Gives your preset the name typed. Values set from it keep its old name.",
        &[("↵", "Rename"), ("Esc", "Keep the old name")],
    ),
    // the wave and its values
    ("lfo-shape", "Shape", "Picks the wave the LFO follows.", &[]),
    ("lfo-draw", "Draw curve", "Opens the curve editor on the wave shown, to draw it your own way.", &[]),
    ("lfo-done", "Done", "Closes the curve editor. The drawn wave keeps playing.", &[]),
    ("lfo-handle", "Skew handle", "Moves the wave's peak, or Pulse's edge, along the cycle.", &[("Double-click", "Back to the middle")]),
    ("lfo-skew", "Skew", "Moves the wave's peak earlier or later in the cycle. 0 is even.", &[]),
    ("lfo-width", "Width", "Sets how much of the cycle Pulse is up.", &[]),
    ("lfo-smooth", "Smooth", "Rounds off the wave's corners. 0 keeps them sharp.", &[]),
    ("lfo-steps", "Steps", "Holds the wave on that many levels a cycle. 0 keeps it smooth.", &[]),
    ("lfo-phase", "Phase", "Starts the cycle later, so values on one rate move apart.", &[]),
    // timing and output
    ("lfo-every", "Every", "Sets how long one cycle takes, in beats, so it follows the tempo.", &[]),
    ("lfo-hz", "Hz", "Sets the cycles a second, whatever the tempo.", &[]),
    ("lfo-start", "Starts", "Picks what starts a cycle again: the beat count, a kick or a gate.", &[]),
    ("lfo-map-gate", "Map to control", "Learns the next knob, pad or key as this gate.", &[]),
    ("lfo-amount", "Amount", "Sets how far the LFO moves the value. Below 0 it moves it down.", &[]),
    ("lfo-moves", "What it moves", "Shows the band the value sweeps and where it is now.", &[]),
    ("lfo-reset", "Reset", "Puts the preset back as it was picked.", &[]),
    ("lfo-copy", "Copy LFO", "Copies this LFO, to paste on another value.", &[]),
    ("lfo-paste", "Paste", "Puts the copied LFO on this value.", &[]),
    // the curve editor
    (
        "lfo-curve",
        "Curve",
        "Shows one cycle of your wave.",
        &[("Double-click", "Add a point"), ("⌥ drag", "Bend a line"), ("⇧ drag", "Off the grid")],
    ),
    ("lfo-point", "Point", "Drag it to change the wave.", &[("⌥-click", "Smooth or corner"), ("⌫", "Delete"), ("Arrows", "Nudge")]),
    ("lfo-bend", "Bend", "Drag up or down to bend the line between two points.", &[]),
    ("lfo-slope", "Slope handle", "Tilts the curve through a smooth point.", &[]),
    ("lfo-snap", "Snap", "Puts points on the grid and on sixteenths of the height.", &[("⇧", "Off while held")]),
    ("lfo-join", "Join ends", "Keeps the first and last point level, so the cycle loops without a jump.", &[]),
    ("lfo-flip", "Flip", "Turns the curve upside down.", &[]),
    ("lfo-reverse", "Reverse", "Plays the curve back to front.", &[]),
    ("lfo-smooth-all", "Smooth all", "Makes every line a smooth curve through its points.", &[]),
    ("lfo-clear", "Clear", "Starts over from a single rising line.", &[]),
    ("lfo-point-position", "Position", "Sets where in the cycle the point sits.", &[]),
    ("lfo-point-value", "Value", "Sets how high the point sits.", &[]),
    ("lfo-point-bend", "Bend", "Bends the line after the point. 0 is straight.", &[]),
    ("lfo-point-slope", "Slope", "Tilts the curve through the point.", &[]),
    ("lfo-delete-point", "Delete point", "Deletes the picked point. The ends stay.", &[("⌫", "Delete")]),
    ("lfo-segment", "Segment", "Sets the shape of the line after the picked point.", &[]),
    ("lfo-add-peak", "Add peak", "Adds a point at full height halfway along the line after the picked point.", &[]),
];
