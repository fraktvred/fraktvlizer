//! The Capture workspace's Info View texts: takes, the replay buffer, stills, the frame.

use super::Text;

pub const TEXTS: &[Text] = &[
    // the canvas and its toolbar
    (
        "cap-hide-outside",
        "Hide outside",
        "Blacks out what the file leaves out; the file stays the same. Off while the frame fills the composition.",
        &[],
    ),
    (
        "cap-frame",
        "Frame",
        "Marks what the file holds: the largest of its aspect that fits the composition. It only moves, never scales.",
        &[("Drag", "Move"), ("Arrows", "Nudge 1 px"), ("⇧ Arrows", "10 px")],
    ),
    // the take bar
    ("cap-take-time", "Take time", "Shows how long the take has run, against its limit: an hour, or a timed take's length.", &[]),
    ("cap-still", "Still", "Saves this frame as a PNG, through the frame or the whole composition, as *Stills* says.", &[("F10", "Still")]),
    ("cap-copy", "Copy", "Copies this frame to the clipboard, through the frame or the whole composition, as *Stills* says.", &[]),
    // the settings column
    (
        "cap-rotate",
        "Rotate",
        "Turns the composition a quarter turn before framing, so a 16:9 show fills a 9:16 Reel whole. Only the files turn.",
        &[],
    ),
    (
        "cap-format",
        "Format",
        "Sets the file type. *Last* always saves H.264.\n- *H.264 MP4* posts as it is\n- *ProRes MOV* big, edits well\n\
         - *HAP MOV* plays back as a clip in VJ software",
        &[],
    ),
    ("cap-quality", "Quality", "Sets how much the file keeps: a bit rate for H.264, a profile for ProRes and HAP.", &[]),
    (
        "cap-resolution",
        "Resolution",
        "Sets the file's size at the frame's aspect. Never bigger than *Frame's own size*: scaling up only blurs.",
        &[],
    ),
    (
        "cap-size",
        "Resolution",
        "Sets the file's size in pixels; the frame takes its aspect. Never bigger than the frame's own pixels.",
        &[],
    ),
    (
        "cap-fps",
        "Frame rate",
        "Sets frames a second in the file: 30 for social posts, 60 for fast motion. Takes keep time with their sound.",
        &[],
    ),
    (
        "cap-buffer",
        "Replay buffer",
        "Keeps the last minute encoded, so *Last* can save what already played. Costs some GPU, processor and up to 100 MB of disk.",
        &[],
    ),
    (
        "cap-stills",
        "Stills",
        "Sets what a still saves.\n- *Through frame* the frame, at the video's resolution\n\
         - *Composition* the whole picture, turned with Rotate",
        &[],
    ),
    (
        "cap-still-scale",
        "Still size",
        "Renders stills and *Copy* at 1.5× or 2× the composition, so they come out sharper. Lands about half a second later.",
        &[],
    ),
    (
        "cap-gif",
        "GIF",
        "Makes a GIF of *Next* and *Last* 15 s and 30 s, for a chat. No sound; 60 s gets none.\n\
         - *Also as GIF* beside the video\n- *GIF only* in place of the video",
        &[],
    ),
    ("cap-gif-size", "GIF size", "Sets the GIF's pixels and frame rate. Medium is about twice Small's file, Large three times.", &[]),
    (
        "cap-loop",
        "Loop",
        "Cuts *Next* and *Last* where the picture comes back round, so the file loops. No sound; a GIF is made of the loop.\n\
         - *Also as loop* beside the video\n- *Loop only* in place of the video",
        &[],
    ),
    (
        "cap-loop-smooth",
        "Smooth the seam",
        "Blends a loop's last 0.1 s into the frames before its start, where the seam is not already clean.",
        &[],
    ),
    (
        "cap-loop-file",
        "Make a loop of a video",
        "Finds the longest clean loop in a video file and saves it beside the file, in *Format* at *Quality*.",
        &[],
    ),
    ("cap-folder", "Folder", "Picks where every take and still goes. Files are named by the show, the date and the time.", &[]),
    ("cap-show-folder", "Show folder", "Opens the takes' folder in the file browser.", &[]),
];
