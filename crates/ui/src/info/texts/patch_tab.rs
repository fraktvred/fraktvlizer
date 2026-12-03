//! The Patch workspace's Info View texts: the canvas, nodes, the inspector, the start page, Ask Agent.

use super::Text;

pub const TEXTS: &[Text] = &[
    // the bar over the canvas
    ("patch-pick", "Patch", "Picks the patch clip this workspace edits, or starts a new one.", &[]),
    (
        "patch-tidy",
        "Tidy",
        "Lines the selected nodes up left to right along their wires; with none selected, the whole patch.",
        &[("L", "Tidy"), ("⌘A", "Select all")],
    ),
    (
        "patch-mutate",
        "Mutate patch",
        "Nudges every value a little at random. Values shown in Perform stay, unless all are.",
        &[("⇧⌘R", "Mutate"), ("⌘Z", "Undo")],
    ),
    (
        "patch-compiles",
        "Compiles",
        "Shows the patch is valid and plays. After an edit that breaks it, the clip keeps the last version that compiled.",
        &[],
    ),
    ("patch-failing", "Does not compile", "Marks the node at fault red. The clip keeps playing the last version that compiled.", &[]),
    // the canvas and its nodes
    (
        "patch-wire",
        "Wire",
        "Carries a picture from one node into another node’s input.",
        &[("Drop node", "Insert"), ("Right-click", "Menu")],
    ),
    (
        "patch-canvas",
        "Patch canvas",
        "Holds the graph, which compiles to one shader and plays live.",
        &[
            ("Drag", "Box select"),
            ("Space Drag", "Pan"),
            ("⌘ Scroll", "Zoom"),
            ("Double-click", "Add node"),
            ("Right-click", "Add node here"),
        ],
    ),
    (
        "patch-output-node",
        "Output node",
        "Draws the patch’s picture. A patch has exactly one; it cannot be deleted.",
        &[("Drag from input", "Add what feeds it")],
    ),
    (
        "patch-bypass",
        "Bypass",
        "Skips this node: its input passes straight through; wires and values stay.",
        &[("Click", "Bypass"), ("⌘B", "Bypass picked")],
    ),
    (
        "patch-solo",
        "Solo in monitor",
        "Shows this node’s picture in the monitor instead of the whole patch. The output is not affected.",
        &[("Click", "Solo"), ("Esc", "End solo")],
    ),
    (
        "patch-node-preview",
        "Node preview",
        "Shows what this node draws, live. Small and slower than the show, so it never costs the output frames.",
        &[],
    ),
    (
        "patch-input",
        "Input",
        "Takes the picture of the wire dropped on it.",
        &[("Click wired", "Unwire"), ("Drag wired", "Move wire"), ("Drag empty", "Pick source")],
    ),
    ("patch-out", "Output", "Sends this node’s picture on.", &[("Drag", "Wire"), ("Drag to empty", "Find next node")]),
    (
        "patch-node-value",
        "Value on the node",
        "Sets one of the node’s main values, as in the inspector. A parameter’s *Show on node* picks which, two at most.",
        &[("Drag", "Change"), ("⇧ Drag", "Fine"), ("Double-click", "Reset")],
    ),
    ("patch-view", "View", "Fits every node in view, or zooms; the percentage can be typed.", &[("F", "Fit"), ("⌘0", "100%")]),
    // the inspector
    ("patch-video", "Video", "Picks a video file. It plays from its start when the clip launches.", &[]),
    ("patch-picture", "Picture", "Picks a picture file: png or jpg.", &[]),
    ("patch-folder", "Folder", "Picks a folder. Its pictures show by name, the next every *Every* beats.", &[]),
    ("patch-object", "3D source", "Picks which of the show’s 3D sources the node draws, with its presets. Made in the 3D tab.", &[]),
    ("patch-ask", "Ask Agent", "Opens a bar above the code to have the Agent rewrite it. The show keeps the old code until *Keep*.", &[]),
    (
        "patch-snippets",
        "Snippets",
        "Adds ready-made WGSL: uv, beat, audio bands, noise, rotate, palette, shapes. A function the code has is not added twice.",
        &[],
    ),
    (
        "patch-code",
        "Shader code",
        "Recompiles as you type; each uniform line becomes a parameter. While it fails, the clip plays the last version that compiled.",
        &[],
    ),
    (
        "patch-monitor",
        "Monitor",
        "Picks what the monitor shows. A node’s eye narrows it to that node.\n- *Program* the output\n- *This patch* the patch \
         alone, even when not playing",
        &[],
    ),
    ("patch-end-solo", "End solo", "Shows the whole patch in the monitor again.", &[("Esc", "End solo")]),
    (
        "patch-monitor-solo",
        "Monitor (solo)",
        "Shows this alone, to see what reaches the next node. The output is not affected.",
        &[("×", "End solo")],
    ),
    (
        "patch-dice",
        "Dice",
        "Sets this node’s parameters to random values within their ranges. Ones shown in Perform stay, unless all are.",
        &[("⌘R", "Dice"), ("⌘Z", "Undo")],
    ),
    ("patch-node-name", "Name", "Names this node in the editor and its sliders in Perform. Empty: its kind’s name.", &[]),
    ("patch-ramp-bar", "Ramp", "Shows the colours from black on the left to white on the right.", &[("Double-click", "Add a stop")]),
    (
        "patch-ramp-stop",
        "Stop",
        "Picks this stop; drag it to move its colour along the ramp.",
        &[("Drag", "Move"), ("Right-click", "Remove")],
    ),
    ("patch-ramp-add", "Add stop", "Adds a stop halfway to the next, in the colour already there.", &[]),
    ("patch-ramp-remove", "Remove", "Takes the picked stop off the ramp. A ramp keeps two.", &[]),
    ("patch-ramp-flip", "Flip", "Turns the ramp round: each stop to the other end.", &[]),
    ("patch-ramp-colour", "Stop colour", "Sets the picked stop's colour.", &[]),
    ("patch-words", "Words", "Sets what the node writes, one line per row, white on black. Letters past Latin-1 show as ?.", &[]),
    (
        "patch-expose",
        "Show in Perform",
        "Makes this parameter a slider on the clip in Perform, where it can be mapped to a controller.",
        &[],
    ),
    (
        "patch-exposed",
        "Shown in Perform",
        "Plays this parameter as a slider on the clip in Perform, where it can be mapped to a controller.",
        &[("Double-click", "Rename")],
    ),
    // Ask Agent's bar
    (
        "patch-ask-field",
        "Ask Agent",
        "Asks the Agent to rewrite the code as you say. The monitor plays the rewrite; the show keeps the old code until *Keep*.",
        &[("↵", "Ask")],
    ),
    ("patch-ask-stop", "Stop", "Drops this request unanswered. The code stays as it is.", &[]),
    ("patch-ask-retry", "Try again", "Sends the same request again.", &[]),
    ("patch-ask-keep", "Keep", "Puts the Agent’s version into the show.", &[]),
    ("patch-ask-discard", "Discard", "Drops the Agent’s version. The code stays as it was.", &[]),
    // the start page and the library
    ("patch-start-blank", "Start blank", "Opens the empty canvas with only the Output node.", &[]),
    ("patch-find-generator", "Search", "Finds generators by name in every folder.", &[]),
    (
        "patch-find-node",
        "Find a node",
        "Filters the library. The first match goes in after the picked node.",
        &[("/", "Focus"), ("↵", "Add")],
    ),
    (
        "patch-library-tabs",
        "Library",
        "- *Sources* generators, live pictures, text, shader\n- *Effects* change a picture\n- *Tools* operators and fields",
        &[],
    ),
];
