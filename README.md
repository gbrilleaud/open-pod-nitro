# Open-Pod Nitro

**English** · [Français](README.fr.md)

Open-Pod Nitro is a community variant of **[Open-Pod](https://github.com/wberger/open-pod)**, the
Rust re-implementation of [*POD*](https://en.wikipedia.org/wiki/POD_(video_game)) (Planet of
Death, 1997). It keeps Open-Pod's game and adds a catch-up nitro, HD textures with relief, dynamic
skies, sparks, your own music, split screen for up to four players and a Vulkan renderer.

<p align="center">
  <img src="screenshots/nitro-race.jpg" alt="A race on ALDERON, sparks flying from a collision"><br>
  <em>ALDERON with HD textures, the HD interface, the vector font and the new sparks</em>
</p>

## Thank you, Open-Pod

**Nitro exists only because Open-Pod does.** Huge thanks to
[Wolfgang Berger](https://github.com/wberger), its author, and to everyone who has contributed to it. The
faithful physics and AI, the menus, the game modes, the network play, the file formats: all of
that is their work, and it is remarkable. Nitro only builds on top of it.

- If you want POD as close as possible to the original, play
  **[Open-Pod](https://github.com/wberger/open-pod)**.
- If you like what you see here, go and give [the original project](https://github.com/wberger/open-pod) a star.
- Problems with Nitro belong [here](https://github.com/gbrilleaud/open-pod-nitro), not in
  Open-Pod's issue tracker.

Open-Pod in turn thanks [Nico Bendlin](https://nicode.net/) and
[Syroot](https://gitlab.com/Syroot) for documenting POD's data formats. So do we.

## Before you start

- **You need your own copy of POD.** Nothing of the original game is included.
  [GOG](https://www.gog.com/game/pod_gold) and the
  [Ubisoft Store](https://www.ubisoft.com/games/pod-gold-edition) sell POD Gold.
- **No HD pack is included either.** HD images are derived from the game's own, so they cannot be
  distributed. Nitro gives you the tools to make them from your copy. The screenshots here use
  such locally made packs.
- Nitro is not affiliated with or endorsed by the rights holder of POD, nor by Open-Pod's author.
- Like Open-Pod, Nitro is built with AI assistance.

Based on Open-Pod 1.3.0. Nitro has so far been tested on Windows only; Linux and macOS are
untested.

## Contents

- [What Nitro adds](#what-nitro-adds)
- [Installation](#installation)
- [Controls](#controls)
- [Configuration: nitro.toml](#configuration-nitrotoml)
- [Building](#building)
- [Documentation](#documentation)
- [What a personal pack can do](#what-a-personal-pack-can-do)
- [Licence and credits](#licence-and-credits)

For everything that comes from Open-Pod (game modes, network play, basic options, cheats,
troubleshooting, viewers), see
**[Open-Pod's README](https://github.com/wberger/open-pod#readme)**.

## What Nitro adds

### Catch-up nitro

<img src="screenshots/nitro-boost.jpg" alt="The nitro firing, with flame and smoke at the exhaust" width="720">

A gauge beside the damage display fills from the start, even with an intact car; a setting can ask
for damage first. When it blinks cyan, fire it: a kick of 35 km/h, then two seconds of extra
thrust and torque, with flame, smoke and a gas-bottle hiss. The car can go past its top speed.

- Single races and championships, with a gauge for each split-screen player.
- Not in time attack or network races.
- Times from a race with the nitro enabled do not count as records.

### HD textures with relief

<img src="screenshots/nitro-hd-textures.jpg" alt="BELTANE with the original textures on the left and HD textures on the right">

*Left: the original textures. Right: HD textures made by the game from the same data.*

HD textures come with lit bumps, parallax depth, darkened hollows and reflections, each with its
own strength setting. There are two ways to get them:

- **Let the game make them.** *Options → Graphics* has a button that upscales the tracks and cars of
  your copy with [Real-ESRGAN](https://github.com/xinntao/Real-ESRGAN-ncnn-vulkan), in the
  background while you are in the menus. It takes about ten minutes on an RTX 5070, once. It needs a
  Vulkan graphics card and the `realesrgan-ncnn-vulkan` program
  ([details](docs/nitro/hd-generation.md)).
- **Use a pack.** A pack is a folder with a `pack.toml` and PNG images. The `nitro-pack` tool
  exports the original pages and assembles packs ([format and tools](docs/nitro/hd-texture-packs.md)).

A pack always comes first, page by page; generated textures fill the gaps. Upscaling guesses
details, so some roads stay blurry, and paint may be read as relief.

### HD interface and vector font

- **HD interface:** a pack can replace the images of the menus and the race HUD with versions four
  times finer, in the same places. You make it with `nitro-pack`; the game does not generate it
  yet ([guide](docs/nitro/interface-hd.md)).
- **Vector font:** the texts of the menus and HUD are drawn with the sharp Saira font, which is
  included. Labels painted into the menu images are not affected
  ([details](docs/nitro/fonts.md)).

### Skies and horizon bands

A pack can give each track a panoramic sky (an equirectangular PNG, the layout of HDRI skies) and
an HD version of the band of mountains and buildings on the horizon. Without an HD band, the
original one gets a smooth outline instead of blocky steps. Skies can live in a pack of their own.
They replace the game's sky in races, not in the menus' previews, and they do not move
([guide](docs/nitro/skies.md)).

### Dynamic skies

<img src="screenshots/nitro-dynamic-sky.jpg" alt="ALDERON under a red dynamic sky" width="720">

An alternative to sky images: a sky computed live, with drifting clouds, sun, stars and haze, in
the colours of each track's original sky. Some tracks have thunderstorms, or "emissions" inspired
by *S.T.A.L.K.E.R.*: the sky turns red and pulses. Every value can be changed per track
([guide](docs/nitro/dynamic-sky.md)). There is no rain or thunder sound yet, and lightning does not light the track.

### Track lights and glow

<img src="screenshots/nitro-lamp-shadows.jpg" alt="A dark BELTANE tunnel, without lamp shadows on the left and with them on the right">

*A tunnel on BELTANE: lamps without shadows on the left, with ray-traced shadows on the right.*

- **Placed lights** light the road, walls and cars. Nitro comes with a lamp file for 52 tracks: a light
  where the track's pictures show a tube, a neon or a beacon, in its colour. You can write lamp files
  for any track, and yours come first.
- **Lamp shadows** are ray-traced. They need the OpenGL 4.3 or Vulkan program.
- **The shapes view** (**F10** in a race) takes every texture away: track and cars turn white, lit only by
  the sky and the lamps. With OpenGL 4.3 or Vulkan, ray-traced soft shadows fill the corners.
- **Glow** surrounds bright lights, by default only in tunnels and very dark views.

### Sparks and debris

Hits throw sparks from the point of contact, with debris and dust when they are hard. Scraping along a wall
or another car leaves a continuous stream. There are three styles and an adjustable amount. The effect is
purely visual: handling and damage are unchanged ([details](docs/nitro/impacts.md)).

### Impact sounds and your own music

- **Sounds:** deep thuds for hits, a grinding noise for scrapes and a hiss for the nitro, all
  synthesised by the game, with an adjustable bass level ([details](docs/nitro/sounds.md)).
- **Music:** a different track for each circuit. Create `NITRO/MUSIC` beside the program and drop in
  a file named after the circuit, such as `BELTANE.mp3`. MP3, OGG, Opus, FLAC, M4A and WAV work.
  Nitro includes no music.

### Gamepads

The nitro (**B**) and the next camera (**Y** or **Back**) work on a pad without any setup. Pads 3 and 4 are
fully bound for players 3 and 4. For players 1 and 2, bind the driving under *Options → Controls*,
as in Open-Pod; a button you bind to driving stays with driving.

### Frame counter

**F11**, or a click of the right stick (**RS**), shows or hides the frames per second and the time a frame
takes, at the bottom left beside the speed. It appears once per screen, split screen included, and stays
as you left it from race to race until you close the game.

**Back** (Select) already changes the camera. To use it for the counter instead, put this in `nitro.toml`;
**Y** still changes the camera:

```toml
[fps]
pad_button = "Back"
```

### Hood view

<img src="screenshots/nitro-hood.jpg" alt="The hood view on CITY, under a dynamic sky" width="720">

One more camera, just ahead of the windscreen, with the car's bodywork in sight. Its place is
computed for each car. **F2** steps through the cameras.

### Split screen for up to four players

<img src="screenshots/nitro-four-players.jpg" alt="Four players on BELTANE, one in each quarter of the screen">

Under *Multi Player*, press **SPLIT** repeatedly for 2, 3 or 4 players. Each has their own car, view, HUD,
controls and nitro, in single races and championships. With three, the last quarter stays black.

- Network games still take at most two players per machine.
- The menus can only name and set up the controls of players 1 and 2. Players 3 and 4 use
  `controls.toml`.
- Four views have been run, but driving with four real pads has not been tested yet.

### OpenGL 3.3, OpenGL 4.3 or Vulkan

The game can be built as three programs that sit side by side. Always start `open-pod`; it hands
over to the one chosen in `nitro.toml`, and falls back to OpenGL if that one is missing or cannot run.

| Program | Renderer | Lamp shadows |
|---|---|---|
| `open-pod` | OpenGL 3.3, as in Open-Pod (default) | no |
| `open-pod-gl43` | OpenGL 4.3 (not on macOS) | yes |
| `open-pod-vulkan` | Vulkan, through [wgpu](https://wgpu.rs) | yes, optionally on the card's ray-tracing units (experimental) |

The picture is otherwise the same. The Vulkan program has been tested on one NVIDIA card; driving
with a pad and network play are untested there ([details](docs/nitro/vulkan.md)).

### POD Platinum tracks and cars

Nitro loads the 45 tracks and 43 cars that the fan-made POD Platinum adds, if you copy them from your own
installation into a **copy** of `DATA`. They are not included. The added cars appear in the car swap
screen. Features of Platinum's modified executable (PodKit) are not carried over
([installation guide](docs/nitro/platinum.md)).

## Installation

1. Make a folder for Nitro and copy the game's `DATA` folder into it. Never work in your original
   installation.
2. Download the package for your system from the
   **[latest release](https://github.com/gbrilleaud/open-pod-nitro/releases/latest)** and put its
   contents beside `DATA`:

   | System | Package | Contents |
   |---|---|---|
   | Windows | `open-pod-nitro-windows-x86_64.zip` | the three programs, FFmpeg's DLLs |
   | Linux | `open-pod-nitro-linux-x86_64.tar.gz` | the three programs; needs glibc 2.35 or newer |
   | Linux | `open-pod-nitro-x86_64.AppImage` | the same in one file |
   | macOS | `open-pod-nitro-macos-arm64.zip` | `open-pod.app`, OpenGL 3.3 only; Apple Silicon |

   Releases are built automatically and tested by GitHub's machines, not by hand. You can also
   [build Nitro yourself](#building).
3. Optionally add `Track02.mp3` from your copy of the game for the race music.
4. Optionally, for HD textures made by the game, unpack `realesrgan-ncnn-vulkan` from
   [Real-ESRGAN's release](https://github.com/xinntao/Real-ESRGAN/releases/tag/v0.2.5.0), with its
   `models`, into a `realesrgan` folder beside the program. With the AppImage or the macOS app, give its path in
   `nitro.toml` instead (`tool`).
5. Start the game with a save folder of its own:

```sh
open-pod --data DATA --save-dir SAVES
```

```text
POD-Nitro/
├── DATA/                 a copy of your game's data
├── SAVES/                settings, records and nitro.toml
├── NITRO/
│   ├── MUSIC/            your music (optional)
│   ├── TEXTURES/         your HD texture packs (optional)
│   ├── INTERFACE/        your HD interface packs (optional)
│   └── SKIES/            your sky pack (optional)
├── realesrgan/           the upscaler (optional)
├── Track02.mp3
└── open-pod, open-pod-gl43, open-pod-vulkan
```

Without `--save-dir`, Nitro uses the same folder as Open-Pod (`%APPDATA%\open-pod` on Windows). A
separate folder keeps the two from sharing settings and records.

In network races, use the same Nitro build and the same game data on every machine. Playing against Open-Pod
itself has not been tested.

## Controls

The driving keys are [Open-Pod's](https://github.com/wberger/open-pod#controls). Nitro adds:

| Action | Player 1 | Player 2 | Players 3 and 4 |
|---|---|---|---|
| Nitro | Space, pad B | Enter, pad B | pad B |
| Next camera | F2, pad Y or Back | Insert, pad Y or Back | pad Y or Back |
| Show or hide the frame counter | F11, pad RS | pad RS | pad RS |
| Drive | bind a pad in the options | bind a pad in the options | RT / LT, left stick, RB / LB for gears |

## Configuration: nitro.toml

Nitro's own settings are in `nitro.toml`, in the save folder beside `settings.toml`: `SAVES/nitro.toml`
with the installation above. The file does not exist at first; create it with any text editor.
Every line is optional.

**[`docs/nitro/nitro.toml.example`](docs/nitro/nitro.toml.example)** is a complete file to copy,
with every setting explained (comments in French).

### A short example

```toml
[boost]
kick_kmh = 60.0            # a stronger kick
charge_seconds = 5.0       # a faster charge

[textures]
pack = "../NITRO/TEXTURES/my-pack"

[textures.generate]
enabled = true             # make what the pack lacks

[impacts]
intensity = 1.0            # fewer sparks

[skies]
mode = "dynamic"

[skies.tracks]
BELTANE = "original"       # one track with the game's sky

[music]
default = "My song.mp3"

[music.tracks]
ZED = { file = "Loud.mp3", volume = 0.6 }

[render]
engine = "vulkan"
```

### Good to know

- Write decimals with a point, and paths with `/`. Relative paths start from the save folder, so
  `../` is the folder above it.
- An out-of-range number falls back to its default. A misspelt or unknown key makes the game ignore
  its whole section. The log reports both.
- Most sections are read again at each race. Restart the game after changing `[render]`, `[fonts]`,
  or `[interface]` for the menus.
- Track names are file names: `BELTANE`, `ZED`, `PLANT21`…

### `[boost]`: the catch-up nitro

| Key | Default | Values |
|---|---|---|
| `enabled` | `true` | |
| `key`, `key_player2` | `"Space"`, `"Enter"` | key names as in `controls.toml`; not a key the race uses, and two different keys |
| `pad_button` | `"B"` | `"A"`, `"X"`, `"LB"`…, or `"none"`; not `"Back"` or `"Start"` |
| `damage_threshold` | `0` | 0 to 100: % of damage from which the gauge fills; 0: from the start |
| `charge_without_damage` | `true` | fill from the start in a race without damage |
| `charge_seconds` | `8.0` | above 0, to 600: time to fill, for a car with the top speed below |
| `reference_kmh` | `300.0` | above 0, to 2000: slower cars charge faster, in proportion |
| `boost_seconds` | `2.0` | above 0, to 60 |
| `kick_kmh` | `35.0` | 0 to 200: speed added at once |
| `thrust_kmh_per_s` | `25.0` | 0 to 200: speed gained per second |
| `torque_gain` | `0.5` | 0 to 4: 0.5 is +50 % engine torque |

### `[textures]` and `[textures.generate]`: HD textures

| Key | Default | Values |
|---|---|---|
| `pack` | none | folder of a texture pack |
| `relief`, `parallax`, `cavity`, `shine`, `detail` | `1.0` each | 0 (off) to 4; beyond 2 it soon looks overdone |

| Key in `[textures.generate]` | Default | Values |
|---|---|---|
| `enabled` | `false` | the button in the graphics options turns it on |
| `tool` | none | path of `realesrgan-ncnn-vulkan`, if it is not beside the game or in `realesrgan/` |
| `model` | `"realesrgan-x4plus"` | a model in the tool's `models` folder |
| `cache` | `"hd-cache"` | folder for the results |
| `gpu` | automatic | number of the graphics card |

### `[interface]` and `[fonts]`: menus and HUD

| Key | Default | Values |
|---|---|---|
| `[interface] pack` | none | folder of an interface pack |
| `[fonts] style` | `"vector"` | `"original"` or `"vector"` |
| `[fonts] scale` | `4` | 2 to 8: sharpness of the vector font |

### `[skies]`: skies and horizon

| Key | Default | Values |
|---|---|---|
| `pack` | none | folder of a sky pack; its skies come before the texture pack's |
| `mode` | `"pack"` | `"original"`, `"pack"` (the game's sky if no pack has one) or `"dynamic"` |
| `dynamic` | `"dynamic-skies"` | folder of your own `<TRACK>.toml` dynamic sky settings |
| `panorama_hd` | `true` | use a pack's HD horizon band |
| `panorama_smooth` | `true` | smooth the original band |
| `[skies.tracks]` | empty | `TRACK = "original"`, `"pack"` or `"dynamic"` |

### `[lighting]` and `[bloom]`: lamps and glow

| Key | Default | Values |
|---|---|---|
| `[lighting] enabled` | `true` | |
| `[lighting] intensity` | `1.0` | 0 to 4 |
| `[lighting] cars` | `true` | light the cars too |
| `[lighting] shadows` | `true` | OpenGL 4.3 or Vulkan only |
| `[lighting] built_in` | `true` | use Nitro's own lamp file for the track, if it has one |
| `[lighting] game_lights` | `true` | otherwise, use the lamps in the track's own data |
| `[lighting] shapes` | `false` | start races in the shapes view |
| `[lighting] shapes_key` | `"F10"` | the key that switches the shapes view |
| `[lighting] file` | none | a lamp file, or a folder of `<TRACK>.toml` |
| `[bloom] enabled` | `true` | |
| `[bloom] intensity` | `1.0` | 0 to 4 |
| `[bloom] threshold` | `0.75` | 0.3 to 1: brightness from which a pixel glows |
| `[bloom] everywhere` | `false` | glow in daylight too |

### `[impacts]` and `[sounds]`: hits

| Key | Default | Values |
|---|---|---|
| `[impacts] enabled` | `true` | |
| `[impacts] intensity` | `4.0` | 0 to 4: amount of particles |
| `[impacts] style` | `"trails"` | `"shards"`, `"short"` or `"trails"` |
| `[sounds] enabled` | `true` | |
| `[sounds] nitro`, `impacts`, `bass` | `1.0`, `1.0`, `2.0` | 0 (none) to 2 |

### `[music]`: your music

| Key | Default | Values |
|---|---|---|
| `enabled` | `true` | |
| `folder` | `NITRO/MUSIC` | looked for beside the program, then beside the save folder |
| `default` | none | file for the circuits without their own |
| `[music.tracks]` | empty | `TRACK = "file.mp3"`, `{ file = "file.mp3", volume = 0.6 }` (0 to 4) or `"original"` |

The order is: the circuit's line, a file with the circuit's name, `default`, then the game's own music.

### `[fps]`: the frame counter

| Key | Default | Values |
|---|---|---|
| `shown` | `false` | start with the counter on screen |
| `key` | `"F11"` | the key that shows and hides it; not a driving key |
| `pad_button` | `"RS"` | `"Back"` (Select), `"X"`, `"LS"`…, or `"none"`; not `"Start"` |

A button bound to driving, or chosen for the nitro, keeps that use.

### `[render]`: the renderer

| Key | Default | Values |
|---|---|---|
| `engine` | `"opengl"` | `"opengl"` or `"vulkan"` |
| `opengl` | `"3.3"` | `"3.3"` or `"4.3"` |
| `hardware_rays` | `false` | Vulkan only, experimental: lamp shadows on the card's ray-tracing units |

### Closer to Open-Pod

Some additions are on by default. To turn them off:

```toml
[fonts]
style = "original"
[boost]
enabled = false
[impacts]
enabled = false
[sounds]
enabled = false
[lighting]
enabled = false
[bloom]
enabled = false
[skies]
mode = "original"
panorama_hd = false
panorama_smooth = false
```

## Building

The requirements are [Open-Pod's](https://github.com/wberger/open-pod#building): Rust 1.92 or
newer, CMake, a C compiler, libclang and the FFmpeg 9 development libraries; on Linux, also
ALSA's (`libasound2-dev`). On Windows, point
`LIBCLANG_PATH` at LLVM's `bin` and `FFMPEG_DIR` at a shared FFmpeg build with its headers.

```sh
cargo build --release -p open-pod            # OpenGL 3.3
packaging/nitro/build-opengl.sh              # all three programs, in target/nitro-opengl (Git Bash on Windows)
cargo run --release -p nitro-pack -- --help  # the pack tool

cargo test --workspace                       # real-data tests are skipped without game data
cargo clippy --workspace --all-targets -- -D warnings
cargo fmt --all --check
```

Nitro's logic is in `crates/open-pod-nitro`, the pack tool in `apps/nitro-pack` and the Vulkan
layer in `crates/open-pod-raylib-wgpu`. The rest follows
[Open-Pod's layout](https://github.com/wberger/open-pod#layout), to keep merging its new versions
easy. Work branches start from `develop`.

A push to `main` runs the checks, builds the packages and publishes a release, numbered after
Open-Pod's version: `1.3.0-nitro.1`, `1.3.0-nitro.2`… The macOS package is added afterwards, once
its own checks pass. Changes to documents alone release nothing.

## Documentation

These documents are in French, as is [this README's French version](README.fr.md).

- [`packaging/nitro/readme.txt`](packaging/nitro/readme.txt): the player's manual
- [`docs/nitro/`](docs/nitro/): one document per feature, with its limits
- [`ROADMAP-NITRO.md`](ROADMAP-NITRO.md) and [`NITRO-PROGRESS.md`](NITRO-PROGRESS.md): plans and
  development log

## What a personal pack can do

Cars and skies redone on my own PC with Qwen-Image, scenery upscaled with Real-ESRGAN. **These
textures are not distributed**: Nitro lets you load your own. See how to make
[texture packs](docs/nitro/hd-texture-packs.md) and [sky packs](docs/nitro/skies.md).

<img src="screenshots/nitro-pack-pompeii.jpg" alt="A cream and orange car on POMPEII, under a bright blue sky with white clouds">

<img src="screenshots/nitro-pack-alderon.jpg" alt="A dark car with wide rear wheels on ALDERON's blue road, under a deep red sky">

<img src="screenshots/nitro-pack-city.jpg" alt="Two cars throwing sparks as they touch on CITY, under a blazing orange sky">

## Licence and credits

GPL-3.0-or-later, like Open-Pod; see [LICENSE](LICENSE) and [NOTICE](NOTICE).

- **[Open-Pod](https://github.com/wberger/open-pod)**, copyright (C) 2026 Wolfgang Berger: the game
  Nitro is built on.
- **Saira** (SIL Open Font License), **Real-ESRGAN** and **ncnn**, **FFmpeg**, **raylib** and the
  Rust crates: see [NOTICE](NOTICE) for their licences.
- *POD* and its data belong to their rights holder. Bring your own copy, and please do not share
  packs made from its images.
