# Cortinas: curtains for Horizon

**English** · [Español](README.es.md)

Regular and sheer curtains for windows and doors in all 16 colors, decorated with your own banners, for [Horizon](https://github.com/horizon-rust/horizon) (Minecraft 26.4 rewritten in Rust).

![A red curtain opens, sunlight fills the room, and the curtain closes again](docs/abrir.gif)

**[Download the latest version](https://github.com/joelr-2002/mc-curtain-mod-rust/releases/latest)** · [How to install it](#install)

## They open and close

Right-click any piece and the whole curtain slides open or closed, with sound. Click again halfway and it turns back from where it was. Redstone works too: the curtain opens when it gets power and closes when it loses it.

A closed curtain lets no light through, with or without shaders.

## Sheer ones let the light in

Sheer curtains are made of thin, open cloth. Even when one is closed, as much light comes in as without it, and you can see what's on the other side. With shaders, the sun shines through between the threads.

![A room with a closed white sheer curtain across a wide window: the garden shows through it, and filtered sunlight falls on the floor](docs/visillos.jpg)

Otherwise they work like regular curtains: they open the same way, take banner designs, and move with the wind. They won't hide you from monsters, though.

## They take your banners' designs

Right-click a curtain with a banner and it takes the banner's design, with all its patterns and colors. You keep the banner. The design spreads over the whole curtain, and repeats across very wide ones.

![Curtains decorated with banner designs: a creeper, a flower, a globe, a rhombus, and a skull](docs/disenos.jpg)

To remove a design, right-click the curtain with a plain banner.

## They make way for whatever passes

You can walk through a closed curtain, and so can animals, monsters, and anything else that moves, even an arrow. The cloth parts around them and falls back into place.

![A player walks out through a closed blue curtain and back in](docs/paso.gif)

![A cow parts a closed red curtain as it walks through](docs/vaca.jpg)

## They hide you from monsters

Monsters can't see you through a closed curtain, so they won't come for you or shoot at you. If someone else is in plain sight, most of them go for that person instead. One that is already chasing you keeps coming for three more seconds, then gives up, unless it gets through the curtain and sees you again.

Hurt a monster from behind the curtain and it knows where you are for the next fifteen seconds. Wardens are blind, so curtains don't fool them.

## They move with the wind

Curtains sway outdoors and near openings to the outside. Rain and thunder make them sway harder.

| Clear sky | Thunderstorm |
| :---: | :---: |
| ![White curtains swaying gently on a clear day](docs/viento-calma.gif) | ![The same curtains billowing in a thunderstorm](docs/viento-tormenta.gif) |

How much they move follows your video settings, and eases off if curtains slow the game down. To choose it yourself, go to **Mods** → **Cortinas** → **Config** and set **Curtain movement** to Full, Reduced, or Minimal. With Minimal, curtains move only when they open or close.

## 16 colors, any size

![The 16 curtain colors, closed](docs/colores-cerradas.jpg)

![The same 16 curtains, open](docs/colores-abiertas.jpg)

![The 16 sheer curtain colors, closed](docs/visillos-colores.jpg)

![A room with a light blue curtain open at the window, a red one open at the door, and a white one closed](docs/casa.jpg)

## How to use them

| To | Do this |
| --- | --- |
| Hang a curtain against a wall or window | Click the wall or window from the front |
| Hang a curtain in the middle of a doorway | Click inside the opening: on a side, the top, or the floor |
| Make a curtain longer | Click its front with another one of the same color, up to 32 blocks down |
| Make a curtain wider | Place another one of the same color beside it |
| Hang a curtain in front of a sheer one | Sneak and click the sheer one with the curtain in your hand |
| Open or close a curtain | Right-click it, or use redstone |
| Decorate a curtain | Right-click it with a banner that has a design |
| Remove the design | Right-click it with a plain banner |
| Take a curtain down | Break the top piece: everything hanging from it drops, and you get every piece back |

Pieces of the same color that touch become a single curtain, up to 512 pieces. Sheer curtains work the same way, but don't join regular ones.

## Crafting

| Recipe | Makes |
| --- | --- |
| 3 sticks in a row, with 3 wool of one color in the row below | 6 curtains of that color |
| 3 sticks in a row, with 3 string in the row below | 6 white sheer curtains |
| 8 curtains of any color around 1 dye | 8 curtains of the dye's color |
| 8 sheer curtains of any color around 1 dye | 8 sheer curtains of the dye's color |
| 1 curtain, regular or sheer, and 1 banner | The curtain with the banner's design (uses up the banner) |

They also have their own tab in the creative inventory. Names and subtitles are in English, Spanish, Portuguese, French, and German.

<img src="docs/creativo-en.png" alt="The Curtains tab in the creative inventory" width="420">

## Install

1. Download the `.hmod` file from the [latest release](https://github.com/joelr-2002/mc-curtain-mod-rust/releases/latest).
2. Copy it into the `horizon-mods` folder inside your game folder. In the Horizon launcher, **Open folder** in the instance's **⋮** menu takes you to the game folder. If `horizon-mods` isn't there, create it.
3. Open `horizon-mods.txt`, next to `options.txt` in the game folder, and add the line below. If the file isn't there, create it.

   ```
   mod.cortinas:true
   ```

4. Start the game.

In multiplayer, the server and every player need the mod. It is built for the Horizon nightly of December 25, 2026 (`0342a42`).

## Build from source

You need [Rust](https://rustup.rs). Install Horizon's packaging tool once, from the same revision as the mod:

```sh
cargo install --locked --git https://github.com/horizon-rust/horizon --rev 0342a42bd8279d6d5ba4b06ef6f3271b797f5667 cargo-horizon-mod
```

Then run these in this folder. The first one also downloads Horizon's SDK, which the tests need:

```sh
cargo horizon-mod check
cargo test
cargo horizon-mod build --wasm
```

The mod ends up in `target/horizon-mod/cortinas.hmod`.

## License

[MIT](LICENSE).

## Credits

The animated images and the ones of the room with the sheer curtain, the designs, and the cow use Fluxxy Shader (Chocapic13' Shaders edit), based on [Bliss](https://github.com/X0nk/Bliss-Shader) by X0nk. The others have no shaders.
