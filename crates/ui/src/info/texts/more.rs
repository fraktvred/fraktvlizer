//! Info View texts that were written inline beside their controls in Perform's other panels (text clips,
//! the deck, transport, the top and status bars), the Agent chat, the media manager and shared widgets.

use super::Text;

pub const TEXTS: &[Text] = &[
    // the deck
    ("more-new-deck", "New deck", "Adds an empty deck and shows it. Decks share their layers and groups; what plays keeps playing.", &[]),
    ("more-add-column", "Add column", "Adds an empty column at the end.", &[("Right-click a number", "Insert, duplicate, delete")]),
    ("more-solo-group", "Solo group", "Shows only soloed groups and layers; the others stop drawing but keep their clips.", &[]),
    ("more-bypass-group", "Bypass group", "Hides the whole group from the output; its clips keep playing.", &[]),
    ("more-frame-rate", "Frame rate", "Sets the most frames a second the output draws. A slower display sets its own pace.", &[]),
    ("more-background", "Background", "Sets the colour where no layer draws.", &[]),
    // the dock's lights row
    (
        "more-lights-master",
        "Lights master",
        "Sets how bright every DMX light is, after Trim. The lamp is lit while sending, orange while Dark or Blackout holds them.",
        &[("Drag", "Change"), ("Double-click", "Full")],
    ),
    ("more-dark", "Dark", "Takes the lights out and leaves the screens. Blackout takes both.", &[("⇧B", "Toggle")]),
    // the large Program and the panels under the deck (view/dock.rs)
    (
        "program-large",
        "Large Program",
        "Shows Program under the deck, lit while it is there. Click again to put it back.",
        &[("Click", "Toggle")],
    ),
    (
        "program-seam",
        "Program height",
        "Sizes the large Program. The deck above scrolls when it gets short.",
        &[("Drag", "Resize"), ("Double-click", "Reset")],
    ),
    // the patch pane there (patch/pane.rs)
    (
        "under-tabs",
        "Under the deck",
        "Picks what shows here. With *Patch*, Program moves to the side column.\n- *Program* the output, large\n\
         - *Patch* the picked clip’s nodes",
        &[],
    ),
    (
        "patch-seam",
        "Patch height",
        "Sizes the patch. The deck above scrolls when it gets short.",
        &[("Drag", "Resize"), ("Double-click", "Reset")],
    ),
    ("patch-hide", "Hide the patch", "Gives its room back to the deck. The icon under Program brings Program there.", &[]),
    ("patch-expand", "Open in the Patch tab", "Shows this patch in the whole window, with the node library beside it.", &[]),
    (
        "patch-add-node",
        "Add node",
        "Opens the node search. The node goes in after the picked one.",
        &[("Double-click the patch", "Add there")],
    ),
    (
        "panels-fold",
        "Audio and Composition",
        "Folds both panels to one line, or brings them back. The large Program takes the room.",
        &[("Click", "Hide / show")],
    ),
    // floating monitors (floating.rs)
    (
        "float-open",
        "Open in a window",
        "Opens this monitor in a window of its own, for another display. Lit while one is open.",
        &[("Click", "Open or close")],
    ),
    (
        "float-strip",
        "Floating monitor",
        "Moves the window. Every edge resizes it; the strip fades when the pointer leaves.",
        &[("Drag", "Move"), ("Right-click picture", "More")],
    ),
    ("float-zoom", "Zoom", "The picture's pixels for each pixel of the composition. 100% is 1:1.", &[]),
    ("float-view", "Shows", "Picks what this window shows: *Program* or *Preview*.", &[]),
    (
        "float-full",
        "Full screen",
        "Fills the display this window is on. Off puts it back where it was.",
        &[("Double-click strip", "Toggle")],
    ),
    ("float-top", "On top", "Keeps this window above the others, the control window too.", &[]),
    ("float-close", "Close", "Closes this window. The monitor stays in Perform and the output stays as it is.", &[]),
    // the top and status bars
    ("more-recording", "Recording", "Shows that a take is running.", &[("Click", "Go to Capture")]),
    ("more-recording-chip", "Recording", "Stops the take that is running.", &[("Click", "Stop"), ("F9", "Stop")]),
    (
        "more-editing-chip",
        "Editing on output",
        "Hides the handles and outlines showing on the output.",
        &[("Click", "Hide"), ("⌘E", "Toggle")],
    ),
    (
        "more-strobe-chip",
        "Strobe",
        "Flashes every output with the beat, by hand or Autopilot's on a drop.",
        &[("Click", "Turn off"), ("S", "Toggle")],
    ),
    ("more-flash-chip", "Flash", "Every output and the lights show the strobe's colour while it is held.", &[("Click", "Let go")]),
    ("more-freeze-chip", "Frozen", "Every output holds its last picture. Blackout still goes black.", &[("Click", "Play on")]),
    (
        "more-show-mode",
        "Show mode",
        "Locks the output setup for the gig until *Show mode* in Output is off. Perform, mappings and *Blackout* work as usual.",
        &[],
    ),
    // a shape clip
    (
        "more-shape-effect",
        "Shape effect",
        "Sets what the lit slice does.\n- *Chase*, *Gap* only it shows, or goes dark\n- *Outline*, *Trace*, *Dashes* run round borders\n\
         - *Fill* makes it white\n- *Strobe*, *Pulse*, *Flash* all at once",
        &[],
    ),
    (
        "more-slice-group",
        "Slice group",
        "Picks the slices it runs on: a slice group made in Output, or every slice.",
        &[("⌘G in Output", "Group slices")],
    ),
    (
        "more-shape-order",
        "Order",
        "Sets which slice comes next; for *Trace* and *Dashes*, which way round the border.\n- *Forward* in Output's list order\n\
         - *Backward* the other way\n- *Bounce* there and back\n- *Random* any slice",
        &[],
    ),
    (
        "more-shape-step",
        "Step",
        "Sets the beats each slice stays lit; for *Strobe*, *Pulse* and *Flash* the beats between flashes, a lap for *Trace*, a \
         dash for *Dashes*.",
        &[("Double-click", "1 beat")],
    ),
    // a video clip's transport
    (
        "more-direction",
        "Direction",
        "Sets which way the clip plays.\n- *Reverse* backwards\n- *Forward* forwards\n- *Ping-pong* forwards, then back",
        &[],
    ),
    (
        "more-speed",
        "Speed",
        "Sets how fast the clip plays; 1× is the file's own speed. Ignored while *BPM sync* is on.",
        &[("Double-click", "1×")],
    ),
    (
        "more-at-end",
        "At end",
        "Sets what a pass does at the out point.\n- *Loop* starts it again\n- *Hold* keeps the last frame\n\
         - *Stop* stops the layer, with its transition",
        &[],
    ),
    (
        "more-bpm-sync",
        "BPM sync",
        "Stretches one pass from in to out over a number of bars, so the clip stays on the beat when the tempo changes.",
        &[],
    ),
    ("more-loop-length", "Loop length", "Sets how many bars one pass takes while *BPM sync* is on.", &[]),
    ("more-in-point", "In point", "Sets where each pass starts.", &[("Double-click", "Start of the file")]),
    ("more-out-point", "Out point", "Sets where each pass ends.", &[("Double-click", "End of the file")]),
    (
        "more-scrub",
        "Scrub strip",
        "Shows the clip's time: white handles the in and out points, orange the cue points, the coloured line where it plays.",
        &[("Drag handle", "In / out"), ("Click or drag", "Jump")],
    ),
    // a text clip
    (
        "more-text",
        "Text",
        "Sets the words it draws, one line per row. {time} shows the local time, {left} the time left until *Until*, {bpm} the tempo.",
        &[],
    ),
    ("more-text-look", "Look", "Sets font, size, colour and this source's effects at once. The words and effects you added stay.", &[]),
    ("more-logo-kind", "Logo look", "Animates the picture as a logo. Works best on a PNG with a see-through background.", &[]),
    ("more-logo-look", "How loud", "Sets this look's effects at once, a dark logo on a light ground. Effects you added stay.", &[]),
    ("more-until", "Until", "Sets the local time {left} counts down to, as HH:MM. Once passed it shows 0:00.", &[]),
    (
        "more-font",
        "Font",
        "Picks a bundled font or a font file of yours. *Collect into show folder* in Media brings the file along with the show.",
        &[],
    ),
    ("more-align", "Align", "Lines the rows up with each other, and sets which edge of the text sits on *X*.", &[]),
    ("more-text-swatch", "Colour", "Colours the text with this swatch.", &[]),
    ("more-text-colour", "Pick colour", "Picks any colour for the text; a modulator or a control can move it.", &[]),
    ("more-text-move", "Move", "Keeps the text still, or scrolls it across the picture left, right, up or down, once per *Every*.", &[]),
    ("more-text-every", "Every", "Sets how many beats one scroll across the picture takes.", &[("Double-click", "4 beats")]),
    (
        "more-advance",
        "Advance",
        "Sets what shows.\n- *All lines* every line at once\n- *Line a beat*, *Line a bar* one line at a time\n\
         - *Word a beat*, *Word a bar* one word at a time",
        &[],
    ),
    ("more-flash", "Flash", "Flashes the text bright on each beat or bar, fading until the next. *Off* keeps it steady.", &[]),
    // modulation and envelopes
    (
        "more-envelope-start",
        "Envelope start",
        "Sets what starts it. A *Gate* is mapped in Control.\n- *Kick* every kick, letting go after the decay\n\
         - *Gate* a mapped pad or key: rises, holds, lets go",
        &[],
    ),
    (
        "more-mod-source",
        "Modulation source",
        "Picks what moves this value.\n- *LFO* a wave in time with the tempo\n- *Random* steps, noise or loops\n\
         - *Sound* Bass, Mid, High, Kick or Hats\n- *Envelope* rises and falls on a kick or a held pad",
        &[],
    ),
    (
        "more-mod-amount",
        "Modulation amount",
        "Sets how far the modulator moves the value: up (+) or down (−).",
        &[("Double-click", "Reset")],
    ),
    (
        "more-mod-gate",
        "Modulation gate",
        "Sets how loud the sound must get to move the value: up, only the hits come through. At 0 every bit of the band moves it.",
        &[("Double-click", "Reset")],
    ),
    (
        "more-random",
        "Glide",
        "Sets how much of each step slides into the next value. At 0% it holds, then jumps.",
        &[("Double-click", "Reset")],
    ),
    (
        "mod-add",
        "Add modulator",
        "Puts another modulator on this value, up to four in all, so an LFO, Random and a sound can work together.",
        &[],
    ),
    (
        "mod-mix",
        "Mix",
        "Sets how this modulator joins those above it.\n- *Add* moves the value as well\n- *Multiply* scales what those above do",
        &[],
    ),
    (
        "random-type",
        "Random type",
        "Picks the kind of random.\n- *S&H* a new value each step\n- *Perlin* smooth noise\n- *Loop* a pattern that repeats and mutates\n\
         - *Attractor* a chaotic orbit\n- *Bernoulli* full or nothing, by chance",
        &[],
    ),
    ("random-every", "Random rate", "Sets how long one step or swing takes, in beats, so it follows the tempo.", &[]),
    ("random-octaves", "Octaves", "Sets how many layers of finer, faster noise are added up. At 1 it only drifts.", &[]),
    ("random-roughness", "Roughness", "Sets how strong each finer layer of noise is. At 0% only the slow one is left.", &[]),
    ("random-steps", "Loop steps", "Sets how many random values the loop has before it repeats.", &[]),
    (
        "random-lock",
        "Loop lock",
        "Sets how much the loop stays the same. 100% repeats the pattern playing now, 0% draws every step anew.",
        &[],
    ),
    (
        "random-system",
        "Attractor",
        "Picks the chaotic system.\n- *Lorenz* circles one side, then flips over\n- *Rössler* an even swing with bursts\n\
         - *Thomas* a slow, smooth wander",
        &[],
    ),
    ("random-axis", "Axis", "Picks which side of the orbit moves the value. Rössler's Z rests low and spikes.", &[]),
    ("random-chance", "Chance", "Sets how likely each step is to be full instead of nothing.", &[]),
    ("more-lfo-shape", "LFO shape", "Picks the wave the LFO follows, once per swing; the lit one is in use.", &[]),
    ("more-lfo-rate", "LFO rate", "Sets how long one swing takes, in beats, so it follows the tempo.", &[]),
    ("more-hex", "Hex", "Sets the colour from six hex digits, as #9045FA. Modulations run on from it.", &[("↵", "Take it")]),
    // the Agent chat
    (
        "more-new-chat",
        "New chat",
        "Starts over: the agent forgets the conversation. Changes waiting for *Keep* are dropped; kept ones stay.",
        &[],
    ),
    (
        "more-ask",
        "Ask the agent",
        "Sends what you want changed; changes wait for *Keep*. It sees the program picture (Settings › Agent) and uses Claude \
         Code's login.",
        &[("↵", "Send"), ("⇧↵", "New line")],
    ),
    ("more-keep", "Keep", "Puts the agent's changes into the show; your edits made meanwhile stay. *Undo* takes them back.", &[]),
    ("more-discard", "Discard", "Drops the agent's changes; the show stays as it is.", &[]),
    ("more-agent-undo", "Undo", "Takes back what *Keep* changed; edits made since stay. Offered until the next request.", &[]),
    // the browser and the media manager
    ("more-unfold-all", "Unfold all", "Unfolds every folder of the browser.", &[("⌥-click a folder", "Fold or unfold all")]),
    ("more-fold-all", "Fold all", "Folds every folder of the browser.", &[("⌥-click a folder", "Fold or unfold all")]),
    (
        "more-search",
        "Search",
        "Finds sources, effects, media and favourites in every tab, by name or folder; letters in order are enough.",
        &[("/", "Search")],
    ),
    ("more-add-files", "Add files", "Adds video files to the show's media. Dropping files on the window does the same.", &[]),
    (
        "more-media-manager",
        "Media manager",
        "Lists every file the show uses and which are missing. *Search folder…* finds the missing ones.",
        &[("⇧⌘M", "Show or hide")],
    ),
    (
        "more-search-folder",
        "Search folder",
        "Finds missing files by name anywhere below a folder you pick and relinks the clips that use them.",
        &[],
    ),
    (
        "more-collect",
        "Collect into show folder",
        "Copies every file the clips use into a media folder beside the show file and relinks them, so the show travels as one \
         folder.",
        &[],
    ),
    (
        "more-package-show",
        "Show file",
        "Packs the show as it is now, unsaved changes too, naming its media folder's files relative to it.",
        &[],
    ),
    ("more-package-media", "Media folder", "Packs the media folder beside the show file, and the three.js scenes the show plays.", &[]),
    ("more-package-go", "Package", "Asks where to save the zip, then writes it. Everything in it sits in one folder.", &[]),
    ("more-relink", "Relink", "Points every clip that uses this file at one you pick.", &[]),
    (
        "more-remove-from-show",
        "Remove from show",
        "Empties every slot that plays this file, on every deck, and deletes a 3D source made from it.",
        &[("⌘Z in Perform", "Bring back")],
    ),
    // shared widgets
    ("more-clear", "Clear", "Empties the field.", &[]),
];
