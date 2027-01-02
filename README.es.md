# Cortinas para Horizon

[English](README.md) · **Español**

Cortinas y visillos para ventanas y puertas en los 16 colores, decorados con tus propios estandartes, para [Horizon](https://github.com/horizon-rust/horizon) (Minecraft 26.4 reescrito en Rust).

![Una cortina roja se abre, el sol llena la sala y la cortina se vuelve a cerrar](docs/abrir.gif)

**[Descarga la última versión](https://github.com/joelr-2002/mc-curtain-mod-rust/releases/latest)** · [Cómo se instala](#instalación)

## Se abren y se cierran

Haz clic derecho en cualquier pieza y la cortina entera se desliza, con su sonido. Si vuelves a hacer clic a medio camino, da la vuelta desde donde estaba. También responde a la redstone: se abre al recibir corriente y se cierra al perderla.

Una cortina cerrada no deja pasar nada de luz, con shaders o sin ellos.

## Con visillos, entra la luz

Los visillos son de una tela fina y calada. Aunque estén cerrados, entra la misma luz que sin ellos y se ve lo que hay al otro lado. Con shaders, el sol se cuela entre los hilos.

![Una sala con un visillo blanco cerrado en el ventanal: se ve el jardín a través y el sol cae filtrado en el suelo](docs/visillos.jpg)

Por lo demás, son como las cortinas: se abren igual, llevan diseños de estandartes y se mueven con el viento. Eso sí, un visillo no te esconde de los monstruos.

## Llevan el diseño de tus estandartes

Haz clic derecho en una cortina con un estandarte y se queda con su diseño, con todos sus patrones y colores. El estandarte no se gasta. El diseño se reparte por toda la cortina, y se repite en las muy anchas.

![Cortinas decoradas con diseños de estandartes: un creeper, una flor, un globo terráqueo, un rombo y una calavera](docs/disenos.jpg)

Para quitar un diseño, haz clic derecho con un estandarte liso.

## Dejan pasar a todos

Puedes atravesar una cortina cerrada, y también los animales, los monstruos y todo lo que se mueva, hasta una flecha. La tela se aparta a su alrededor y vuelve a caer en su sitio.

![Alguien sale por una cortina azul cerrada y vuelve a entrar](docs/paso.gif)

![Una vaca aparta una cortina roja cerrada al cruzarla](docs/vaca.jpg)

## Te esconden de los monstruos

Los monstruos no te ven a través de una cortina cerrada, así que ni van a por ti ni te disparan. Si hay alguien más a la vista, casi todos van a por esa persona. El que ya te estaba persiguiendo sigue tres segundos más y luego lo deja, salvo que atraviese la cortina y te vuelva a ver.

Si le haces daño a un monstruo desde detrás de la cortina, sabe dónde estás durante los quince segundos siguientes. A los wardens, que no ven, no los engaña.

## Se mueven con el viento

Las cortinas se mecen en el exterior y cerca de las aberturas que dan a él. La lluvia y las tormentas las mueven con más fuerza.

| Cielo despejado | Tormenta |
| :---: | :---: |
| ![Cortinas blancas que se mecen un poco en un día claro](docs/viento-calma.gif) | ![Las mismas cortinas agitadas por una tormenta](docs/viento-tormenta.gif) |

Cuánto se mueven depende de tus ajustes de vídeo, y se calman si las cortinas ralentizan el juego. Para elegirlo tú, entra en **Mods** → **Cortinas** → **Configuración** y pon **Movimiento de las cortinas** en Completo, Reducido o Mínimo. En Mínimo, solo se mueven al abrirse o cerrarse.

## 16 colores, del tamaño que quieras

![Los 16 colores de cortina, cerrados](docs/colores-cerradas.jpg)

![Las mismas 16 cortinas, abiertas](docs/colores-abiertas.jpg)

![Los 16 colores de visillo, cerrados](docs/visillos-colores.jpg)

![Una sala con una cortina celeste abierta en la ventana, una roja abierta en la puerta y una blanca cerrada](docs/casa.jpg)

## Cómo se usan

| Para | Haz esto |
| --- | --- |
| Colgar una cortina contra una pared o una ventana | Haz clic en la pared o la ventana, de frente |
| Colgar una cortina en medio de una puerta | Haz clic por dentro del hueco: en un lado, arriba o en el suelo |
| Hacerla más larga | Haz clic en su frente con otra del mismo color, hasta 32 bloques hacia abajo |
| Hacerla más ancha | Coloca otra del mismo color al lado |
| Poner una cortina delante de un visillo | Agáchate y haz clic en el visillo con la cortina en la mano |
| Abrirla o cerrarla | Haz clic derecho en ella o usa redstone |
| Decorarla | Haz clic derecho en ella con un estandarte que tenga diseño |
| Quitarle el diseño | Haz clic derecho en ella con un estandarte liso |
| Quitarla | Rompe la pieza de arriba: cae todo lo que cuelga de ella y recuperas todas las piezas |

Las piezas del mismo color que se tocan forman una sola cortina, de hasta 512 piezas. Los visillos se usan igual, pero no se juntan con las cortinas.

## Cómo se fabrican

| Receta | Da |
| --- | --- |
| 3 palos en una fila y 3 lanas de un color en la fila de abajo | 6 cortinas de ese color |
| 3 palos en una fila y 3 hilos en la fila de abajo | 6 visillos blancos |
| 8 cortinas de cualquier color alrededor de 1 tinte | 8 cortinas del color del tinte |
| 8 visillos de cualquier color alrededor de 1 tinte | 8 visillos del color del tinte |
| 1 cortina o 1 visillo, y 1 estandarte | La cortina o el visillo con el diseño del estandarte (este se gasta) |

También tienen su propia pestaña en el inventario del modo creativo. Los nombres y los subtítulos están en español, inglés, portugués, francés y alemán.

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

Las imágenes animadas, la de la sala con visillo, la de los diseños y la de la vaca usan Fluxxy Shader (Chocapic13' Shaders edit), basado en [Bliss](https://github.com/X0nk/Bliss-Shader), de X0nk. Las demás no llevan shaders.
