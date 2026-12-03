//! Each generator's values, in `GENERATORS` order, one line a value in its `params` order.

pub(super) const TEXTS: &[(&str, &[&str])] = &[
    (
        "Solid",
        &[
            "Which colour the frame is; it shows once Saturation is up.",
            "How strong the colour is: 0 is white, 1 full colour.",
            "How bright the frame is; 0 is black.",
        ],
    ),
    (
        "Gradient",
        &[
            "How many colour bands; 0 is one flat, changing colour.",
            "Shifts which colours the gradient runs through.",
            "Flashes it white on the beat; 0 keeps it steady.",
        ],
    ),
    (
        "Plasma",
        &[
            "Makes the blobs smaller and busier.",
            "How many colour cycles the blobs show; 0 is one flat colour.",
            "Shifts which colours the plasma runs through.",
            "Swells and flashes the blobs on the beat; 0 keeps them steady.",
        ],
    ),
    (
        "Rings",
        &[
            "How many rings: higher is denser and finer.",
            "How thick the rings are; 0 is black.",
            "Throws the rings outwards on the beat; 0 keeps them steady.",
        ],
    ),
    (
        "Grid",
        &[
            "How many cells: higher gives smaller cells.",
            "How thick the lines are; 0 gives dim hairlines.",
            "Zooms the grid in on the beat; 0 keeps it steady.",
        ],
    ),
    (
        "Checker",
        &[
            "How many squares across, 1 to 32; 1 gives stripes.",
            "How many squares down, 1 to 32; 1 gives stripes.",
            "How often white and black swap on the beat.",
            "0 is white; up gives each square a colour.",
        ],
    ),
    (
        "Bars",
        &[
            "How many stripes, 1 to 15.",
            "How much of each stripe is white: 0 is black, 1 all white.",
            "Turns the stripes: 0 upright, 0.5 flat.",
            "Fattens the stripes on the beat; 0 keeps them steady.",
        ],
    ),
    (
        "Noise flow",
        &["Makes the clouds smaller.", "Adds finer grain on top of the clouds.", "Brightens the clouds on the beat; 0 keeps them steady."],
    ),
    (
        "Tunnel",
        &[
            "Packs the rings closer together.",
            "How much the rings dim between beats; 0 keeps them steady.",
            "Brightens and widens the lines at the corners.",
            "0 is a round tunnel, 1 a polygon with Sides corners.",
            "How many sides the polygon has, 4 to 16.",
            "Curves the tunnel away left or right; 0.5 is straight.",
            "Curves the tunnel away down or up; 0.5 is straight.",
            "How deep the rings show before they fade to black.",
            "How big the black far end is: 0 a point, 1 most of the height.",
        ],
    ),
    ("Cells", &["Makes the cells smaller and more.", "How thick the cell outlines are.", "How many cells light up on each beat; 0 none."]),
    (
        "Truchet",
        &["Makes the tiles smaller.", "How thick the arcs are.", "Share of tiles that turn every two beats, rewiring the maze; 0 none."],
    ),
    (
        "Warp",
        &[
            "How many star streaks there are.",
            "How long the streaks are; 0 gives short dots.",
            "How much the streaks flash on the beat; 0 no flash.",
        ],
    ),
    (
        "Moire",
        &[
            "Makes the rings finer and busier.",
            "How far the two ring centres wander; 0 gives plain rings.",
            "Throws the centres apart on the beat; 0 keeps them steady.",
        ],
    ),
    (
        "Glitch",
        &[
            "Rows with colour blocks; 0 leaves lines and flashes.",
            "How far the red, green and blue fringes split.",
            "Chance of a white flash frame; 0 none.",
            "How strong the faint grey scanlines are.",
        ],
    ),
    (
        "Hex",
        &[
            "Makes the hexagons smaller and more.",
            "How bright the outlines are; 0 leaves the beat wave.",
            "A faint random twinkle in the cells; 0 none.",
        ],
    ),
    ("Spiral", &["How many spiral arms, 1 to 9.", "How tightly the arms curl; 0 is straight spokes."]),
    (
        "Sphere spirals",
        &[
            "Arms of the first spiral, 2 to 24.",
            "Arms of the second spiral, wound the other way, 2 to 24.",
            "How tightly both spirals curl; 0 is straight spokes.",
            "Contour lines per crossing, 1 to 6: more gives finer rings.",
            "Turns the sphere a quarter, bringing its poles into the middle.",
            "0 is white; up brings colours along the bands.",
        ],
    ),
    ("LED wall", &["Makes the dots smaller and more.", "Which beat pattern the dots light in.", "How much the unlit dots glow; 0 is off."]),
    (
        "Clovers",
        &[
            "How many rows of tiles, 3 to 12.",
            "Which beat pattern the tiles light in.",
            "How thick the outlines are.",
            "How bright the unlit tiles and seams are; 0 is black.",
            "0 is white; above it each lit tile takes a colour near this hue.",
            "How often the pattern steps on.",
            "How bright the surface between the tiles is; 0 is black.",
        ],
    ),
    (
        "Ridges",
        &[
            "How many lines, 10 to 70.",
            "How tall the peaks are; 0 gives flat lines.",
            "How wide the bumpy middle is.",
            "Spreads the lines over the height; 1 fills top to bottom.",
        ],
    ),
    (
        "Fractal",
        &[
            "Zooms out over the fractal.",
            "Changes the fractal's shape.",
            "How fast the colours vary; 0 is one colour.",
            "Makes the filaments thicker and brighter.",
        ],
    ),
    (
        "Tunnel frames",
        &[
            "How closely the frames follow each other, 8 to 32.",
            "Spirals the frames further the deeper they are.",
            "How many sides each frame has, 3 to 12.",
            "How thick the frames' lines are.",
            "How much the frames flash on the beat; 0 keeps them steady.",
            "How far the tunnel rocks on each beat.",
            "Curves the tunnel away left or right; 0.5 is straight.",
            "Curves the tunnel away down or up; 0.5 is straight.",
            "How deep the frames show before they fade to black.",
            "How big the black far end is: 0 a point, 1 most of the height.",
        ],
    ),
    (
        "Tunnel bend",
        &[
            "How many frames, 8 to 32.",
            "How far the path curves sideways; 0 is straight.",
            "How far the path curves up and down; 0 is straight.",
            "1 is round; lower gives 3 to 11 sides.",
            "How thick the frames' lines are.",
            "How much the frames flash on the beat; 0 keeps them steady.",
            "How deep the frames show before they fade to black.",
            "How big the black far end is: 0 a point, 1 most of the height.",
        ],
    ),
    (
        "Tunnel dots",
        &[
            "How many dots round the tunnel, 8 to 48.",
            "How big the dots are.",
            "Spirals the rows of dots.",
            "Dims the rest so the beat's dots stand out; 0 keeps all even.",
            "Curves the tunnel away left or right; 0.5 is straight.",
            "Curves the tunnel away down or up; 0.5 is straight.",
            "How deep the dots show before they fade to black.",
            "How big the black far end is: 0 a point, 1 most of the height.",
        ],
    ),
    (
        "Tunnel lines",
        &[
            "How many lines, 4 to 64.",
            "Dash length; 1 is unbroken lines that show no motion.",
            "0.5 is straight; either side spirals the lines one way or the other.",
            "How thick the lines are; they narrow with depth.",
            "1 is round; lower gives 3 to 11 sides.",
            "0 lines the dashes up in rings, 1 gives each line its own.",
            "How much the lines flash on the beat; 0 keeps them steady.",
            "How far the lines rock on each beat; 0 keeps them still.",
            "Turns the tunnel in time.",
            "Curves the tunnel away left or right; 0.5 is straight.",
            "Curves the tunnel away down or up; 0.5 is straight.",
            "How deep the lines show before they fade to black.",
            "How big the black far end is: 0 a point, 1 most of the height.",
        ],
    ),
    (
        "Corridor",
        &[
            "Spreads the floor and ceiling apart.",
            "How many lines run across, 1 to 8.",
            "0 is no walls; higher brings the walls nearer.",
            "How much the panels flash on the beat; 0 none.",
        ],
    ),
    (
        "Shapes",
        &[
            "How many kinds of shape it picks from; 0 is circles only.",
            "How big the shape is.",
            "How much the shape bounces on the beat.",
            "0 is a filled shape; higher makes it an outline.",
            "Turns the shape; 0 is upright.",
        ],
    ),
    (
        "Wireframe",
        &[
            "Picks the solid: cube, octahedron, icosahedron or a 4D tesseract.",
            "How big the solid is.",
            "How thick the lines are.",
            "The angle the solid is seen from.",
            "Pulses the size on the beat; 0 keeps it steady.",
        ],
    ),
    (
        "Starfield",
        &[
            "How many stars there are.",
            "How long the star streaks are.",
            "How much the stars flicker.",
            "Stretches the streaks on the beat; 0 keeps them steady.",
        ],
    ),
    (
        "Life",
        &[
            "How fine the grid is, 12 to 96 rows.",
            "Steps a beat: 1, 2, 4 or 8.",
            "When it starts anew.",
            "How full the board starts; 0 is black unless Spark adds cells.",
            "How long dead cells take to fade.",
            "Lets the bass add cells; 0 none.",
        ],
    ),
    (
        "Metaballs",
        &[
            "How many blobs, 3 to 8.",
            "How big the blobs are.",
            "0 is white; up runs a colour cycle across each blob.",
            "Swells the blobs on the beat; 0 keeps them steady.",
        ],
    ),
    (
        "Chladni",
        &[
            "How intricate the figure is, 2 to 10.",
            "How thick the lines are.",
            "0 gives smooth lines, 1 grainy sand.",
            "How often a new figure morphs in.",
        ],
    ),
    (
        "Synapse",
        &[
            "How many nodes stay, 8 to 32.",
            "Share of possible lines between neighbours that are drawn.",
            "How big the nodes are.",
            "How much a new node flashes on the beat; 0 no flash.",
        ],
    ),
    (
        "Julia",
        &[
            "Picks the shapes: spirals, branches or rabbit lobes.",
            "0 shows the whole set, 1 goes close into the filaments.",
            "0 is white; up brings neon colours along the outline.",
            "A zoom pulse and flash on the beat; 0 keeps it steady.",
        ],
    ),
    (
        "Mandelbox",
        &[
            "Changes the fractal's shape; busier towards 1.",
            "How wide the free path through it is.",
            "How far the camera lurches forward on the beat, with a flash.",
            "0 is grey stone; up colours it by depth in the fractal.",
        ],
    ),
    (
        "Helix dive",
        &[
            "How many tubes wind each way, 3 to 12.",
            "How tightly the tubes spiral.",
            "A ring of light and a lurch forward on the beat; 0 none.",
            "0 is white; up turns one way magenta and the other cyan.",
        ],
    ),
    (
        "Crystal dive",
        &[
            "Which crystals fly past.",
            "How big the crystals are.",
            "A lurch forward and an edge flash on the beat; 0 none.",
            "0 is clear white glass; up brings magenta and cyan light.",
        ],
    ),
    (
        "Reaction diffusion",
        &[
            "Picks the pattern: coral, maze, spots or fingerprint.",
            "How fast the pattern grows.",
            "How big the blobs dropped on the beat are; 0 none.",
            "0 is white; up brings neon colours.",
            "0 grows until full; higher lets old lines fade so it keeps regrowing.",
        ],
    ),
    (
        "Flow field",
        &[
            "How big the swirls are: bigger towards 0.",
            "How fast the particles flow; the bass speeds them up.",
            "How big each particle is.",
            "0 is white; up brings neon colours by place.",
            "Throws the particles outwards on the beat; 0 keeps them steady.",
            "How long the particles leave streaks; 0 shows dots like static.",
        ],
    ),
    (
        "Swarm",
        &[
            "How often a new figure forms.",
            "How tightly the particles hold the figure.",
            "How hard the beat scatters the particles; 0 not at all.",
            "0 is white; up brings neon colours along the figure.",
        ],
    ),
    (
        "Fluid",
        &[
            "How hard the jets push; the bass pushes harder.",
            "How long the ink lasts before it fades.",
            "How big the splash on each beat is; 0 none.",
            "0 is white; up colours the ink by the way it flows.",
        ],
    ),
    (
        "Mandelbrot dive",
        &[
            "Picks the place it dives into.",
            "How fast it zooms in.",
            "0 is outlines only on black; 1 fills the frame with colour bands.",
            "Picks the colours: Classic, Fire, Ice, Sunset, Rainbow or Neon.",
            "0 is white outlines and grey bands, 1 the palette's colours.",
            "A zoom pulse and flash on the beat; 0 none.",
        ],
    ),
    (
        "Nebula",
        &[
            "Changes the clouds' fractal; small moves give a different sky.",
            "How bright the stars and filaments are.",
            "A lurch forward and a flash on the beat; 0 none.",
            "0 is white; up brings neon colours by depth.",
        ],
    ),
    (
        "Gyroid dive",
        &[
            "How big the holes in the lattice are.",
            "How thick the walls are: 0 thin sheets, 1 heavy.",
            "A lurch forward and a flash on the beat; 0 none.",
            "0 is white; up brings neon colours along the way.",
        ],
    ),
    (
        "Waves",
        &[
            "How high the waves are; the bass lifts them.",
            "0 is a smooth swell, 1 sharp peaked crests.",
            "A swell, a lurch forward and a flash on the beat; 0 none.",
            "0 is white; up brings neon colours by height.",
        ],
    ),
    (
        "Mountains",
        &[
            "How tall the peaks are.",
            "0 is smooth hills, 1 craggy peaks.",
            "A lurch forward and a flash of the lines on the beat; 0 none.",
            "0 is white; up brings neon colours by altitude.",
            "How bright the contour lines are; 0 none.",
        ],
    ),
    (
        "Spikes",
        &[
            "How tall the shards are; the bass lifts them.",
            "0 is thin needles, 1 wide pyramids.",
            "A ring of shards shooting up and a flash on the beat; 0 none.",
            "0 is white; up gives each shard a neon colour.",
            "How much light hangs round the shards; 0 keeps them crisp.",
            "0 is a black floor, 1 a rippling mirror of the shards.",
            "0 is one shard a spot; up to 1 clusters of three.",
            "A bright line sweeping forward each beat; 0 none.",
            "0 is upright, 1 shards leaning every way.",
        ],
    ),
    (
        "Menger dive",
        &[
            "0 is straight square holes; up turns each level against the next.",
            "How much light hangs in the holes; 0 none.",
            "A lurch forward and a flash on the beat; 0 none.",
            "0 is white; up brings neon colours along the way.",
        ],
    ),
    (
        "Apollonian",
        &[
            "Changes how the spheres pack; lacier towards 1.",
            "How wide the free path through it is.",
            "A lurch forward and a flash on the beat; 0 none.",
            "0 is white; up colours it by depth in the fractal.",
        ],
    ),
    (
        "Fold dive",
        &[
            "From orderly cubes at 0 to tangled shards at 1.",
            "How wide the free path through it is.",
            "A lurch forward and a flash on the beat; 0 none.",
            "0 is white; up colours it by depth in the fractal.",
        ],
    ),
    (
        "Sine waves",
        &[
            "How many lines, 1 to 40.",
            "How tall each line's waves are; 0 is straight lines.",
            "How many waves cross the frame, from half a wave to 8.",
            "How far each line runs ahead of the one above; 0 all in step.",
            "How tall the long slow wave swaying the stack is; 0 none.",
            "From hairlines at 0 to thick bands at 1.",
            "0 is white; up gives each line a colour.",
        ],
    ),
    (
        "Net",
        &[
            "How many pairs of lines, 1 to 40.",
            "Spreads the vertical lines apart; 0 puts them all on one line.",
            "Spreads the horizontal lines apart; 0 puts them all on one line.",
            "How big the ring of flares is; above 0.4 it leaves the frame.",
            "0.5 is as is; higher goes closer, with a thicker glow.",
            "Moves the centre left or right; 0.5 is the middle.",
            "Moves the centre up or down; 0.5 is the middle.",
            "0 is white; up gives each line a colour with a white core.",
        ],
    ),
    (
        "Panes",
        &[
            "How many lines each way, 1 to 40.",
            "How far each line drifts; 0 is a still, even grid.",
            "How far the light reaches into a pane: 0 a rim, 1 mostly white.",
            "1 gives tall narrow panes, 0 wide flat ones, 0.5 even.",
            "0 is white; up gives each pane a colour.",
        ],
    ),
    (
        "Strudel",
        &[
            "How many spiral arms, 1 to 9.",
            "How tightly the arms wind: 0 nearly straight, 1 tight rings.",
            "0 is seen from straight above, 1 nearly edge on.",
            "How far the core sinks into a funnel; 0 is flat.",
            "How big the mosaic is: 0 fine grain, 1 coarse tiles.",
            "How bright the core and its halo are; 0 none.",
            "Short streaks racing down the arms into the core; 0 none.",
            "Twinkling points on the dark rim; 0 none.",
            "Flashes the core on the beat; 0 keeps it steady.",
            "0 is grey; up brings its own cream, pink, orange and blue.",
        ],
    ),
    (
        "Lattice dive",
        &[
            "How thick the beams are, thin at 0 to thick at 1.",
            "How big the cubes at the crossings are.",
            "How much the beams glow by themselves; 0 none.",
            "How bright the far end and its shafts are; 0 leaves it black.",
            "A flare racing down the beams each beat; 0 none.",
            "0 is white; up gives a neon tint that drifts slowly.",
        ],
    ),
    (
        "Pipe dive",
        &[
            "How many pipes: 0 sparse, 1 a dense tangle.",
            "How fat the pipes are.",
            "How bright the light streaks along the pipes are; 0 none.",
            "Makes the streaks and pipes flare on the beat; 0 none.",
            "0 is white light; up gives each pipe a neon colour.",
        ],
    ),
    (
        "Ring dive",
        &[
            "From thin hoops at 0 to wide bands at 1.",
            "0 is round rings, 1 nearly square frames.",
            "How far each ring turns against the next; 0 all aligned.",
            "A flash racing down the rings on the beat; 0 none.",
            "0 is white; up gives each ring a neon colour.",
        ],
    ),
    (
        "Blob",
        &[
            "0 is a smooth ball, 1 deep ripples.",
            "How far droplets bulge out of the blob; 0 hides them.",
            "Snaps droplets out on the beat; 0 none.",
            "How bright the reflected lights are.",
            "0 is white lights; up brings neon lights round it.",
        ],
    ),
    (
        "Knot",
        &[
            "Picks the knot, from a trefoil to knots that wind more often.",
            "From thin wire at 0 to a fat tube at 1.",
            "How much halo glows round the tube; 0 none.",
            "A pulse of light round the knot and a swell on the beat; 0 none.",
            "0 is white; up gives a neon colour with white cores.",
        ],
    ),
    (
        "Cubes",
        &[
            "0 is cubes, 0.5 balls, 1 octahedra; in between a mix.",
            "How often they all morph to the next shape.",
            "From small at 0 to big, nearly touching, at 1.",
            "Swells and flashes the solids on the beat; 0 none.",
            "0 is white; up gives each solid a neon colour.",
        ],
    ),
    (
        "Clouds",
        &[
            "0 is thin wisps, 1 thick cloud banks.",
            "How much the clouds glow by themselves; 0 only lit from above.",
            "How bright the lightning on each beat is; 0 none.",
            "0 is white; up brings neon colours drifting through the clouds.",
        ],
    ),
    (
        "Laser room",
        &[
            "How many beams, 2 to 16.",
            "How wide each fan of beams opens.",
            "How far the beams swing; 0 keeps them still.",
            "0 is crisp lines, 1 thick glowing shafts in fog.",
            "Flashes every beam on the beat; 0 none.",
            "0 is white; up gives each beam a colour.",
        ],
    ),
    (
        "Strings",
        &[
            "How many strings, 8 to 40.",
            "Share of strings plucked each beat; 0 leaves only a slow sway.",
            "How far a pluck throws the strings.",
            "How far the stars travel up and down; 0 a row across the middle.",
            "How many bends a plucked string shows.",
            "0 is white; up gives each string a colour.",
        ],
    ),
    (
        "Drum",
        &[
            "How intricate the figure is, 2 to 8: more rings and spokes.",
            "How thick the lines are.",
            "0 gives smooth lines, 1 shimmering grains.",
            "How often a new figure morphs in.",
            "How much the kick thickens the lines; 0 none.",
            "0 is white; up gives each ring a colour.",
        ],
    ),
    (
        "Interference",
        &[
            "How many wave sources, 2 to 8.",
            "How far apart the sources orbit.",
            "How many fringes; finer towards 1.",
            "How thick the lines are.",
            "Pushes the sources apart on the beat; 0 keeps them steady.",
            "0 is white; up brings colours by distance from the middle.",
        ],
    ),
    (
        "Field lines",
        &[
            "How many poles, 2 to 6.",
            "How many lines leave each pole, 6 to 24.",
            "How often the poles flip and rewire: never, up to every beat.",
            "How far the poles orbit the middle.",
            "How thick the lines are.",
            "Thickens the lines on the beat; 0 keeps them steady.",
            "0 is white; up gives each line a colour.",
        ],
    ),
    (
        "Phyllotaxis",
        &[
            "Spacing of the seeds: 0 dense, 1 sparse.",
            "0.5 is the golden angle, an even spread; either side opens arms.",
            "A slow wobble of the angle that opens and closes the arms.",
            "How big the dots are.",
            "Blooms the spiral out on the beat; 0 keeps it steady.",
            "0 is white; up brings colours from the middle out.",
        ],
    ),
    (
        "Contours",
        &[
            "How many levels, 6 to 30.",
            "0 is big hills, 1 small busy terrain.",
            "Which way the terrain drifts; 0 and 1 are the same.",
            "Which lines are bold: none, or every 10th, 5th, 4th or 2nd.",
            "How thick the lines are.",
            "Lifts the levels on the beat; 0 keeps them steady.",
            "0 is white; up brings colours by height.",
        ],
    ),
    (
        "Tunnel truchet",
        &[
            "How many tiles round the tunnel, 6 to 32.",
            "How thick the arcs are.",
            "Share of tiles that turn every two beats; 0 none.",
            "0 is white; up brings neon colours by depth, turning the hue.",
        ],
    ),
    (
        "Dot grid",
        &[
            "How many rows of dots, 10 to 50.",
            "How big the dots are.",
            "How far the wave from the middle pushes the dots; 0 none.",
            "How far the beat kicks the middle dots out; 0 no beat.",
            "0 is white; up brings neon colours from the middle out.",
        ],
    ),
    (
        "Brian's Brain",
        &[
            "How fine the board is, 54 to 216 rows.",
            "Steps a beat: 2, 4, 8 or 16.",
            "How long the fading trails last.",
            "New cells thrown in each beat; at 0 the board can die out.",
            "How full the board starts.",
            "0 is white; up colours firing, dim and trail cells.",
        ],
    ),
    (
        "Half moons",
        &[
            "How many rows of cells, 4 to 20.",
            "How much of the beat the swell takes: 0 a snap, 1 the whole beat.",
            "Spreads each step across the grid left to right; 0 all at once.",
            "0 gives every cell the same edge, 1 each its own.",
            "0 is white; up gives each cell a neon colour.",
        ],
    ),
    (
        "Sun cells",
        &[
            "How many rows of cells, 6 to 30.",
            "How big the circle is: a third of a cell at 0, most of it at 1.",
            "0 rises and sets like suns, 1 gathers into one big flower.",
            "Throws every circle further on the beat; 0 no beat.",
            "0 is white; up brings neon colours from the middle out.",
        ],
    ),
    (
        "Ribbons",
        &[
            "How many rows of cells, 4 to 18.",
            "How many stripes each cell has, 2 to 10.",
            "How much the grid bends; 0 is straight.",
            "Share of cells that swap diagonal on each beat; 0 no beat.",
            "0 is white; up gives each cell a neon colour.",
        ],
    ),
    (
        "Woven",
        &[
            "How many coarse rows, 3 to 10.",
            "How many lines cross each coarse cell, 4 to 16.",
            "How far the corners wander; 0 is a straight grid.",
            "Shoves the corners further on the beat; 0 no beat.",
            "0 is white; up brings neon colours from the middle out.",
        ],
    ),
    (
        "Pinwheel",
        &[
            "How many rows of cells, 6 to 36.",
            "Share of randomly turned cells everywhere; 1 is all random.",
            "How fast the random share grows down the frame; 0 is even.",
            "On turns the random cells anew each beat; off keeps them still.",
            "0 is white; up brings neon colours from top to bottom.",
        ],
    ),
    (
        "Beads",
        &[
            "Picks the path: ring, trefoil, cinquefoil or coil.",
            "How many circles, 24 to 144.",
            "How big the circles are.",
            "Swells the circles on the beat in a wave along the knot; 0 none.",
            "0 is white; up brings neon colours along the knot.",
        ],
    ),
    (
        "Arcs",
        &[
            "How many bolts: 1 clean line up to 5 in a forking tangle.",
            "How ragged the bolts are; 0 is nearly straight.",
            "Where bolts strike: the centre, anywhere, or edge to edge.",
            "How often it strikes.",
            "0 is one bare flash; up adds a flicker and a longer glow.",
            "Small sparks on the off-beat, louder with the highs; 0 none.",
            "0 is white, 0.5 one colour set by Hue, 1 each strike its own.",
            "Which colour the bolts take when Colour is at 0.5.",
        ],
    ),
    (
        "Scope",
        &[
            "Picks the figure; the lowest step changes it every 2 bars.",
            "More loops or petals, in four steps.",
            "How fast the figure turns.",
            "How much the music shakes it and the beat pops it; 0 is still.",
            "How long the beam glows after it passes; 0 none.",
            "Above 0 draws only a stretch, round every 2 beats.",
            "0 is white, 0.5 one colour set by Hue, 1 a rainbow along the beam.",
            "The beam's colour when Colour is 0.5; 0.33 is green.",
        ],
    ),
    (
        "Aurora",
        &[
            "How many curtains, 2 to 6.",
            "How far up the curtains reach.",
            "How much their lower edges wave.",
            "Brightens them on every beat; 0 steady.",
            "0 white, above it neon colours from the edge up.",
        ],
    ),
    (
        "Caustics",
        &[
            "0 a few big cells, 1 many small ones.",
            "Thins the lines; 0 soft and glowing.",
            "Makes the net flare on every beat; 0 steady.",
            "0 white, above it neon colours.",
        ],
    ),
    (
        "Block chase",
        &[
            "How many blocks across, 4 to 16: one a light head.",
            "How the light moves from block to block.",
            "How often the next block lights.",
            "How many dimmer blocks trail the lit one; 0 none.",
            "0 white, above it neon colours across the blocks.",
        ],
    ),
    (
        "Rim",
        &[
            "How many frames, the edge and up to 5 inside it.",
            "How many lights run round each frame, 1 to 4.",
            "How long each light's tail is.",
            "How wide the lines are.",
            "0 white, above it neon colours round the frames.",
        ],
    ),
    (
        "Drift",
        &[
            "How many discs down the frame, 1 to 4.",
            "How many segments round each disc.",
            "Makes the discs really turn a segment on the beat; still at 0.",
            "0 white and greys, above it neon colours per disc.",
        ],
    ),
    (
        "Gears",
        &[
            "How many gears down the frame, 2 to 6.",
            "How many teeth each gear has.",
            "How far each step swings past and back; 0 none.",
            "0 outlines, 1 solid faces.",
            "0 white, above it neon colours per gear.",
        ],
    ),
];
