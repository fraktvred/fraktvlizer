//! Each 3D preset's values (`PRESETS`, Post rows aside: they are effects), one line a value in its `params` order.

pub(super) const TEXTS: &[(&str, &[&str])] = &[
    (
        "Spin",
        &[
            "How long a full turn takes at Amount 0.5.",
            "How fast it turns: 0 is still, 1 twice as fast as 0.5.",
            "Which line it turns round: up, across or toward you.",
            "How quickly it turns past its back: 0 evenly, 1 a flash.",
        ],
    ),
    (
        "Clip",
        &[
            "How long one pass of the animation is stretched to.",
            "Where in the animation each bar begins.",
            "Picks one of the file's animations.",
        ],
    ),
    (
        "Pulse",
        &[
            "How often it jumps bigger, on the beat.",
            "How much bigger it jumps; 0 keeps its size.",
            "How quickly it eases back to its size.",
            "Grows it along the Axis only, thinner across; 0 grows it evenly.",
            "Which line Stretch grows it along.",
        ],
    ),
    (
        "Orbit",
        &[
            "How long one trip round the circle takes.",
            "How wide the circle is; 0 keeps it in place.",
            "Leans the circle from lying flat toward facing you.",
            "Bends the circle into a figure of eight.",
        ],
    ),
    ("Wobble", &["How long one rock there and back takes.", "How far it leans; 0 keeps it still.", "Which line it rocks round."]),
    ("Breathe", &["How long one breath in and out takes.", "How much it grows; 0 keeps its size."]),
    (
        "Twist",
        &[
            "How far one end turns against the other.",
            "Which line it wrings round.",
            "Gathers the turning near Centre; 0 spreads it end to end.",
            "Where along the Axis the turning gathers.",
        ],
    ),
    (
        "Explode",
        &[
            "How far the faces fly out; a finely made object's fly less far.",
            "How much each shard turns as it flies.",
            "Makes some faces fly further than others.",
            "Bends their flight down, like a fountain.",
        ],
    ),
    (
        "Bend",
        &["How far it curves: a quarter circle at 0.5, a half at 1.", "Which line it curves along.", "Where along the Axis the arc sits."],
    ),
    (
        "Noise",
        &[
            "How deep the lumps are; 0 leaves the surface smooth.",
            "Makes the lumps smaller and more.",
            "How long the lumps take to drift round and back.",
        ],
    ),
    ("Melt", &["How far it sags; at 1 it pools flat on the floor.", "How far the pool runs out."]),
    (
        "Squeeze",
        &["How thin the waist pinches; both ends keep their size.", "Which line it pinches along.", "Where along the Axis the waist is."],
    ),
    ("Taper", &["How narrow one end gets: down to a point at 1.", "Which line it narrows along."]),
    (
        "Ring",
        &[
            "How many copies stand round the circle.",
            "How wide the circle is.",
            "Rotates the whole ring.",
            "Spreads the motion above round the ring; 0 moves as one.",
            "Lifts each copy a step above the one before, into a helix.",
            "Makes each copy smaller than the one before, into a spiral.",
        ],
    ),
    (
        "Grid",
        &[
            "How many copies along each row and column.",
            "How far apart the copies stand.",
            "How many layers stand one behind another.",
            "Spreads the motion above over the grid; 0 moves as one.",
        ],
    ),
    (
        "Scatter",
        &[
            "How many copies are strewn.",
            "How wide the cloud is.",
            "Picks the scatter: the same value always gives the same one.",
            "Spreads the motion above among them; 0 moves as one.",
        ],
    ),
    (
        "Trail",
        &[
            "How many ghost copies follow.",
            "How far back each ghost lies, up to 2 beats.",
            "How quickly the older ghosts die out.",
            "Moves each ghost further on through the motion above.",
            "Makes the older ghosts smaller, a comet's tail.",
            "Above 0.5 lifts the older ghosts like smoke; below sinks them.",
        ],
    ),
    (
        "Wireframe",
        &[
            "How thick the edges are drawn.",
            "Tints the edges; 0 is white.",
            "Breaks the edges into moving runs; 0 draws them whole.",
            "How long the runs take to move on by one run's length.",
            "Dims the edges at the back, so it reads as a solid.",
        ],
    ),
    ("Chrome", &["Blurs the reflection.", "Tints the metal; 0 is plain silver.", "Gives the edges an oil-slick film; needs a Colour."]),
    (
        "Particles",
        &[
            "How many dots there are.",
            "How big the dots are, in mixed sizes round it.",
            "How wide each dot's halo is.",
            "Tints the dots, running across the object; 0 is white.",
            "Share of dots that lift off like sparks, born again every 4 beats.",
        ],
    ),
    ("Points", &["How wide each dot is.", "Tints the dots; 0 is white.", "How many dots; 0 puts one on each corner, the cheapest."]),
    (
        "Toon",
        &[
            "How many flat steps of light and shade.",
            "How wide the dark line round the object is.",
            "Tints the object; 0 is white.",
            "Colours the outline so it shows on black; 0 is black.",
        ],
    ),
    (
        "Hologram",
        &[
            "How many scan rows cross the object.",
            "How long the rows take to drift up the object.",
            "Tints the rows; 0 is white.",
            "Knocks bands sideways on each beat, more and further as it rises.",
        ],
    ),
    ("Studio", &["How bright the light is.", "Swings the light round the object.", "Tints the light; 0 is white."]),
    ("Neon rim", &["How bright the rim is.", "How wide the edge of light is.", "Tints the light; 0 is white."]),
    (
        "Beads",
        &[
            "How much of the object the patch covers.",
            "How big the balls are.",
            "How far the patch wanders round the object over 32 beats.",
            "Tints the balls; 0 is white.",
            "How far apart the balls sit.",
            "Shows the plain white object under the balls; 0 hides it.",
        ],
    ),
    (
        "Voxels",
        &[
            "How big the cubes are: a fine scan at 0, a few big blocks at 1.",
            "How much space is left between the cubes.",
            "Tints the cubes; 0 is white.",
            "Stacks the cubes up over that time; Off shows all.",
        ],
    ),
    (
        "Strobe",
        &[
            "How often it flashes; slowed at a fast tempo to keep to 3 a second.",
            "How long each flash lasts.",
            "How bright each flash is.",
            "Tints the flashes; 0 is white.",
        ],
    ),
    ("Backlit", &["How bright the light is.", "How far the light wraps round the edge.", "Tints the light; 0 is white."]),
    ("Beam", &["How long one sweep across takes.", "How wide the spot is.", "How bright the spot is.", "Tints the light; 0 is white."]),
    (
        "Wave",
        &[
            "How far the band pushes the surface out.",
            "How often a band starts, on the beat.",
            "How wide the band is.",
            "Which way the band travels.",
        ],
    ),
    (
        "Turbulence",
        &[
            "How far the eddies carry the surface.",
            "Makes the eddies smaller and more.",
            "How long the flow takes to come round to where it was.",
        ],
    ),
    ("Roll", &["How often it tips over, landing square on the beat.", "How much of the gap the turn takes; small is a snap."]),
    (
        "Duo",
        &[
            "How long the lights take to go once round.",
            "How bright the lights are.",
            "Tints the first light; 0 is white.",
            "Moves the other light's colour round the wheel from the first's.",
        ],
    ),
    ("Tumble", &["How long the axis takes to wander round.", "How fast it turns: a full turn a bar at 1, still at 0."]),
    ("Stutter", &["How long each pose is held.", "How much of the motion is stepped; 0 is smooth."]),
    ("Shake", &["How often it shakes, on the beat.", "How hard it shakes; 0 keeps it still.", "How quickly the tremor dies away."]),
    (
        "Burst",
        &[
            "How often it bursts, on the beat.",
            "How far the faces fly.",
            "How much each shard turns as it flies.",
            "How quickly the faces come back together.",
            "Bends their flight down, like a fountain.",
        ],
    ),
    (
        "Slices",
        &[
            "How far the slabs slide sideways.",
            "Which way the slabs are cut across.",
            "How many slabs it is cut into.",
            "How often a new pattern comes; held between.",
        ],
    ),
    (
        "Tunnel",
        &[
            "How many copies line the spiral.",
            "How often the copies move one place closer.",
            "How wide the spiral is.",
            "Spreads the motion above down the line; 0 moves as one.",
        ],
    ),
    (
        "Mirrors",
        &[
            "How many copies, in mirrored pairs.",
            "How far the copies move out from the middle.",
            "Rotates the whole star.",
            "Spreads the motion above round them; 0 moves as one.",
        ],
    ),
    (
        "Dissolve",
        &[
            "How much is eaten away; all of it at 1.",
            "Makes the holes smaller and more.",
            "How wide the glowing rim is.",
            "Tints the rim; 0 is white.",
            "How far the holes crawl over 32 beats; still at 0.",
        ],
    ),
    ("X-ray", &["Makes the glow thinner and sharper.", "Lights the faces turned toward you.", "Tints the glow; 0 is white."]),
    (
        "Ripple",
        &[
            "How far the waves push the surface.",
            "How many waves are stacked up the object.",
            "Swirls the bands round the object.",
            "How long the bands take to drift round once.",
        ],
    ),
    (
        "Iridescent",
        &[
            "Makes the bright rim thinner.",
            "Lays a fine grid over the surface.",
            "How far the colour runs round the wheel toward the rim.",
            "Tints the film; 0 is white.",
        ],
    ),
    (
        "Morph",
        &[
            "How far the points are pulled toward the other form.",
            "Which form the points are pulled toward.",
            "How often it snaps to the form, on the beat.",
            "0 holds it on the form; higher returns to the object quicker.",
        ],
    ),
    (
        "Swarm",
        &[
            "How wide each face's orbit is.",
            "Draws the faces together; at 1 they all leap out on the beat.",
            "How often they leap out when in step.",
        ],
    ),
    (
        "Equalizer",
        &[
            "How far a loud band pushes out.",
            "Which way runs from bass to highs.",
            "How much of the spectrum fits the height; 0 is bass only.",
            "Blurs neighbouring heights together.",
        ],
    ),
    (
        "Magnet",
        &[
            "How far the surface is drawn toward the magnet, never past it.",
            "How far from the magnet the surface feels it.",
            "How long the magnet takes to circle once.",
            "1 draws the surface in, 0 drives it away, 0.5 neither.",
        ],
    ),
    (
        "Impact",
        &[
            "How high the ripples are.",
            "How often it strikes, on the beat.",
            "How wide the ring of ripples is.",
            "How quickly the ripples die away.",
        ],
    ),
    (
        "Blow away",
        &[
            "How far the pieces are blown.",
            "How long one sweep and return takes.",
            "Which way the front sweeps.",
            "How much the pieces curl in eddies.",
        ],
    ),
];
