# Cortinas para Horizon

[English](README.md) · **Español**

Cortinas para ventanas y puertas en los 16 colores, para [Horizon](https://github.com/horizon-rust/horizon) (Minecraft 26.4 reescrito en Rust).

![Una cortina roja se abre, el sol llena la sala y la cortina se vuelve a cerrar](docs/abrir.gif)

**[Descarga la última versión](https://github.com/joelr-2002/mc-curtain-mod-rust/releases/latest)** · [Cómo se instala](#instalación)

## Se abren y se cierran

Haz clic derecho en cualquier pieza y la cortina entera se desliza, con su sonido. Si vuelves a hacer clic a medio camino, da la vuelta desde donde estaba. También responde a la redstone: se abre al recibir corriente y se cierra al perderla.

Una cortina cerrada no deja pasar nada de luz, con shaders o sin ellos.

## Te dejan pasar

Puedes atravesar una cortina cerrada. La tela se aparta a tu alrededor y vuelve a caer en su sitio.

![Alguien sale por una cortina azul cerrada y vuelve a entrar](docs/paso.gif)

## Se mueven con el viento

Las cortinas se mecen en el exterior y cerca de las aberturas que dan a él. La lluvia y las tormentas las mueven con más fuerza.

| Cielo despejado | Tormenta |
| :---: | :---: |
| ![Cortinas blancas que se mecen un poco en un día claro](docs/viento-calma.gif) | ![Las mismas cortinas agitadas por una tormenta](docs/viento-tormenta.gif) |

## 16 colores, del tamaño que quieras

![Los 16 colores de cortina, cerrados](docs/colores-cerradas.jpg)

![Las mismas 16 cortinas, abiertas](docs/colores-abiertas.jpg)

![Una sala con una cortina celeste abierta en la ventana, una roja abierta en la puerta y una blanca cerrada](docs/casa.jpg)

## Cómo se usan

| Para | Haz esto |
| --- | --- |
| Colgar una cortina contra una pared o una ventana | Haz clic en la pared o la ventana, de frente |
| Colgar una cortina en medio de una puerta | Haz clic por dentro del hueco: en un lado, arriba o en el suelo |
| Hacerla más larga | Haz clic en su frente con otra del mismo color, hasta 32 bloques hacia abajo |
| Hacerla más ancha | Coloca otra del mismo color al lado |
| Abrirla o cerrarla | Haz clic derecho en ella o usa redstone |
| Quitarla | Rompe la pieza de arriba: cae todo lo que cuelga de ella y recuperas todas las piezas |

Las piezas del mismo color que se tocan forman una sola cortina, de hasta 512 piezas.

## Cómo se fabrican

| Receta | Da |
| --- | --- |
| 3 palos en una fila y 3 lanas de un color en la fila de abajo | 6 cortinas de ese color |
| 8 cortinas de cualquier color alrededor de 1 tinte | 8 cortinas del color del tinte |

También tienen su propia pestaña en el inventario del modo creativo. Los nombres y los subtítulos están en español y en inglés de Estados Unidos.

<img src="docs/creativo-es.png" alt="La pestaña Cortinas en el inventario del modo creativo" width="420">

## Instalación

1. Descarga el archivo `.hmod` de la [última versión](https://github.com/joelr-2002/mc-curtain-mod-rust/releases/latest).
2. Cópialo en la carpeta `horizon-mods` de la carpeta del juego. En el launcher de Horizon, **Open folder**, en el menú **⋮** de la instancia, te lleva a la carpeta del juego. Si `horizon-mods` no existe, créala.
3. Abre `horizon-mods.txt`, que está junto a `options.txt` en la carpeta del juego, y añade esta línea. Si el archivo no existe, créalo.

   ```
   mod.cortinas:true
   ```

4. Abre el juego.

En multijugador, el mod tiene que estar en el servidor y en cada jugador. Está hecho para la nightly de Horizon del 25 de diciembre de 2026 (`0342a42`).

## Compilar

Necesitas [Rust](https://rustup.rs). Instala una vez la herramienta de Horizon que empaqueta los mods, de la misma revisión que usa este:

```sh
cargo install --locked --git https://github.com/horizon-rust/horizon --rev 0342a42bd8279d6d5ba4b06ef6f3271b797f5667 cargo-horizon-mod
```

Después, ejecuta esto en esta carpeta. El primer comando también descarga el SDK de Horizon, que las pruebas necesitan:

```sh
cargo horizon-mod check
cargo test
cargo horizon-mod build --wasm
```

El mod queda en `target/horizon-mod/cortinas.hmod`.

## Licencia

[MIT](LICENSE).

## Créditos

Las imágenes animadas usan Fluxxy Shader (Chocapic13' Shaders edit), basado en [Bliss](https://github.com/X0nk/Bliss-Shader), de X0nk. Las imágenes fijas no llevan shaders.
