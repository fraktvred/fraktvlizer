//! The Output workspace's Info View texts: screens, slices, warp, masks and their properties.

use super::Text;

pub const TEXTS: &[Text] = &[
    // the canvas toolbar
    ("out-zoom", "Zoom", "Sets how large the canvas is drawn.", &[("Click", "Type"), ("F", "Fit"), ("⌘0", "100%")]),
    ("out-fit", "Fit", "Shows the screen and every point placed on it.", &[("F", "Fit"), ("⌘0", "100%")]),
    (
        "out-identify",
        "Identify",
        "Shows each screen’s number on its own output, to tell displays apart. A top bar chip says so while it is on.",
        &[],
    ),
    (
        "out-showmode",
        "Show mode",
        "Locks the whole output setup for the gig, so nothing here moves by accident. Perform, mappings and *Blackout* still work.",
        &[],
    ),
    (
        "out-snap",
        "Snap",
        "Snaps a dragged point within 8 px to slice corners and edge middles, mask points and the screen edges.",
        &[("S", "Toggle"), ("⌥ Drag", "No snap")],
    ),
    (
        "out-editonoutput",
        "Edit on output",
        "Draws outlines, handles and a crosshair on the output itself, to align while looking at the wall. A top bar chip says so.",
        &[("⌘E", "Toggle"), ("Esc", "Hide")],
    ),
    (
        "out-venuephoto",
        "Venue photo",
        "Shows a photo taken from the projector’s position behind the canvas, to map at home. Never on the output.",
        &[("Right-click screen", "Venue photo…")],
    ),
    (
        "out-testpattern",
        "Test pattern",
        "Shows a grid in a colour per slice instead of the show, through every warp. A top bar chip says so.",
        &[],
    ),
    // the input canvas and the output canvas
    ("out-input", "Input", "Sets the part of its source this slice shows; the corner handle sizes it.", &[("Drag", "Move")]),
    ("out-inputcorner", "Input", "Sizes the part of its source this slice shows.", &[("Drag", "Size"), ("⇧ Drag", "Keep ratio")]),
    (
        "out-canvas",
        "Output canvas",
        "Shows the picked screen with each slice drawn through its warp.",
        &[
            ("Click", "Pick"),
            ("Drag", "Box select"),
            ("⌥ Drag", "Box points"),
            ("Space Drag", "Pan"),
            ("⌘ Scroll", "Zoom"),
            ("⌘A", "Select all"),
        ],
    ),
    (
        "out-pickedpoint",
        "Picked point",
        "Marks the point being moved with a crosshair and its exact position. *Edit on output* shows the crosshair on the output too.",
        &[("Arrows", "Nudge 1 px"), ("⇧ Arrows", "0.1 px"), ("↵", "Type position")],
    ),
    (
        "out-point",
        "Point",
        "Fits the slice to the surface. Picked points move together; they snap within 8 px while *Snap* is on.",
        &[
            ("Drag", "Move"),
            ("⇧ Click", "Pick more"),
            ("Arrows", "Nudge 1 px"),
            ("⇧ Arrows", "0.1 px"),
            ("⌥ Drag", "No snap"),
            ("Double-click", "Reset"),
        ],
    ),
    ("out-align-left", "Align left", "Moves the picked slices so their left edges line up.", &[]),
    ("out-align-centre", "Align centre", "Centres the picked slices on one vertical line.", &[]),
    ("out-align-top", "Align top", "Moves the picked slices so their tops line up.", &[]),
    ("out-distribute", "Distribute across", "Spaces the picked slices evenly between the outer two.", &[]),
    // the list
    (
        "out-screen",
        "Screen",
        "Holds one output’s slices and masks.",
        &[("Click", "Pick"), ("Double-click", "Rename"), ("Right-click", "Send to")],
    ),
    (
        "out-add",
        "Add",
        "Adds a screen, or a slice or mask to the picked screen.\n- *Screen* in a window, on a display or sent out\n- *Slice* \
         quad, triangle, ellipse or polygon\n- *Mask* a black cut-out",
        &[],
    ),
    (
        "out-slice",
        "Slice",
        "Places part of a source on the screen, warped to fit a surface. Its menu has colour, lock, warp, source and resets.",
        &[("Click", "Pick"), ("⇧ Click", "Add to selection"), ("⌘D", "Duplicate"), ("⌫", "Delete")],
    ),
    (
        "out-mask",
        "Mask",
        "Cuts a black shape with a soft edge out of the screen. A point’s menu › *Make curve* rounds it.",
        &[("Click", "Pick"), ("Right-click", "Menu"), ("⌫", "Delete")],
    ),
    (
        "out-slicegroup",
        "Slice group",
        "Moves, hides or locks slices that belong together, such as the pillars. Shape effects in Perform can play on the group.",
        &[("⌘G", "Group"), ("⇧⌘G", "Ungroup"), ("Click", "Select all"), ("Click arrow", "Fold")],
    ),
    // the properties
    ("out-reset", "Reset", "Puts this section’s values back. Dimmed while there is nothing to reset.", &[("⌘Z", "Undo")]),
    ("out-sendsize", "Send size", "Sets the pixels the mapped picture is sent at; slices and warp work in it as on a window.", &[]),
    ("out-maskname", "Mask name", "Names the mask in the list.", &[]),
    ("out-deletemask", "Delete mask", "Deletes the mask from its screen.", &[("⌫", "Delete"), ("⌘Z", "Undo")]),
    ("out-invert", "Invert", "Blacks out the outside of the shape instead of the inside.", &[]),
    ("out-addpoint", "Add point", "Adds a point in the middle of the longest side.", &[]),
    ("out-deletepoint", "Delete point", "Deletes the last point; a mask keeps at least 3.", &[]),
    (
        "out-sendto",
        "Send to",
        "Picks where the output goes; a missing display falls back to a window.\n- *Nowhere* draws nothing\n- *Window* a window \
         here\n- *Display* fills that display\n- *NDI*, *Syphon*, *Spout* other programs",
        &[],
    ),
    ("out-ontop", "Always on top", "Keeps the output window above every other window, the control window too.", &[]),
    (
        "out-scaling",
        "Scaling",
        "Sets how the picture is scaled onto the screen.\n- *Smooth* blends; antialiases a larger composition\n- *Sharp* the \
         nearest pixel, for LED walls",
        &[],
    ),
    (
        "out-antialias",
        "Antialias",
        "Draws the screen with 4× multisampling, so warped and turned slices get smooth edges. Costs memory for four pictures of it.",
        &[],
    ),
    (
        "out-dither",
        "Dither",
        "Adds one brightness step of noise before the picture is cut to 8 or 10 bits, so dark fades show no bands. Does nothing on HDR.",
        &[],
    ),
    (
        "out-compsize",
        "Composition size",
        "Sets the pixels every layer is drawn at; slices cut from it. Larger than the screens is antialiased by *Smooth* scaling.",
        &[],
    ),
    (
        "out-compsizefields",
        "Composition size",
        "Sets the width and height in pixels, 1 to 8192 a side.",
        &[("Drag", "Change"), ("Click", "Type"), ("Double-click", "Reset")],
    ),
    (
        "out-framerate",
        "Frame rate",
        "Sets the most new pictures a second; a slower display shows fewer. Match the projectors’ refresh.",
        &[],
    ),
    ("out-background", "Background", "Fills where no layer draws, behind every layer.", &[]),
    (
        "out-slicename",
        "Slice name",
        "Names the slice in the list, on the canvas and in *Edit on output*.",
        &[("Right-click", "Reset slice")],
    ),
    (
        "out-slicecolour",
        "Slice colour",
        "Sets its label colour: the swatch in the list and its outline on the canvas and in *Edit on output*.",
        &[],
    ),
    ("out-lock", "Lock", "Stops the slice moving or changing shape; its handles are hidden.", &[("⌘L", "Lock / unlock")]),
    (
        "out-copywarp",
        "Copy and paste warp",
        "Copies this slice’s corners and bend, to paste onto slices of the same shape, such as the other pillars.",
        &[("⌥⌘C", "Copy warp"), ("⌥⌘V", "Paste warp")],
    ),
    (
        "out-slicefit",
        "Fit composition",
        "Sets the corners to the largest box of the slice’s picture shape, centred. Bars at the sides, never a stretch.",
        &[],
    ),
    (
        "out-shape",
        "Shape",
        "Cuts an outline within the corners.\n- *Quad* the corners\n- *Triangle* three points\n- *Ellipse* inside the corners\n- \
         *Polygon* points you add and curve",
        &[],
    ),
    (
        "out-warppreset",
        "Warp preset",
        "Bends the mesh to a surface; the corners stay.\n- *Flat* no bend\n- *Cylinder* a column or curved wall\n- *Sphere* a \
         dome\n- *Corner* two walls meeting",
        &[],
    ),
    ("out-meshgrid", "Mesh grid", "Sets the grid cells across and down; more cells bend finer. A change resamples the bend.", &[]),
    (
        "out-source",
        "Source",
        "Picks the *Composition*, or one layer or group alone, so each surface plays its own content. *Input* cuts from it.",
        &[],
    ),
    (
        "out-rotateflip",
        "Rotate and flip",
        "Turns the input by 90° steps or mirrors it, for a projector hung upside down or a rear projection.",
        &[],
    ),
];
