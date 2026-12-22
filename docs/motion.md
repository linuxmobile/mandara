# Motion

Open **Studio → Motion** to choose a preset. Each one is a tile with its name
and a line on how it feels; point at a tile to preview it without changing
anything, click it to use it.

| Preset               | How it feels                                                                    | What it sets                                                                                                           |
| -------------------- | ------------------------------------------------------------------------------- | ---------------------------------------------------------------------------------------------------------------------- |
| **Default**          | Mandara's balanced spring with a soft landing                                   | The shipped spring, with Material's 40 ms list stagger                                                                  |
| **Snappy**           | Quick and firm, settling almost at once                                         | Stiff, well damped, played 1.3× faster                                                                                 |
| **Smooth**           | Slow and silky, with no bounce                                                  | Soft and fully damped                                                                                                  |
| **Bouncy**           | Playful springs that swing past and back                                        | Lightly damped                                                                                                         |
| **Subtle**           | Brisk and calm, barely any overshoot                                            | Well damped, played 1.4× faster                                                                                        |
| **Corniche tide**    | Everything rises like a swell, lists rolling in wave after wave                 | A slow swell (a little extra mass); content rises from below, a strong cascade, some parallax                          |
| **Lighthouse sweep** | A quick beam sweeps across, lighting each row in turn                           | A fast, firm spring; content sweeps in from the side where reading starts, with the longest cascade                    |
| **Felucca drift**    | Heavy and unhurried: surfaces glide in on a slant, content trailing like a sail | A heavy, slow spring played at 0.9×; content drifts in on a slant from the side where reading ends, with deep parallax |
| **Magnetic**         | Pulled into place with one crisp tick past and back                             | A very stiff, lightly damped spring: a fast pull and one short overshoot, with a little stretch                        |
| **Mercury**          | Liquid metal: shapes stretch as they travel and round off at rest               | A lively spring with strong liquid stretch, a light cascade and parallax                                               |
| **Raindrop**         | Drops in from above and lands with an elastic bounce                            | The bounciest spring; content drops in from above and lands past its rest, with a cascade and some stretch             |

A preset writes its values (stiffness, damping, mass, animation speed and the
choreography below) and nothing else: reduce motion, follow system
preference, motion intensity and the per-surface speeds stay yours. Editing
any of its values afterwards shows **Custom**, and your existing tuning is
preserved on upgrade.

The six choreographed presets reach further when you let them. Under
**Presets**, _Presets style the dock and wallpaper_ (on by default) also sets
each one's [dock animations](#dock) and wallpaper transition. Corniche tide uses Tide. Lighthouse sweep uses Wipe. Felucca drift uses Dissolve. Magnetic uses Glitch. Mercury uses Shatter. Raindrop uses Ripple. _Presets style windows too_ (off by
default) also sets the matching [window animations](#windows). The five
classic presets change only `[motion]`. The two switches are
`[motion] preset_desktop` and `preset_windows`. From the command line, `mandara msg motion presets`
lists them (with the one in use) and `mandara msg motion preset tide` applies
one by its id: `default`, `snappy`, `smooth`, `bouncy`, `subtle`, `tide`,
`lighthouse`, `felucca`, `magnetic`, `mercury` or `raindrop`.

The live preview slides a dot and brings in a row of tiles with your current
spring and choreography, or with the preset under the pointer. **Replay**
starts it again; **Reset preview** returns it to its starting point. Changing
the controls replays it automatically. The preview stops when hidden and is
released when you leave the page.

## Material motion

Under **Motion scheme** (Studio → Motion → Springs) you pick which Material 3
motion scheme the shell plays. **Expressive** (the default) lets movement
overshoot a little; **Standard** is calmer, with no visible bounce, for dense
or utility work. Colour and opacity never overshoot in either scheme. It
switches Mandara's own surfaces and the Material 3 widgets (buttons, chips,
menus, sheets, sliders) together. The
same choice is `[motion] scheme = "expressive"` or `"standard"`; your spring
tuning, intensity and speed still apply on top.

The scheme selects between the official M3 motion tokens, which the shell's
surfaces share: spatial springs (position, size and shape) in fast, default
and slow speeds, and effects springs (colour and opacity) in the same three.
A small element uses fast, part of a screen default, and a whole-screen
transition slow. Menus and cards use a container transform: the surface grows
out of the point or control that opened it while its content fades in on the
effects spring.

| Token           | Expressive (ratio / stiffness) | Standard (ratio / stiffness) | For                                                   |
| --------------- | ------------------------------ | ---------------------------- | ----------------------------------------------------- |
| Spatial fast    | 0.6 / 800                      | 0.9 / 1400                   | Presses, thumbs, highlights, icon micro-motion         |
| Spatial default | 0.8 / 380                      | 0.9 / 700                    | Cards expanding, lists making room, menus opening      |
| Spatial slow    | 0.8 / 200                      | 0.9 / 300                    | Whole-screen transitions, a hero crossing the screen   |
| Effects fast    | 1.0 / 3800                     | 1.0 / 3800                   | State layers, icon fills, short labels fading         |
| Effects default | 1.0 / 1600                     | 1.0 / 1600                   | A container changing tone, content cross-fading        |
| Effects slow    | 1.0 / 800                      | 1.0 / 800                    | Scrims, whole-screen fades                             |

A few springs are deliberately not tokens, because their job is not a
transition:

- Indicator dots and a fading dock icon stay critically damped: an overshoot
  would draw a stray fourth dot or a flicker.
- Closes and exits are critically damped (or use `set_exit_target`), so a
  closing surface never swings back into view.
- The wrong-password shake and the installer's finished bounce are
  underdamped on purpose: they are the feedback.
- Gauges, lyric scrolling and media scrubbing smooth incoming data rather
  than animate a transition.

## Choreography

Under **Choreography**, four controls shape how content enters on top of the
spring. They are worked out from each surface's own spring as it moves, so
they add no timers, and every surface still comes to rest exactly where it
would without them.

Entrance decides where entering content comes from. _From its button or
edge_ (the default) keeps each surface's own path. _Rise from below_,
_Drop from above_ (it lands on the spring's overshoot, so a loose spring
bounces), _Sweep from the reading side_, and _Drift in on a slant_ move the
content of drop-down panels, the launcher, notification popups, and
on-screen displays from that direction instead. Sideways entrances mirror
in right-to-left languages.

With Cascade, lists, tiles, and cards arrive one after another instead of all
at once. That covers the blocks of every panel, sidebar cards, launcher rows and grid
tiles, and notifications arriving together. It ships at the Material 3 Expressive
default (a 40 ms step between rows, capped at six), and lowering it tightens the
cascade; at 0 everything arrives together. The last one still lands as
its surface finishes opening.

Liquid stretch stretches moving shapes along their travel and rounds them off
at rest. Drop-down panels lead the way they pour, and the launcher's
selection stretches and thins as it hops between rows.

Parallax makes content trail its surface and settle a beat later, inside
drop-down panels, the launcher, and notification popups.

All three amounts run from `0` (off) to `1`. Cascade starts at `1` (the
Material 3 Expressive stagger); liquid stretch and parallax start at `0`.
Motion intensity scales them too, and with reduced motion they are off
entirely: transitions are instant.

## Accessibility and surfaces

**Reduce motion** applies transitions instantly. **Follow system preference**
also honours the desktop portal's reduced-motion setting, including changes
made while Mandara is running. If the portal is unavailable or has no
preference, your own choices still apply. **Motion intensity** softens
overshoot and choreography as it approaches zero; at zero transitions are
instant.

Under **Surface transitions**, adjust playback speed separately for the bar,
panels, sidebar, launcher, dock, notifications and on-screen displays. Zero
makes that surface's transitions instant; 1 keeps the global speed; 2 doubles
it. These controls cover surface opening, closing and movement. Plugin content
keeps its own animation settings and still respects global reduced motion.
The dock's own animations have their styles under **Dock** below, and
**Studio → Dock** still switches the launch and attention feedback off.

Mandara's springs can change target halfway through a transition while keeping
their velocity. Damping controls overshoot and Animation speed controls timing;
fixed durations, easing curves and artificial delays are not applied to springs.
Drop-down panels and the sidebar bounce only as they open: closing, they move
at the same pace but stop as soon as they reach the bar or screen edge, so they
never swing back into view.

The config lives under `[motion]`, with `follow_system = false`,
`intensity = 1.0` and `scheme = "expressive"` by default. The seven `[motion.surfaces]` speeds default to
`1.0` and accept `0.0` through `3.0`. `[motion.choreography]` holds
`entrance` (`anchor`, `rise`, `drop`, `sweep` or `drift`; default `anchor`)
and `stagger` (default `1.0`, Material's stagger), `stretch` and `parallax`
(`0.0` to `1.0`; default `0.0`).
Files without it load as before. For example:

```toml
[motion]
follow_system = true
intensity = 0.5

[motion.surfaces]
dock = 0.0
launcher = 1.5

[motion.choreography]
entrance = "rise"
stagger = 0.55
parallax = 0.4
```

## Windows

**Window animations** (the _Windows_ group) sets how windows open, close,
move and switch workspaces: _Your compositor's own_ (the default: Mandara
writes nothing), _Fade_, _Swell_ (rise from below), _Beam_ (a quick sideways
sweep), _Drift_ (a slow, eased glide), _Snap_ (zoom past and back),
_Liquid_ (a springy zoom) or _Drop_ (fall in and bounce). **Window animation
speed** plays the style faster or slower (0.25× to 3×).

These lines go only into Mandara's generated drop-in, never into your own
config, and only for compositors whose own checker accepted them:

| Compositor                  | What Mandara writes                                                                                            | Checked with                      |
| --------------------------- | -------------------------------------------------------------------------------------------------------------- | --------------------------------- |
| MangoWM                     | `animation_type_open/close` (slide, zoom or fade), fades, durations, Bézier curves, zoom ratios, tag direction | `mango -p`                        |
| Niri                        | `window-open` / `window-close` (duration and curve), springs for `window-movement` and `workspace-switch`      | `niri validate` (26.04)           |
| Umbriel                     | `[animation.windows_in/out]` (style, scale, curve, duration), `windows_move` / `windows_resize` and `workspaces` | `umbriel config validate`         |
| Hyprland 0.55+ (Lua config) | `hl.curve` Bézier curves and `hl.animation` for windowsIn/Out/Move, fadeIn/Out and workspaces                  | `Hyprland --verify-config` (0.57) |

Older Hyprland setups (hyprlang) get none, since no Hyprland that reads that
format was available to check them; Studio says so. Sway, River and labwc
have no window animations, COSMIC and Plasma set their own, and Mandara can't
set them on Aqueous yet: on those the controls stay visible with
the reason instead. With _Compositor → Effects → Animations_ off, nothing is
written. MangoWM picks the edge a window slides from itself, and Niri has no
slide or zoom of its own, so it gets each style's timing and springs.

The config is `[compositor.look.windows]` with `style` (`compositor`, `fade`,
`swell`, `beam`, `drift`, `snap`, `liquid`, `drop`) and `speed`.

## Wallpaper change

The **Wallpaper change** card shows the same settings as _Studio →
Wallpaper_: random transition each change, the fixed transition, where it
starts and its length (`wallpaper.random_transition`, `transition`,
`transition_origin`, `crossfade_ms`). With **Random transition each change**
on, every wallpaper switch picks a different effect (never the same one
twice in a row when another choice exists); your chosen transition is kept
for when the toggle is off. A slideshow that uses its own transition still
uses that style.

| Transition | How it looks                                                                                                                                                                           | Drawn by   |
| ---------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ---------- |
| Fade       | The new wallpaper fades in                                                                                                                                                             | Compositor |
| Wipe       | The new wallpaper sweeps in from the reading side                                                                                                                                      | Compositor |
| Grow       | A rounded window opens from the centre while the new image settles from a slight zoom                                                                                                  | GPU        |
| Ripple     | A wave spreads from the pointer or the centre, refracting both images, with a bright ring on its crest                                                                                 | GPU        |
| Tide       | A noise-edged wave rises from the bottom with foam on its crest                                                                                                                        | GPU        |
| Tear       | A jagged rip runs down the old image; both halves bend apart, then slide away and fall, with a paper-white torn edge and a drop shadow                                                 | GPU        |
| Glitch     | Scan bands shear sideways with a brief red and cyan split, then settle on the new image                                                                                                | GPU        |
| Shatter    | The old image cracks into 40 to 120 Voronoi shards (more on bigger screens and at a higher motion intensity) that burst from the origin, spin, catch the light on their edges and fall | GPU        |
| Dissolve   | The old image burns away along a noise edge that glows in the theme's accent                                                                                                           | GPU        |
| Sketch     | See [below](#sketch-wallpaper-transition)                                                                                                                                              | GPU        |

The GPU transitions are one fragment shader that samples the old and new
desktops and computes each pixel, so there are no pieces and no seams
between them. The GPU wallpaper (`MANDARA_WALLPAPER_RENDERER=gpui`) draws
them itself. The default software wallpaper opens a temporary GPU surface
(`mandara-wallpaper-transition`, on the background layer just above the
wallpaper, with no input and no exclusive zone) only while one plays: its
first frame is exactly the desktop you had (wallpaper, clock and widgets) and its last exactly the new one, after which the planes take the
new desktop in one commit and the surface closes with its textures.
Nothing of it stays in memory or on the GPU. If that surface can't open,
the planes draw a cheaper equivalent instead: Ripple, Tide and Tear as a
crop of the new image, the others as a fade. After three failures in a row
the shell stops trying until it restarts; `MANDARA_WALLPAPER_OVERLAY=0`
turns the surface off. On MangoWM the generated config keeps compositor
animations, shadows and blur off this surface too.

Glitch never flashes: brightness pulses at most three times a second and
by at most 6 %, and every band switches from the old image to the new one
once. **Motion intensity** scales how far pieces move and how many shards
a Shatter makes. With reduced motion every change is a plain fade (None
still cuts). `transition_origin` is `center` or `pointer` (the pointer's
place on the desktop, else the centre).

## Dock

When the dock is on, the **Dock** group on the Motion page picks a style for
each of its animations. They play at the dock's speed under **Surface
transitions** (zero makes them instant), stop while the dock is hidden, and
with reduced motion every one of them is off: changes apply at once. At rest
the dock always sits exactly where and how it would without them.

| Setting                       | Styles (default first)             | What moves                                                                                                                                                 |
| ----------------------------- | ---------------------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------- |
| **Opening apps**              | _Bounce_, _Pulse_, _Ripple_, _Off_ | A launching app's icon hops, swells and settles, or sends rings out from under it, until its first window appears                                          |
| **Apps asking for attention** | _Bounce_, _Pulse_, _Wiggle_, _Off_ | An app with an urgent window or a critical notification calls you in short bursts with a rest between them                                                 |
| **Running indicators**        | _Grow_, _Fade_, _Instant_          | The dots (or bar) under an app grow in as it opens windows and shrink away as it closes them                                                               |
| **Minimizing**                | _Dip_, _Pulse_, _Off_              | The app's icon squashes into the dock and springs back, or swells once, when one of its windows minimizes (the window's own animation is the compositor's) |
| **Adding and removing**       | _Grow_, _Fade_, _Instant_          | New icons grow in, removed ones shrink out, and the others slide over, also after you drag one to a new place                                              |
| **Showing and hiding**        | _Slide_, _Fade_, _Zoom_            | The dock slides in from its edge, fades in place, or grows out of its edge while fading in, for auto-hide too                                              |
| **Hover**                     | _Off_, _Lift_, _Highlight_         | The icon under the pointer rises a little (`dock.hover_lift`, 0–16 px, 6 by default) or gets a soft plate behind it, on a spring, on top of magnification  |

**Animate opening applications** and **Bounce for attention** in **Studio →
Dock** still turn the first two off, whatever their style. The icons the dock
shows when it opens appear at once; only icons that come and go afterwards
are animated.

The six presets from **Corniche tide** on each carry a matching set of dock
animations: Tide pulses and rolls icons in on springs, Lighthouse sends
ripples and fades, Felucca fades and sways for attention, Magnetic bounces,
wiggles and dips, Mercury pulses and zooms the dock out of its edge, and
Raindrop bounces, dips and zooms. The classic presets leave the dock as it is,
and no preset changes your **Hover** choice.

They live under `[dock.motion]`: `launch` (`bounce`, `pulse`, `ripple`,
`none`), `attention` (`bounce`, `pulse`, `wiggle`, `none`), `indicator`
(`spring`, `fade`, `none`), `minimize` (`dip`, `pulse`, `none`), `items`
(`spring`, `fade`, `none`), `reveal` (`slide`, `fade`, `scale`) and `hover`
(`none`, `lift`, `highlight`). Docks from before keep their bounces and
slide, gain the indicator, minimize and icon animations, and have no hover
feedback until you pick one:

```toml
[dock.motion]
launch = "ripple"
attention = "wiggle"
reveal = "scale"
```

## Sketch wallpaper transition

**Sketch** (the _Transition_ choice in the **Wallpaper change** card, and in
**Studio → Wallpaper → Fit & effects**) draws line art of the new
wallpaper first, over the old one washed in paper or night, then fills the
image in. The lines are the picture's edges, found per pixel on the GPU.
A small helper image (the distance from the nearest line, at half the
screen's resolution) is made once per change on the job that loads the
wallpaper, uploaded with the images and dropped.

| Setting                | Choices (default first)                                                                      | What it does                                                                         |
| ---------------------- | -------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------ |
| **Line colour**        | _Theme accent_, _Ink black_, _White_, _The wallpaper's own colour_                           | Dark lines draw over a paper-light wash, light ones over a dark wash                 |
| **Line thickness**     | 2 px (0.5 to 6)                                                                              | How thick the strokes are                                                            |
| **Glow**               | on                                                                                           | A soft halo under the lines                                                          |
| **Drawing order**      | _Top to bottom_, _From the centre_, _From the pointer_ | Which lines are drawn first                                                          |
| **Drawing vs filling** | 0.55 (0.2 to 0.85)                                                                           | The share of **Transition length** spent drawing; the rest fills the image in        |
| **Fill style**         | _Watercolour bleed from the lines_, _Fade in_, _Wipe along the strokes_                      | How the image arrives once its lines are drawn                                       |
| **Keep the outline**   | off                                                                                          | Leaves a faint copy of the lines over the wallpaper afterwards (it does not animate) |

Sketch reads best with a longer **Transition length** (1.5 to 2 s). With
reduced motion it is a plain fade. The
options live under `[wallpaper.sketch]`:

```toml
[wallpaper]
transition = "sketch"
crossfade_ms = 1800

[wallpaper.sketch]
ink = "wallpaper" # accent, ink, white, wallpaper
line_width = 2.5
glow = true
draw_order = "top-down" # top-down, center, pointer
draw_share = 0.55
fill_style = "bleed" # fade, bleed, wipe
keep_outline = false
```
