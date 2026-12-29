//! Each effect's values, in `EFFECTS` order, one line a value in its `params` order.

pub(super) const TEXTS: &[(&str, &[&str])] = &[
    ("Invert", &["Fades from the picture (0) to its full negative (1); 0.5 is flat grey."]),
    (
        "Brightness / contrast",
        &["0 is black, the middle untouched, 1 twice as bright.", "Spreads or flattens the tones: 0 flat grey, the middle untouched."],
    ),
    ("Exposure", &["How far mid tones lift towards white; 0 changes nothing."]),
    (
        "Bloom",
        &[
            "How strong the glow is; 0 is off.",
            "Which parts glow: 0 all that is lit, 1 only past white (HDR).",
            "How far the halo reaches, from small to wide.",
        ],
    ),
    (
        "Star flare",
        &[
            "How strong the flares are; 0 is off.",
            "How bright a spot must be to flare; 1 only past white (HDR).",
            "How far the arms reach from each spot.",
            "How many arms each star has: 4, 6 or 8.",
            "Turns the star: 0 a +, 0.5 an X at 4 points.",
            "Stretches the arms on the beat; 0 no beat reaction.",
        ],
    ),
    ("HDR boost", &["How far bright parts go past white; 0 is off.", "How bright a part must be to be boosted; 0 all that is not black."]),
    ("Hue", &["Turns colours round the wheel; 0.5 gives the opposite."]),
    ("Kaleido", &["How many mirrored wedges, 2 to 24.", "Turns what the wedge shows; a whole turn over the range."]),
    ("Mirror", &["Which half lands on which."]),
    ("Pixelate", &["Block size: 0 about 200 rows, barely seen, 1 only 4 rows."]),
    (
        "LED screen",
        &[
            "How coarse the dots are, 480 to 60 rows.",
            "0 small dots with wide gaps, 1 dots touching.",
            "How far each dot's light spreads into the gaps; 0 none.",
            "Turns the dot grid against the picture; 0.5 is level.",
        ],
    ),
    (
        "RGB split",
        &[
            "How far red and blue pull apart, up to 5% of the width; 0 is off.",
            "Which way they pull apart, a whole turn; 0 is sideways.",
            "Straight splits along Angle, Twist turns them round the middle.",
            "How far the colours jump on the beat; 0 is off.",
            "How often the colours jump.",
        ],
    ),
    ("Tile", &["How many copies across: 0 one (off), 1 eight."]),
    (
        "Clone",
        &[
            "Where the copies sit: round a circle, along a line or in a grid.",
            "How many copies, 2 to 12; across and down in a grid.",
            "How far apart: 0 all on one spot, 1 at the frame's edges.",
            "Each copy's height: 0 a tenth of the frame, 1 the whole frame.",
            "Turns the whole arrangement, a whole turn over the range.",
            "How much of the ring the copies fill: 1 all round, 0.5 half.",
            "Shrinks each copy after the first; 0 all the same size.",
        ],
    ),
    (
        "Cube tiles",
        &[
            "How many tiles across, 1 to 16.",
            "Each cube's size: 1 fills its tile, lower leaves black gaps.",
            "Turns every cube round the X axis, a whole turn over the range.",
            "Turns every cube round the Y axis, a whole turn over the range.",
            "Turns every cube round the Z axis, a whole turn over the range.",
            "Turns each cube further than the last, a wave; 0 all alike.",
        ],
    ),
    (
        "Bendoscope",
        &[
            "How many mirrored wedges, 2 to 24.",
            "Curves the wedges into a spiral, more further out; 0 is straight.",
            "How often it repeats outwards: 0 once, 1 six times.",
            "Turns it round the centre, a whole turn over the range.",
        ],
    ),
    (
        "Displace",
        &[
            "How far bright parts push; 0 leaves it untouched.",
            "Which way it pushes: 0 right, 0.25 down, 0.5 left, 0.75 up.",
            "0 pushes each pixel on its own (torn), 1 by its area (soft, bent).",
            "On pushes the dark parts instead of the bright ones.",
        ],
    ),
    ("Dilate", &["How much bright lines thicken; 0 leaves the picture untouched.", "On thins bright lines away and grows the dark parts."]),
    (
        "Shifty",
        &[
            "How far bands slide, up to half the frame; 0 is off.",
            "How many bands, 2 to 32.",
            "How often the bands move on.",
            "Which way the bands slide.",
        ],
    ),
    (
        "RGB delay",
        &[
            "How far apart the colours are in time, up to a second; 0 is off.",
            "Red is now and blue lags, or blue is now and red lags.",
            "Sets the gap in beats instead of Delay.",
            "Later colours grow out from the middle, so still pictures fringe too.",
            "From three colours to a rainbow trail of eight moments.",
            "From the plain picture to the whole effect.",
        ],
    ),
    (
        "Time clone",
        &[
            "Where the copies sit: round a circle, along a line or in a grid.",
            "How many copies, 2 to 12; across and down in a grid.",
            "How far apart: 0 all on one spot, 1 at the frame's edges.",
            "Each copy's height: 0 a tenth of the frame, 1 the whole frame.",
            "How far back the last copy is: 0 all now, 1 about a second.",
            "Turns the whole arrangement, a whole turn over the range.",
            "How much of the ring the copies fill: 1 all round, 0.5 half.",
            "Shrinks each copy after the first; 0 all the same size.",
        ],
    ),
    ("Strobe", &["How often it flashes.", "How long the picture shows each flash: 1 always on, low short blips."]),
    (
        "Tunnel wrap",
        &[
            "Stretches the walls deeper.",
            "Spirals the walls; 0 is straight.",
            "How many mirrored copies of the picture round the tunnel, 1 to 8.",
            "The tunnel's shape: Round, or 3 to 11 sides.",
            "Curves the tunnel left or right like a bent pipe; 0.5 is straight.",
            "Curves the tunnel down or up like a bent pipe; 0.5 is straight.",
            "How far down it you see before black: 0 an eighth, 1 eight times.",
            "Size of the black far end: 0 a point, 1 most of the height.",
            "Raises boxes out of the walls; 0 leaves them flat.",
            "How fast it flies.",
            "Turns the tunnel round its axis, a whole turn over the range.",
        ],
    ),
    (
        "Transform 2D",
        &[
            "Moves the picture left or right; 1 is a whole frame.",
            "Moves the picture up or down; 1 is a whole frame down.",
            "How big the picture is; 1 is actual size, 0 gone.",
            "Turns the picture, in degrees; 0 is straight.",
            "Stretches the picture sideways; 1 leaves it as it is.",
            "Stretches the picture up and down; 1 leaves it as it is.",
            "The point it scales and turns about, left to right.",
            "The point it scales and turns about, top to bottom.",
        ],
    ),
    (
        "Zoom rotate",
        &[
            "0.5 is actual size, 1 four times closer, 0 a quarter.",
            "Turns the picture, a whole turn over the range; 0 is straight.",
            "Which point sits in the middle, left to right; 0.5 the centre.",
            "Which point sits in the middle, top to bottom; 0.5 the centre.",
        ],
    ),
    (
        "Scroll",
        &[
            "Slides the picture sideways, wrapping round; 0 is unmoved.",
            "Slides the picture up or down, wrapping round; 0 is unmoved.",
            "How far it steps sideways each beat; 0 and 1 show no jump.",
            "How far it steps up or down each beat; 0 and 1 show no jump.",
        ],
    ),
    (
        "Skew",
        &[
            "Slants it sideways: 0.5 straight, 0 and 1 a 45° slant.",
            "Slants it up and down: 0.5 straight, 0 and 1 a 45° slant.",
            "Winds the rows round the centre line; 0.5 is off.",
        ],
    ),
    (
        "Bulge",
        &[
            "Above 0.5 swells like a fisheye, below pinches; 0.5 is off.",
            "Size of the round area.",
            "Centre of the area, left to right; 0.5 the middle.",
            "Centre of the area, top to bottom; 0.5 the middle.",
        ],
    ),
    (
        "Swirl",
        &[
            "Twists one way above 0.5, the other below; 0.5 is off.",
            "Size of the round area.",
            "Centre of the area, left to right; 0.5 the middle.",
            "Centre of the area, top to bottom; 0.5 the middle.",
        ],
    ),
    (
        "Ripple",
        &[
            "How strong the waves are; 0 is off, above 0.7 harsh.",
            "Wavelength: 0 fine, 1 broad.",
            "Rings from the centre, or straight waves.",
            "Adds a push on every beat; 0 no beat reaction.",
        ],
    ),
    (
        "CRT",
        &[
            "Bulges the picture like tube glass, black corners; 0 is flat.",
            "Darkens the edges; 0 is off.",
            "Fine dark lines across: 0 off, 1 strong.",
        ],
    ),
    (
        "Polar",
        &[
            "Off bends rows into rings; on unrolls the centre into a band.",
            "How many mirrored copies round, 1 to 8.",
            "Spirals it; 0 is straight.",
        ],
    ),
    (
        "Droste",
        &[
            "Each copy's size against the one round it: 0 small, 1 close.",
            "How many spiral arms, 0 to 3.",
            "Nests the copies in circles or in frames.",
            "Flies into it, a copy every 4 bars up to every 2 beats; 0 still.",
        ],
    ),
    (
        "Ring spin",
        &[
            "How many rings, 2 to 20.",
            "How far neighbours turn apart: 0 none, 0.5 half a turn.",
            "Turns them on at every beat, up to a quarter turn; 0 still.",
        ],
    ),
    (
        "Hex kaleido",
        &[
            "How many hexagons across, 1 to 8.",
            "Turns what each cell shows, a whole turn over the range.",
            "How much of the picture a cell takes in: 0 a little, 1 more.",
        ],
    ),
    (
        "Tile spin",
        &[
            "How many rows of tiles, 2 to 16.",
            "The share of tiles turned by quarter turns; 0 none.",
            "The share of tiles flipped; 0 none.",
            "How often new tiles are picked, from never to every half beat.",
        ],
    ),
    (
        "Slices",
        &[
            "How many rows of cells, 3 to 15.",
            "How far the rows slide in their slow wave; 0 none.",
            "Share of cells turned a quarter, new each beat; 0 none.",
            "Jolts every row to its own place on the beat; 0 no beat reaction.",
        ],
    ),
    (
        "Shatter",
        &[
            "How many shards across, 3 to 16.",
            "How far shards slide; 0 none, above 0.6 harsh.",
            "How far shards turn; 0 none.",
            "How often new shards come, from never to every half beat.",
        ],
    ),
    (
        "Slice glitch",
        &[
            "How many bands, 4 to 60.",
            "How far bands are shoved, up to half the width; 0 is off.",
            "The share of bands shoved.",
            "How often new bands are picked.",
        ],
    ),
    (
        "Venetian",
        &[
            "How many slats, 2 to 32.",
            "0 flat (off), 0.5 edge-on so black, past it upside down.",
            "Turns each slat further than the last; 0 all alike.",
            "Lying slats or upright ones.",
        ],
    ),
    (
        "Halftone",
        &[
            "Dot size: 0 is 120 rows of dots, 1 only 12.",
            "0 white dots, 1 dots in the picture's own colours.",
            "Turns the grid of dots, up to 90°.",
        ],
    ),
    (
        "Fold",
        &[
            "How many times it folds, 1 to 7; more is busier.",
            "Turns each fold, up to half a turn.",
            "Grows each fold; higher zooms in further.",
            "Moves the fold point off the centre; 0 folds at the centre.",
        ],
    ),
    (
        "Plane",
        &[
            "How far the floor and ceiling reach towards the horizon.",
            "Moves along the floor; a Saw LFO on it makes it travel.",
            "Darkens towards the horizon; higher reaches further out.",
            "How bright the ceiling is: 1 full, 0 black.",
        ],
    ),
    (
        "Sphere",
        &[
            "The ball's size; 1 fills most of the height.",
            "Turns the ball about its axis; a Saw LFO keeps it turning.",
            "Leans the ball; 0.5 is upright.",
            "Darkens the ball's edge; 0 is flat.",
        ],
    ),
    (
        "Nest",
        &[
            "How many copies inside, 1 to 8.",
            "Each copy's size against the last: 0 half, 1 nearly the same.",
            "Turn per copy, up to a quarter turn; 0 none.",
            "A dark edge round each copy; 0 none.",
        ],
    ),
    ("Bump", &["How hard it zooms in on the beat; 0 is off.", "How fast it settles back: 0 slow, 1 snappy.", "How often it hits."]),
    (
        "Shake",
        &[
            "How far it jolts; 0 is off, above 0.7 harsh.",
            "How fast it settles back: 0 slow, 1 snappy.",
            "How often it jolts.",
            "Adds a random twist to each jolt; 0 none.",
        ],
    ),
    (
        "Zoom blur",
        &[
            "How heavy the smear is; 0 is off.",
            "The point it rushes at, left to right; 0.5 the middle.",
            "The point it rushes at, top to bottom; 0.5 the middle.",
        ],
    ),
    (
        "Spin blur",
        &[
            "How heavy the smear is; 0 is off.",
            "The point it spins round, left to right; 0.5 the middle.",
            "The point it spins round, top to bottom; 0.5 the middle.",
        ],
    ),
    (
        "Feedback",
        &[
            "How long echoes last: 0 short, 1 very long and smeary.",
            "0.5 still; above echoes grow, below they shrink.",
            "Turns each echo; 0.5 is no turn.",
            "Tints each echo further round the colour wheel; 0 none.",
            "Cuts faded echoes off for a hard edge; 0 off, 1 only the brightest.",
        ],
    ),
    ("Trails", &["How long the trails last: 0 off, 1 long smears.", "Off mixes the frames (ghosting); on keeps only light tails."]),
    (
        "Slit-scan",
        &["How far back in time, up to about a second; 0 is off.", "Which way time runs.", "Smooth, or stepped in 2 to 32 bands."],
    ),
    (
        "Time displace",
        &[
            "How far back moving parts lag, up to about a second; 0 is off.",
            "Which parts lag behind.",
            "Scales the blobs and rings; the other maps ignore it.",
        ],
    ),
    (
        "Datamosh",
        &[
            "How long smears last: 0 short, 1 nearly for good.",
            "Block size: 0 small, 1 big.",
            "How often it clears: never, every 4 bars, every bar or every beat.",
            "How far the smear pushes along the motion.",
        ],
    ),
    (
        "Mosh melt",
        &[
            "How long the melt lasts: 0 short, 1 nearly for good.",
            "How fast it slides; 0 still, so it only ghosts.",
            "Columns from thin to wide.",
            "Which way it drips: down, up, left or right.",
            "0 clean; higher, blocks crawl with crushed colours.",
        ],
    ),
    (
        "Noise mosh",
        &[
            "How much mosh: 0 leaves the picture untouched, 1 all mosh.",
            "Blotch size: 0 large, 1 small.",
            "Layers of noise, 1 to 6; higher is finer grain.",
            "How much drags down in torn columns; 0 only the grain.",
            "0 grey, 1 the picture's own colours.",
        ],
    ),
    (
        "Mosh blocks",
        &[
            "The share of blocks broken; 0 is off.",
            "Block size: 0 small, 1 big.",
            "How often new blocks break.",
            "How fast the sliding blocks move.",
            "0 clean; higher, blocks crawl with crushed colours.",
        ],
    ),
    (
        "Mosh bleed",
        &[
            "How long colours linger: 0 short, 1 nearly for good.",
            "Colour blocks from fine to coarse.",
            "How far colours wander down.",
            "How often it clears: never, every 4 bars, every bar or every beat.",
            "0 clean; higher, blocks crawl with crushed colours.",
        ],
    ),
    (
        "Movement",
        &[
            "How long a moment it compares, a frame to a quarter second.",
            "How much change counts; 0 shows camera noise.",
            "0 keeps the picture's colours, 1 lights movement white.",
        ],
    ),
    (
        "Edges",
        &[
            "Lines from thin to thick.",
            "How faint an edge still shows; higher shows more.",
            "0 white lines, 1 lines in the picture's colours.",
            "How much of the picture shows under the lines; 0 none.",
        ],
    ),
    (
        "Thermal",
        &[
            "Thermal camera, night vision, duotone or rainbow.",
            "Turns the colours round; a Saw LFO on it cycles them.",
            "Smooth, or flat bands, 2 to 16.",
        ],
    ),
    (
        "Colourise",
        &[
            "Neon, Fire, Ice, Acid, Sunset or Violet.",
            "Turns the palette round the wheel; a Saw LFO on it cycles it.",
            "0 the original, 1 all palette.",
        ],
    ),
    (
        "Threshold",
        &[
            "The brightness that turns white.",
            "The edge: 0 hard, 1 soft.",
            "Swaps black and white.",
            "0 white, 1 the picture's own colours where it is on.",
        ],
    ),
    (
        "Chroma key",
        &[
            "The colour made see-through: 0.33 green, 0.67 blue, 0 red.",
            "How wide a band of hues goes see-through.",
            "How gently the edge fades.",
            "Greys what is left near the key colour, so edges don't glow.",
        ],
    ),
    ("Brightness key", &["How bright a part must be to stay.", "How gently it fades.", "On makes the bright parts see-through instead."]),
    (
        "Depth mask",
        &[
            "Nearer than this is see-through.",
            "Farther than this is see-through.",
            "How gently the edges at Near and Far fade.",
            "On crops the depth to fill the frame, off fits it whole.",
            "On flips the depth like a mirror.",
            "On keeps only people: walls and tables go see-through.",
        ],
    ),
    (
        "Depth lines",
        &[
            "Nearer than this has no lines.",
            "Farther than this has no lines; keep it short of the walls.",
            "How far apart in depth the lines are.",
            "How thick the lines are.",
            "How fast the lines travel, up to a step a beat.",
            "How much thicker and brighter they get on the beat.",
            "On crops the depth to fill the frame, off fits it whole.",
            "On flips the depth like a mirror.",
            "On draws lines only on people.",
        ],
    ),
    (
        "ASCII",
        &[
            "Character size: 0 is 90 rows, 1 only 20.",
            "0 white characters, 1 in the picture's own colours.",
            "Pushes more cells to blank or full.",
        ],
    ),
    (
        "Dither",
        &["Pixel size: 0 is 540 rows, 1 only 90.", "Shades per colour, 2 to 8.", "0 black and white only, 1 each colour on its own."],
    ),
    (
        "VHS",
        &[
            "How far lines shake sideways; 0 none.",
            "How far colour smears right of edges; 0 none.",
            "Snow and the rolling tracking band; 0 none.",
            "A tracking glitch on the beat; 0 no beat reaction.",
        ],
    ),
    ("Oil paint", &["How big the strokes are; 0 is smallest, never off."]),
    (
        "Chromatic aberration",
        &[
            "How wide the fringe is; 0 is off, above 0.7 harsh.",
            "0 grows evenly from the centre, 1 only the far edges fringe.",
            "Widens the fringe on the beat; 0 no beat reaction.",
        ],
    ),
    ("Film grain", &["How strong the grain is; 0 is off.", "Grain from fine to coarse.", "0 grey grain, 1 grain in each colour."]),
    (
        "Pixel sort",
        &[
            "How bright a pixel must be to drip; 0 all of it.",
            "How long the streaks, up to 40% of the picture; 0 is off.",
            "Which way they drip: down, up, left or right.",
            "Stretches the streaks on the beat; 0 no beat reaction.",
        ],
    ),
    (
        "Compression",
        &[
            "How badly it is compressed; 0 is off.",
            "Block size: small, medium or large.",
            "Breaks it up harder on the beat; 0 no beat reaction.",
        ],
    ),
    (
        "Signal loss",
        &[
            "How often it rolls; 0 never.",
            "How much lines tear sideways; 0 none.",
            "Drifting bars and fine crosshatch; 0 none.",
            "Drops the picture into snow on the beat; 0 no beat reaction.",
        ],
    ),
    ("Interlace", &["How strong the combing is: 0 off, 1 full.", "Line thickness: 0 one pixel, 1 eight pixels."]),
    (
        "Beat palette",
        &[
            "How often the colours move on.",
            "Jump on the beat, or glide over the first third of the step.",
            "How many colours show at once, dark to bright; 0 nearly one.",
            "0 leaves the picture as it is, 1 only the palette.",
        ],
    ),
    (
        "Kaleido tunnel",
        &[
            "How many mirrored segments round, 3 to 16.",
            "Winds the rings round with depth; 0 is straight.",
            "Darkens the middle: 0 none, 1 the far end black.",
        ],
    ),
    (
        "Scanlines",
        &[
            "How many lines, 20 to 140.",
            "How far brightness lifts a line; 0 nearly flat.",
            "Line thickness.",
            "0 white lines, 1 lines in the picture's own colour.",
        ],
    ),
    (
        "Ridgelines",
        &[
            "How many lines, 16 to 96.",
            "How far brightness lifts a line.",
            "Line thickness.",
            "1 ridges hide what is behind, 0 see-through so lines cross.",
            "0 white lines, 1 lines in the picture's own colour.",
        ],
    ),
    (
        "Ring scan",
        &[
            "How many rings, 10 to 70.",
            "How far brightness pushes a ring out.",
            "Line thickness.",
            "0 white lines, 1 lines in the picture's own colour.",
        ],
    ),
    (
        "Neon",
        &[
            "Thickness of the outlines.",
            "Strength of the halo; 0 none.",
            "0 the picture's own colours, above it a neon colour.",
            "How much of the picture stays under the lines: 0 none, 1 all.",
        ],
    ),
    (
        "FM",
        &[
            "The carrier's pitch: low gives fine dense lines, high broad bands.",
            "How far brightness bends the lines.",
            "Fewer levels, fewer and harder lines; Off a soft grey picture.",
            "Grey, or red, green and blue sent apart for coloured fringes.",
            "Off, or cut into 16 to 160 stretched rows with dark gaps.",
            "Lines run across, down or round from the middle.",
            "Off draws thin lines; Low-pass the smooth original result.",
            "Inverts the result.",
        ],
    ),
    (
        "Scope trace",
        &[
            "Which brightness counts as the outline.",
            "Time for one round of the outlines, 2 bars to a quarter beat.",
            "0 draws every outline at once; higher, only the pen's stretch.",
            "How much the sound shivers the line and the beat burns it.",
            "How long the drawn line glows.",
            "How much of the picture shows underneath; 0 none.",
            "0 white, 0.5 one colour set by Hue, 1 the picture's own colours.",
            "The line's colour when Colour picks one; 0.33 a scope's green.",
        ],
    ),
    (
        "Track Sparks",
        &[
            "The share of trackers shown; 0 none, the picture untouched.",
            "How large the boxes are round what they found.",
            "How bright a spot must be to be marked.",
            "How often trackers move on.",
            "Size of the position text; 0 no text.",
            "0 white, above it a neon colour.",
        ],
    ),
    (
        "Track Field",
        &[
            "The share of trackers shown; 0 none, the picture untouched.",
            "How large the boxes are round what they found.",
            "How bright a spot must be to be marked.",
            "How often trackers move on.",
            "The share of boxes joined to the one before; 0 none.",
            "The share with a dotted line across the frame; 0 none.",
            "The share of boxes crossed corner to corner; 0 none.",
            "0 white, above it a neon colour.",
        ],
    ),
    ("Blur", &["How far it softens: 0 off, 1 only broad shapes left."]),
    ("Hold", &["How often it takes a new still.", "How much of each step the still holds: 0 off, 1 all of it."]),
    ("Delay", &["How far back the echo is, up to about a second.", "How much of the echo: 0 off, 1 only the picture from back then."]),
    (
        "Reeded glass",
        &[
            "How many ribs across, 6 to 64.",
            "How far each rib bends: the middle is flat glass.",
            "Turns the ribs from upright to lying across.",
            "Clouds the glass; 0 clear.",
            "Slides the ribs along on every beat; 0 still.",
        ],
    ),
    (
        "God rays",
        &[
            "How strong the beams are; 0 is off.",
            "Which parts shine: 0 all that is lit, 1 only near white.",
            "How far the beams reach.",
            "Where the beams stream from, left to right.",
            "Where the beams stream from, top to bottom.",
            "Lengthens the beams on every beat; 0 steady.",
        ],
    ),
    (
        "Iris",
        &[
            "The shape the picture shows through.",
            "How big the shape is, from a dot to past the sides.",
            "Blurs the edge into a vignette.",
            "How far it snaps closed on the beat; 0 steady.",
            "Which beats it snaps on.",
        ],
    ),
    (
        "Tilt-shift",
        &[
            "Where the sharp band lies: 0 the top, 1 the bottom.",
            "How wide the sharp band is.",
            "How strong the blur is; 0 is off.",
            "How much bright spots open into discs.",
            "Turns the band; the middle is level.",
        ],
    ),
    (
        "Grade",
        &[
            "0 grey, the middle as it was, 1 twice as colourful.",
            "0 as it was, minus colder, plus warmer.",
            "Tints shadows and highlights with two colours; 0 off.",
            "Lifts black to a faded grey; 0 off.",
        ],
    ),
    (
        "Inverted tiles",
        &[
            "How many tiles across, 1 to 24.",
            "How many tiles down, 1 to 32.",
            "The share of tiles inverted each step; 0 off.",
            "0 any tile, 1 a strict checkerboard that swaps each step.",
            "How often new tiles flip.",
            "The chance a cell splits into four smaller tiles.",
            "0 cuts on the step, 1 fades over the whole step.",
            "How far a tile goes to inverted; 0 off.",
            "1 flips only brightness, blue stays blue; 0 the plain negative.",
        ],
    ),
    (
        "Pin screen",
        &[
            "How many pins across, 24 to 120.",
            "How high the brightest pins stand.",
            "0 seen straight down, 1 from low at the front.",
            "How far the camera swings from side to side; needs Tilt.",
            "How much higher the pins jump on the beat; 0 none.",
        ],
    ),
    (
        "Twisted screens",
        &[
            "How many bars across, 4 to 40.",
            "How far the bars twist along their length; 0 none.",
            "How far each bar runs behind its neighbour.",
            "How often the bars turn a quarter.",
        ],
    ),
    (
        "Rollers",
        &[
            "How many drums, 3 to 24.",
            "0 flat bands, 1 round drums.",
            "How fast the drums roll evenly.",
            "How often the drums roll half a turn at once.",
            "How far each drum's flip runs behind the one below.",
        ],
    ),
    (
        "Pleats",
        &[
            "How many folds across, 3 to 32.",
            "How deep the folds are; 0 flat.",
            "How far the camera swings from side to side.",
            "0 upright folds, 1 lying.",
            "How much deeper the folds jump on the beat; 0 none.",
        ],
    ),
    (
        "Hall",
        &[
            "How wide the columns are.",
            "How fast it flies.",
            "How far the camera looks from side to side.",
            "How soon the columns fade into the dark.",
            "How much the columns swell on the beat; 0 none.",
        ],
    ),
    (
        "Lattice",
        &[
            "Coarse walls to fine ones.",
            "Thin walls to nearly solid.",
            "How fast it flies.",
            "How many times the picture repeats on the walls.",
            "How much the walls show where the picture is black.",
            "How much the walls thicken on the beat; 0 none.",
        ],
    ),
    (
        "Terraces",
        &[
            "How many plates, 3 to 24.",
            "How high the brightest plate stands; 0 flat.",
            "0 seen straight on, 1 from far below.",
            "How far the camera swings from side to side.",
            "How much higher the plates jump on the beat; 0 none.",
        ],
    ),
    (
        "Pixel matrix",
        &[
            "How many squares down, 8 to 120.",
            "Brightness steps, 2 to 12; fewer merge squares into blocks.",
            "How far the copies fall; 0 the flat grid alone.",
            "How often a new copy starts falling, on the beat.",
            "Sharp copies at 0, a long smear behind each at 1.",
            "Where across the copies fall to.",
            "Where down the copies fall to.",
            "0 the picture's own colours; above, a tint.",
        ],
    ),
    (
        "Text backdrop",
        &[
            "What moves behind the words.",
            "How often the pattern goes round.",
            "How strong the pattern is; 0 the plain ground.",
            "The ground's colour.",
            "The pattern's second colour.",
            "Dark to bright; past the middle the words turn dark.",
            "How hard the words hit on each beat; 0 they stand still.",
            "White words, or a see-through logo: as it is, on light, or lifted.",
        ],
    ),
    (
        "Text surface",
        &[
            "The colour at the top of the letters.",
            "The colour at their foot.",
            "0 the words' own colour, 1 the two colours.",
            "How bright the light crossing the words is; 0 none.",
            "How often the light crosses.",
            "Turns the letters to metal.",
            "How deep the light dips, like a faulty sign; 0 steady.",
            "How tall the run of colours is; match it to the text's size.",
            "White words, or a see-through logo: as it is, on light, or lifted.",
        ],
    ),
    (
        "Text copies",
        &[
            "How many copies, 1 to 14.",
            "How far apart the copies sit.",
            "Which way they go: 0 right, 90 down.",
            "Thin outlines, or filled copies.",
            "How fast copies dim with distance; 0 all alike.",
            "Copies the other way too.",
            "0 the words' own colour; above, a tint.",
            "Colours words and copies round the wheel.",
            "How far the words bounce, the copies late behind them.",
            "White words, or a see-through logo: as it is, on light, or lifted.",
        ],
    ),
    (
        "Text motion",
        &[
            "How far the words ride up and down; 0 still.",
            "One long wave, or many short ones.",
            "How often the motion goes round.",
            "Bands the words are cut into; from 5 they tear on the beat.",
            "How far the slices slide.",
            "How far red and blue part on the beat.",
            "How much the words jump in size on the beat.",
            "How bright the colour behind the words is; 0 black.",
            "Which colour is behind the words.",
            "White words, or a see-through logo: as it is, on light, or lifted.",
        ],
    ),
];
