## Light, materials and text

```rust
use cryless::{Color, Id, Light, Material, Pattern, Pos, Shape, Sky, Text, World};

/// The colors come from the place and the time you decided.
fn sky(sun: [f32; 3], sun_color: [f32; 3], ambient: [f32; 3], background: [f32; 3]) -> Sky {
    Sky {
        sun,        // direction from the ground to the sun
        sun_color,  // black turns it off
        ambient,    // light that reaches everything, even in shadow
        background, // what is seen behind the scene
        linear: true, // adds light as in the real world; lighter midtones
        ..Sky::default() // the rest off; `Sky::day()` is a ready, neutral light
    }
}

/// `glow` shines but does not light; what lights is `Light`.
fn lamp(w: &mut World, at: [f32; 3], color: [f32; 3], range: f32) -> Id {
    let glow = Material { glow: color, ..Material::default() };
    w.spawn((Pos(at), Shape::Sphere(0.1), glow, Light { color, range, shadow: false }))
}

/// There is also `Pattern::Grid` (lines or stripes) and `Pattern::Image`.
fn tiled(w: &mut World, shape: Shape, colors: [[f32; 3]; 2], size: f32, roughness: f32) -> Id {
    let pattern = Some(Pattern::Checker { size, color: colors[1] });
    let finish = Material { roughness: Some(roughness), pattern, ..Material::default() };
    w.spawn((Pos::default(), shape, Color(colors[0]), finish))
}

/// A line on screen; `at` is its center, in fractions from the top left corner.
fn label(w: &mut World, text: &str, at: [f32; 2], size: u8, color: [f32; 3]) -> Id {
    w.spawn((Text { size, color, ..Text::new(text, at) },)) // a single component still needs the comma
}
```

Letters are `16 * size` high on a screen of 540; a line that does not fit the width shrinks.

### Lamps

- Lamp shadows: `shadow: true` in `Light` (live: `set` with `field` `Light.shadow`). Only the first 16; `describe` says `"shadow": false` on the one left out. Each one redraws what is within its reach: turn it on only where it shows.
- Spot light (spotlight, flashlight, headlight): put `cryless::Spot { way, cone, edge }` on the same object as the `Light`. `way` is where it points, in the object's own directions: its `Rotation` turns the light, and `Attach` carries it along. `cone` is the degrees from one side to the other; `edge`, how much of the border fades gradually (0 is a hard edge). With `w.sky.shafts`, the cone shows in the air. `image: Some(p)` projects an image, like a projector: window, logo, leaf shadow, film.
- Many lamps: there may be hundreds; each pixel only counts those that reach the part of the screen it is in.

### Sky, fog and sun shadow

- Fog: `w.sky.fog = cryless::Fog { color, start, end };`. It begins at `start` and covers everything at `end`, in meters from the eye; give the background the same color.
- Low drifting mist: `w.sky.mist = 1.0` (height in `mist_height`, 4 m if 0). It costs every pixel of the frame 24 samples, the dearest thing of the sky on a weak GPU: `w.sky.mist_steps = 8` costs about a third and looks grainier. Clouds in the sky: `w.sky.clouds = 0.5` (how much of the sky they cover); they only show with a perspective camera that looks up.
- Sky from an image: `w.set_panorama(include_bytes!("../resources/sky.png"));` (PNG 2:1, 360° panorama; make your game's own). With `exposure`, it lights the scene and metals reflect it.
- Atmospheric sky: `w.sky.atmosphere = 1.0`. The sky comes from the direction of `sky.sun`: blue by day, red with a low sun, dark at night, and takes the place of `background`. With `exposure`, it lights the scene and metals reflect it. `sun_color` and `fog.color` remain yours: at sunset, change them together. A panorama of the game wins over it.
- Shade from what is above: `w.sky.sky_shade = 1.0` darkens the ambient light under a roof, a tree and next to a wall, up to 40 m from the eye, without needing `Probes` or `exposure`.
- Soft edged shadows: `w.sky.soft`. With `w.sky.fine_shadows`, the shadow nearby gets sharper (one more map) and, with `soft`, the edge widens the farther away the thing casting it is.

### Particles, beams and decals

- Particles: `cryless::Particles { rate, life, velocity, spread, fall, size, color }` on an object with `Pos`. `rate` is how many per second, `life` how long each lasts, `spread` how much they vary from `velocity` and `fall` how much they fall (negative rises). `end` is the size at the end, in times of `size` (0 shrinks to nothing, 3 opens like smoke). Without `image` they are small glowing cubes. They keep coming until the object or the component leaves; a new emitter already appears full (`start: w.tick()` makes it begin empty), and moving it drags the ones already out (short effects and marks left behind: page `recipes`). `burst: 40` sends 40 at once at `start`, and `rate` is not read. `stop: w.tick()` ends a stream without erasing what is out.\n  A path, size or color of your own: on the same object, `Surfaced` with a `w.load_surface` that defines `fn particle(p: Speck) -> Speck`. `Speck` has `at`, `origin`, `size`, `color` (alpha fades a picture and shrinks a cube), `age`, `life`, `seed` (0 to 1, one of each), `time` and the `values` of the `Surfaced`. Whirls, shapes to start from, wind, drag and color over life are all written there.\n```wgsl\nfn particle(p: Speck) -> Speck {\n    var s = p;\n    let turn = p.seed * 6.283 + p.age * 3.0;\n    s.at += vec3f(cos(turn), 0.0, sin(turn)) * p.age;\n    s.color = vec4f(mix(p.color.rgb, p.values.rgb, p.age / p.life), 1.0);\n    return s;\n}\n```
  On the same object, `cryless::ParticleBody { lit: true, bounce: Some(0.3) }` makes the light (sun, ambient, lamps) fall on them instead of glowing by themselves, and makes them land on `Solid` boxes and on the terrain under the emitter, with one bounce. They go through walls and other shapes.
- Textured particles (fire, smoke, snow, leaves, magic): `image: Some(p)`, from `w.load_image`, a PNG with transparency. Each becomes a square facing the camera, which fades in and out, in the `color` you give, without receiving scene light. `add: true` adds light (fire, spark, magic); without it, it covers what is behind (smoke, dust). With an animated image, each particle starts its own from the first drawing; to go through all of them during its life, use `per_second` equal to drawings ÷ `life`. `spin` rotates, in degrees per second. Good fire is often two objects: flame with `add` and, above, dark smoke with `end: 3.0`. They show on top of glass and of half transparent things, even behind them.
- Beam: an object with `Pos` (where it starts) and `Beam { to: [x, y, z], ..Beam::default() }` draws a self glowing line, in the object's `Color`. Shapes, mixing the fields: laser (the default, with a thin `width`), lightning (`Beam::lightning(to)`; `flicker: 12.0` makes it shake, `seed` changes the drawing), electric arc (`jagged: 0.4, strands: 3, flicker: 20.0`), twisted chain (`twist: 0.4, turns: 4.0, strands: 2, speed: 3.0`), tracers (`dash: 0.6, speed: 30.0`), jump arc (`bend: 3.0`), a tapering jet (`width: 0.5, tip: 0.0`), chain or arrows (`image: Some(p)`, which repeats every `width` meters and moves with `speed`). Remove the object to end it. It neither lights nor casts shadow: put a lamp next to it. `sky.bloom` gives the halo.
- Decal: an object with `Pos` and `Decal { image, size: [width, reach, length] }` paints what is inside the box (without `image`, a disc). It looks down, with the top of the image toward +Z; on a wall facing -Z, `Rotation` of -90 in X (then turn in Y for the others). `Color` tints, `Opacity` fades. Decals and spot lights use up to 255 images in all; each drawing of an animated image counts as one.

### Materials and images

- Half transparent: component `cryless::Opacity(x)`, from 0 to 1, on `Shape` or `Model` (building preview, ghost). Casts no shadow.
- The emission of a `.glb` glows in the dark, entirely or only where the emission texture says (eyes, screens, windows). The `Material`'s `glow` adds on top. It does not light the surroundings: put a `Light`.
- A half transparent material in a `.glb` (`BLEND`: glass, veil, hair) mixes with what is behind by the image's alpha. Two layers of it in the same model may come out in the wrong order: for leaves and grilles, use cutout (`MASK`).
- Texture (no feature): `let p = w.load_image(include_bytes!("../resources/texture.png"));` in `setup`; in the `Material`: `pattern: Some(Pattern::Image { image: p, size, relief: Some(n) })` with `Color([1.0; 3])`. One image every `size` meters, on `Shape` or `Terrain`. Make PNGs that tile without seams, of the material your world has: it is what most removes the toy look.
- Pixel art: `w.pixelated(p)` shows the image in squares close up instead of blended (on `Shape`, `Terrain` and particles). A `.glb` whose sampler says nearest already does.
- Animated image: `let p = w.load_sheet(include_bytes!("../resources/water.png"), [columns, rows], per_second);` instead of `load_image`. The PNG has the drawings in equal columns and rows, from the top left corner. The same `p` serves in everything that takes an image: `Pattern::Image` (water, screen, lava), `relief` (waves), `Decal`, `Beam`, `Spot` and `Particles`. All show the same drawing at the same time, except particles; for torches out of step, load the sheet again with another speed. Light probes see only the first drawing.
- Glowing image (screen, sign, lava): `glow` in the same `Material` as the `Pattern::Image` lights the image with its own colors; `[1.0; 3]` shows it as it is.
- Normal map: `relief` above is another `load_image` image, with the same drawing and size as the color; `None` stays flat. It is the glTF standard (green up; flat is `[128, 128, 255]`). Sun and lamp light respond to every bump, with or without `exposure`. Make it from the material's height (brick joint, grain, dent): at each point, `normalize([height left - right, height below - above, 1 / strength])`, stored as `(v * 0.5 + 0.5) * 255`. In a `.glb`, put the color and the map in the model's material (in Blender, a Normal Map node connected to the Principled) and the engine reads them by itself. A large surface without texture looks like plastic: give color and relief to the ground, walls and characters.
- Glass: `Material { refraction: 0.5, ..Default::default() }` bends what is behind (feature `effects`); `Opacity` says how much of the surface itself shows. Only solid things show through it.

### Image effects (feature `effects`)

- The items of this list (bloom, edges, `exposure`, `auto_exposure`, `contact`, `focus`, `reflections`, `bounce`, `Probes`, `antialias`, `msaa`, `taa`, `smaa`, `saturation`, `contrast`, `warmth`,
  `shafts`, `motion_blur`, `w.passes`) need the `effects` feature in the game's `Cargo.toml`; without it, `describe` warns `effects_off`.
- In `bloom`, `exposure`, `contact` and `soft`, 0 is off and 1 is normal: turn on only those that serve the scene, and find the strength with `compare`.
- Bloom: `w.sky.bloom` spreads the light of what is nearly white (lamp, `glow`). Smooth edges: `w.sky.smooth = true;`. Text and menus stay sharp.
- Realistic look: `w.sky.exposure`. If the image came out washed out or without contrast, lower sun, ambient and lamps before giving up on it, and see `contrast`. Light goes past white and a film curve brings it back. Ceilings, not targets: `sun_color` above 1.3, `ambient` above 0.2 or a lamp above 4.0 tends to wash out colors. `Material` with `metal: Some(1.0)` becomes metal, which reflects the sky (the lower the `roughness`, the more mirror). A model uses the metal, roughness (number and map) and occlusion of the GLB itself; the `Material` replaces only what it states, so `Material { glow, ..Material::default() }` lights up the model and keeps the rest. `w.sky.ambient` is the light from above and `w.sky.ground` the one from below.
- Automatic exposure: `w.sky.auto_exposure = 1.0`, together with `exposure`. A dark place brightens and a bright one darkens, up to 8 times, in about a second of game; 0.5 does half. `exposure` becomes the adjustment on top. A night that must stay dark: use less, or none. `shot` already comes adapted.
- Shadow in corners and under what touches: `w.sky.contact`; if it blotches what is far, end it at `w.sky.contact_far` metres. Camera focus: `w.sky.focus`, in meters to what stays sharp; 0 leaves everything sharp. To lean the horizon: `w.camera.roll`, in degrees to the right.
- Your own screen effects: `w.passes`, see "Screen passes".
- Object reflections: `w.sky.reflections` mirrors on smooth surfaces (`Material` with low `roughness`; `metal` mirrors more) what shows on screen. What is off screen or hidden does not reflect.
- Bounced light: `w.sky.bounce` carries the light and color of a surface to its neighbors (up to 2 m, only from what shows on screen).
- Light probes: an object with `Pos` and `Probes { size: [width, height, length], spacing: 2.0 }` makes a box of points that see what stands still around. Inside it, that light replaces `ambient` and `ground`: a closed room is dark except where light enters, and a red wall tints what is near, even off screen. Needs `exposure`. Only the first box counts, with up to 256 points (the spacing widens by itself). What has `Walker`, `Body` or a playing clip receives the light but does not enter it. They are redone when something they see changes (light, sky, still object): it costs about a tenth of a second on a weak PC, so do not animate `sky` or move scenery every step with them on. With `w.sky.probes_per_frame = 8`, the window redoes 8 points per frame and shows the old light until done, without stopping the game; the first time is still all at once. Thin walls may leak light. With `w.sky.local_reflections`, a smooth surface inside the box mirrors what is seen from its middle, not the sky (along with `reflections`, it covers what the screen does not show).
- Color correction: `w.sky.saturation`, `contrast` and `warmth` (-1 to 1; 0 changes nothing).
- Light shafts in the air: `w.sky.shafts` shows the sun cut by shadows and a halo on lamps. Only in front of objects, not against the background.
- Motion blur: `w.sky.motion_blur` blurs what moves on screen because the camera moved; an object that moves by itself stays sharp.

### Jagged edges

- MSAA: `w.sky.msaa = true` samples the edge of each object 4 times; cheaper than `antialias`.
- TAA: `w.sky.taa = true` mixes consecutive frames; smooths edges and fine detail, and follows what moves. With `w.render_scale` below 1, it rebuilds the image at screen size from the smaller scene: sharper than just stretching, with fewer shaded pixels; what is thinner than a pixel of the smaller scene comes out weak. Animation poses, particles and half transparent things may leave a trail.
- SMAA: `w.sky.smaa = true` finds the edges of the finished image and smooths along them; better than `smooth`, which it replaces.
- Edges that do not shimmer: `w.sky.antialias` (up to 1) draws the scene larger and shrinks it. Expensive: 1 draws four times the pixels. `smooth` is the cheap one.

## Your own surface

`w.load_surface(wgsl)` in `setup` and the `Surfaced` component on an object with `Shape` or `Model`: your shader says what is on the surface, and the engine keeps doing light, shadow, decals and fog.

```rust
use cryless::{Color, Id, Pos, Shape, Surfaced, World};

/// Waves: `displace` moves the vertices (in world meters), `surface` paints.
const WATER: &str = r#"
fn wave(at: Point) -> f32 { return sin(at.world.x * 2.0 + at.time * at.values.x); }
fn displace(at: Point) -> vec3f { return vec3f(0.0, wave(at) * 0.1, 0.0); }
fn surface(at: Point, base: Surface) -> Surface {
    var s = base;
    s.color = base.color * (0.8 + 0.2 * wave(at));
    s.roughness = 0.1;
    return s;
}
"#;

fn pool(w: &mut World) -> Id {
    let surface = w.load_surface(WATER);
    let own = Surfaced { surface, values: [3.0, 0.0, 0.0, 0.0] };
    w.spawn((Pos::default(), Shape::Box([8.0, 0.2, 8.0]), Color([0.1, 0.4, 0.6]), own))
}
```

- `relight(at, s, light)`, a third function: `light` is what sun, shadows and lamps left on the pixel, and what it returns is what shows, before `glow` and fog. Steps of light and dark, hatching, a rim, flat color that no light touches (`return s.color;`). With the realistic look (`exposure` above 0) `light` is linear and before the tone curve.
- `Point`: `world` and `normal` (of the world), `local` (of the object, in meters), `uv`, `time` (game seconds) and `values` (the four numbers of the component).
- `Surface`: `color`, `alpha`, `normal`, `roughness`, `metal`, `glow`, `through` (color of the sun that goes through from behind or wraps around, as in leaves and skin; goes through up to about 30 cm of thickness) and `sheen` (shine on edges seen from the side, as in cloth). It arrives with what the object would already have (color, texture, `Material`); change only what you want.
- `picture(uv, level)` reads the object's own image anywhere, also in `displace`: that of its `Pattern::Image` or its model's texture, white without one; `level` 0.0 is the sharpest. Move, warp or repeat it, or keep in it data of your own: heights, a mask of where to dissolve, a table of colors.
- Ready to call in `surface`: `as_water(at, base)` (small running waves), `as_skin`, `as_leaf` and `as_cloth`. E.g.: `return as_leaf(at, base);`.
- Alpha below 0.5 cuts out, in the shadow too; with `Opacity`, it fades. The shadow does not know `base.color` or `base.normal`: cut by `local`, `uv`, `time` or `values`.
- `displace` does not redo the normal (give yours in `surface`) nor changes collision, `describe` or clicks. A vertex that does not exist does not move: a box only has its corners; for waves use a `Model` with a dense mesh or a sphere.
- It takes the place of `Pattern::Checker` and `Grid`; `Pattern::Image` and the model's texture arrive in `base.color`. It does not work on `Terrain`, particles or `Beam`; light probes see the object without it.
- Your code sees only `Point`, `Surface`, `picture`, the `as_*` looks and what it declares; the rest of the engine's shader is out of reach, so engine changes do not break it. Your functions may have any name.
- WGSL with an error does not crash the game: the object comes out without the surface and `describe` warns `bad_surface` with the line. No `@binding` or `override`.
- Cost: each surface is a separate draw, the scene stops choosing what is visible on the card and, if the code reads `at.time`, shadows are redone every step.

## Screen passes

`w.passes` is a list of your own effects over the image, in order, under texts and menus (feature `effects`). Each reads what the previous one drew.

```rust
use cryless::{ScreenPass, World};

/// What is far turns gray.
fn faded(w: &mut World) {
    w.passes = vec![ScreenPass::new(
        "fn effect(uv: vec2f) -> vec3f {
            let c = color(uv);
            let far = smoothstep(value().x, value().x * 2.0, depth(uv));
            return mix(c, vec3f(dot(c, vec3f(0.33))), far);
        }",
    )];
    w.passes[0].values = [20.0, 0.0, 0.0, 0.0];
}
```

- The code defines `fn effect(uv: vec2f) -> vec3f`; `uv` goes from 0 to 1, from the top left corner. It may call `color(uv)`, `depth(uv)` (meters from the camera to the solid seen there), `place(uv)` (the point in the world), `normal(uv)` (the face there, without smoothing), `motion(uv)` (how much that point moved on screen since the previous frame, in `uv`), `previous(uv)` (what this same pass wrote in the frame before: trails, smears, slow fades, simulations on the screen; black at first), `time()`, `size()` and `value()`.
- `before_tone: true` runs before the film curve and the bloom: with `sky.exposure`, `color` is the light and goes past 1. The default runs on the finished color. All the before ones run before the others.
- `values` changes every frame without compiling again: change the numbers, not the code text.
- Thousands of copies of a thing (blades of grass, a crowd, shots, blocks): one object each with the same `Shape` or `Model`; they are drawn together. What differs is the data of each: `Color`, `Material`, and these four `values`, which a surface may read as an age, a seed or a state.
- Glass and half transparent things do not enter `depth`. Where there is nothing, `depth` is very large.
- It cannot have its own `@binding` or `override`. Find the pass live with `set` (`field` `passes`), which answers the error with its line; in code, one that does not compile is ignored and `describe` warns `bad_effect`. They do not go into the save.
- Each pass draws the whole screen: on a weak card, measure with `draw_time`.
