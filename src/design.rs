//! Los dibujos de los estandartes sobre la tela, sin el juego detrás.
//!
//! Un dibujo es el de un estandarte: un color de base y unas capas, cada una con la forma de un patrón. Se
//! reparte entre las piezas de la cortina, y cada una lo guarda entero con el trozo que le toca, para no
//! depender de las de al lado. [`Print`] es el dibujo ya pintado y [`Window`], lo que se ve de él en una
//! pieza.

use crate::COLORS;
use crate::cloth::{STRIPS, Slab};
use crate::curtain::{Facing, MAX_PIECES, Pos};
use crate::png;
use mod_api::{Compound, Tag};

/// El campo de la entidad de bloque en el que va, y los componentes del objeto: los del escudo.
const FIELD: &str = "design";
const PATTERNS: &str = "minecraft:banner_patterns";
const BASE: &str = "minecraft:base_color";

/// Lo que mide el dibujo de un estandarte, en puntos.
const WIDTH: usize = 20;
const HEIGHT: usize = 40;

/// Lo que queda libre por encima del dibujo, por la barra, y por debajo, por el dobladillo. En píxeles.
const ABOVE: f32 = 3.0;
const BELOW: f32 = 1.0;

/// Las capas que se pintan. En el telar caben seis, y con comandos, las que se quieran.
const LAYERS: usize = 16;

/// Los pasos entre transparente y opaco. Con pocos, un degradado son unas pocas franjas.
const STEPS: u32 = 8;

/// Lo que sobresale de la tela lo pintado, en píxeles.
pub const PROUD: f32 = 0.03;

/// Los puntos por píxel de tela que lleva la textura de una cara, a lo ancho y a lo alto: los que hacen falta
/// para que los del dibujo salgan todos iguales en casi cualquier cortina.
const FINE: [usize; 2] = [5, 10];

/// Los píxeles que lleva de más a cada lado: las tiras de los bordes se meten un poco en la pieza vecina.
const MARGIN: usize = 1;

/// Lo que mide esa textura: la cara, con sus márgenes, y a su derecha una columna por cada canto de sus tiras.
const FACE: usize = (16 + 2 * MARGIN) * FINE[0];
pub const TILE: [usize; 2] = [FACE + 2 * STRIPS, 16 * FINE[1]];

/// Lo que se deja sin usar en el borde de cada recorte, para no pisar el de al lado. En píxeles.
const INSET: f32 = 0.02;

/// Lo que hay desde el centro de un punto de esa textura hasta casi su borde.
const HALF: f32 = 0.49 / FINE[0] as f32;

/// Los colores de la tela, los de `tools/generar_recursos.py`, en el orden de [`COLORS`].
const CLOTH: [[u8; 3]; 16] = [
    [232, 230, 222], [222, 120, 38], [184, 70, 170], [106, 174, 218], [238, 194, 60], [126, 188, 46], [234, 146, 170],
    [78, 84, 90], [160, 160, 152], [34, 140, 146], [122, 52, 166], [56, 66, 156], [118, 78, 48], [86, 110, 36],
    [166, 40, 38], [36, 36, 42],
];

/// El dibujo de un estandarte.
#[derive(Clone, Debug, PartialEq)]
pub struct Design {
    /// El color de la tela, por su número en [`COLORS`].
    pub base: usize,
    /// Las capas, de abajo arriba, como las guarda el juego.
    layers: Vec<Tag>,
}

/// El sitio de una pieza en el dibujo: la columna, desde la izquierda de quien lo mira de frente, y la fila,
/// desde arriba. `size` son las que hay.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Cell {
    pub at: [i32; 2],
    pub size: [i32; 2],
}

fn color(tag: Option<&Tag>) -> Option<usize> {
    let Some(Tag::String(name)) = tag else {
        return None;
    };
    let name = name.to_string_lossy();
    COLORS.iter().position(|own| *own == name)
}

fn layers(tag: Option<&Tag>) -> Option<Vec<Tag>> {
    match tag {
        Some(Tag::List(layers)) if !layers.is_empty() => Some(layers.clone()),
        _ => None,
    }
}

impl Design {
    /// El de un objeto con esos componentes: un estandarte de color `base` o una cortina. `None` si es liso.
    pub fn of_item(components: Option<&Compound>, base: usize) -> Option<Self> {
        let components = components?;
        let layers = layers(components.get(&PATTERNS.into()))?;
        Some(Self { base: color(components.get(&BASE.into())).unwrap_or(base), layers })
    }

    /// Los componentes que lo guardan en el objeto de una cortina.
    pub fn components(&self) -> Compound {
        Compound::from([
            (PATTERNS.into(), Tag::List(self.layers.clone())),
            (BASE.into(), Tag::String(COLORS[self.base].into())),
        ])
    }

    /// El de una entidad de bloque, y el trozo que le toca.
    pub fn read(data: &Compound) -> Option<(Self, Cell)> {
        let design = data.get(&FIELD.into())?;
        let base = color(design.get("base"))?;
        let layers = layers(design.get("layers"))?;
        let Some(Tag::IntArray(cell)) = design.get("cell") else {
            return None;
        };
        let [x, y, width, height] = *<&[i32; 4]>::try_from(cell.as_slice()).ok()?;
        let inside = (0..width).contains(&x) && (0..height).contains(&y);
        // Con comandos puede venir cualquier cosa.
        let fits = width.max(height) as usize <= MAX_PIECES;
        (inside && fits).then_some((Self { base, layers }, Cell { at: [x, y], size: [width, height] }))
    }

    /// Los datos de la entidad de bloque de una pieza. Sin dibujo el campo va vacío, para que quien ya
    /// tenía uno lo olvide.
    pub fn write(own: Option<(&Self, Cell)>) -> Compound {
        let design = own.map_or_else(Compound::new, |(design, Cell { at: [x, y], size: [width, height] })| {
            Compound::from([
                ("base".into(), Tag::String(COLORS[design.base].into())),
                ("layers".into(), Tag::List(design.layers.clone())),
                ("cell".into(), Tag::IntArray(vec![x, y, width, height])),
            ])
        });
        Compound::from([(FIELD.into(), Tag::Compound(design))])
    }

    /// La textura del patrón de cada capa y el color con el que se pinta.
    pub fn layers(&self) -> impl Iterator<Item = (String, usize)> + '_ {
        self.layers.iter().take(LAYERS).filter_map(|layer| {
            // Un patrón puede ir por su nombre o descrito ahí mismo.
            let pattern = match layer.get("pattern")? {
                Tag::String(name) => name,
                inline => match inline.get("asset_id")? {
                    Tag::String(name) => name,
                    _ => return None,
                },
            };
            let pattern = pattern.to_string_lossy();
            let (space, path) = pattern.split_once(':').unwrap_or(("minecraft", &pattern));
            Some((texture(space, path), color(layer.get("color"))?))
        })
    }
}

/// Si unos datos no llevan ningún dibujo.
pub fn is_plain(data: &Compound) -> bool {
    match data.get(&FIELD.into()) {
        Some(Tag::Compound(design)) => design.is_empty(),
        _ => true,
    }
}

/// El archivo de la textura de un patrón.
fn texture(space: &str, path: &str) -> String {
    format!("{space}:textures/entity/banner/{path}.png")
}

/// Reparte un dibujo entre las piezas de una cortina que mira hacia `facing`.
pub fn cells(facing: Facing, pieces: &[Pos]) -> Vec<Cell> {
    let left = facing.turned(1).normal();
    let places: Vec<[i32; 2]> =
        pieces.iter().map(|pos| [-(pos[0] * left[0] + pos[2] * left[2]), -pos[1]]).collect();
    let [low, high] = places.iter().fold([[i32::MAX; 2], [i32::MIN; 2]], |[low, high], place| {
        [[0, 1].map(|n| low[n].min(place[n])), [0, 1].map(|n| high[n].max(place[n]))]
    });
    let size = [0, 1].map(|n| high[n].saturating_sub(low[n]) + 1);
    places.into_iter().map(|place| Cell { at: [0, 1].map(|n| place[n] - low[n]), size }).collect()
}

/// Dónde pinta un patrón, de 0 a [`STEPS`] en cada punto.
#[derive(Clone, Debug, PartialEq)]
pub struct Mask(Vec<u8>);

impl Mask {
    /// La de un archivo PNG.
    pub fn read(file: &[u8]) -> Option<Self> {
        let (edge, alpha) = png::alpha(file)?;
        Self::new(edge, &alpha)
    }

    /// La de una textura cuadrada de `edge` puntos de lado, según lo opaco que es cada uno. En las del juego,
    /// de 64, la cara de delante de la tela empieza en el punto (1, 1).
    fn new(edge: usize, alpha: &[u8]) -> Option<Self> {
        if edge == 0 || edge * edge != alpha.len() {
            return None;
        }
        let at = |n: usize| ((2 * n + 3) * edge / 128).min(edge - 1);
        let alpha = |n: usize| u32::from(alpha[at(n / WIDTH) * edge + at(n % WIDTH)]);
        Some(Self((0..WIDTH * HEIGHT).map(|n| ((alpha(n) * STEPS + 127) / 255) as u8).collect()))
    }
}

/// Un dibujo pintado. Cada punto lleva el color por el que hay que multiplicar la tela blanca, 0xRRGGBB, o
/// nada donde se ve la tela.
#[derive(Clone, Debug, PartialEq)]
pub struct Print(Vec<Option<u32>>);

impl Print {
    /// El de unas capas sobre un fondo de color `base`, en una cortina de color `own`.
    pub fn new(own: usize, base: usize, layers: &[(&Mask, usize)]) -> Self {
        let cloth = |color: usize| CLOTH[color].map(f32::from);
        let paint = |n: usize| {
            let color = layers.iter().fold(cloth(base), |under, (mask, color)| {
                let (over, part) = (cloth(*color), f32::from(mask.0[n]) / STEPS as f32);
                [0, 1, 2].map(|k| under[k] + (over[k] - under[k]) * part)
            });
            let white = cloth(0);
            let tint = |k: usize| (color[k] * 255.0 / white[k]).round().min(255.0) as u32;
            (color != cloth(own)).then(|| tint(0) << 16 | tint(1) << 8 | tint(2))
        };
        Self((0..WIDTH * HEIGHT).map(paint).collect())
    }

    fn at(&self, column: usize, row: usize) -> Option<u32> {
        self.0[row % HEIGHT * WIDTH + column % WIDTH]
    }
}

/// Cómo cae el dibujo a lo ancho de una pieza.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Spread {
    /// Extendida: cada punto en su sitio.
    Flat,
    /// Recogida en el extremo izquierdo de la fila, o en el derecho, con este ancho: media fila en unos
    /// pocos píxeles.
    Gathered { left: bool, width: f32 },
}

/// Hacia dónde mira algo pintado: hacia quien mira la cortina o, en un canto, hacia x = 0 o hacia x = 16.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Toward {
    Viewer,
    Low,
    High,
}

/// Un rectángulo de un solo color.
#[derive(Clone, Debug, PartialEq)]
pub struct Decal {
    /// El trozo de tela sobre el que va, y las esquinas respecto a su origen, en el orden del juego.
    pub patch: usize,
    pub corners: [[f32; 3]; 4],
    /// El recorte de la tela blanca, o de la textura de [`Window::tile`], en píxeles de tela.
    pub uv: [f32; 4],
    pub color: u32,
    pub toward: Toward,
}

/// Un trozo a lo ancho o a lo alto de la pieza y el punto del dibujo que le toca.
type Cut = ([f32; 2], usize);

/// Lo que una pieza enseña de un dibujo.
#[derive(Clone, Copy, Debug)]
pub struct Window {
    pub cell: Cell,
    /// Los puntos que hay en toda la cortina, a lo ancho y a lo alto, y lo que mide cada uno en píxeles.
    points: [usize; 2],
    size: [f32; 2],
}

impl Window {
    pub fn new(cell: Cell) -> Self {
        let copies = copies(cell.size);
        let points = [WIDTH * copies[0], HEIGHT * copies[1]];
        let [wide, tall] = area(cell.size);
        Self { cell, points, size: [wide / points[0] as f32, tall / points[1] as f32] }
    }

    /// Corta `range` por donde cambian los puntos, que miden `size` y se cuentan hacia abajo desde `start`.
    fn cut(start: f32, size: f32, count: usize, range: [f32; 2]) -> Vec<Cut> {
        let line = |n: usize| start - n as f32 * size;
        // Un pellizco de nada en el borde no cuenta.
        let first = ((start - range[1]) / size + 0.001).floor().max(0.0) as usize;
        (first..count)
            .map(|n| ([line(n + 1).max(range[0]), line(n).min(range[1])], n))
            .take_while(|(part, _)| part[1] - part[0] > 0.001 * size)
            .collect()
    }

    /// Las columnas del dibujo que se ven entre `x[0]` y `x[1]`, de izquierda a derecha.
    fn columns(&self, x: [f32; 2], spread: Spread) -> Vec<Cut> {
        match spread {
            Spread::Flat => Self::cut((16 * self.cell.at[0] + 16) as f32, self.size[0], self.points[0], x),
            Spread::Gathered { left, width } => {
                let half = 8.0 * self.cell.size[0] as f32;
                let part = (x[0] + x[1]) / (2.0 * width);
                let across = if left { half * (1.0 - part) } else { half * (2.0 - part) };
                vec![(x, ((across / self.size[0]) as usize).min(self.points[0] - 1))]
            }
        }
    }

    fn rows(&self, y: [f32; 2]) -> Vec<Cut> {
        Self::cut((16 * self.cell.at[1] + 16) as f32 - ABOVE, self.size[1], self.points[1], y)
    }

    /// Lo que se ve de `print` en unos trozos de tela.
    pub fn decals(&self, print: &Print, slabs: &[Slab], spread: Spread) -> Vec<Decal> {
        let mut decals = Vec::new();
        for slab in slabs {
            let (columns, rows) = (self.columns(slab.x, spread), self.rows(slab.y));
            // Los tramos pintados de cada columna.
            let painted: Vec<Vec<([f32; 2], u32)>> = columns
                .iter()
                .map(|(_, column)| {
                    let mut runs: Vec<([f32; 2], Option<u32>)> = Vec::new();
                    for (y, row) in &rows {
                        let color = print.at(*column, *row);
                        match runs.last_mut() {
                            Some((run, same)) if *same == color => run[0] = y[0],
                            _ => runs.push((*y, color)),
                        }
                    }
                    runs.into_iter().filter_map(|(y, color)| Some((y, color?))).collect()
                })
                .collect();
            // Los que coinciden con el de la columna de al lado van en el mismo rectángulo.
            let mut faces: Vec<([f32; 2], [f32; 2], u32)> = Vec::new();
            for ((x, _), runs) in columns.iter().zip(&painted) {
                for (y, color) in runs {
                    let joins = |face: &&mut ([f32; 2], [f32; 2], u32)| face.0[0] == x[1] && (face.1, face.2) == (*y, *color);
                    match faces.iter_mut().find(joins) {
                        Some(face) => face.0[0] = x[0],
                        None => faces.push((*x, *y, *color)),
                    }
                }
            }
            decals.extend(faces.into_iter().map(|(x, y, color)| slab.face(x, y, color)));
            for (n, runs) in [painted.last(), painted.first()].into_iter().enumerate() {
                if let (Some(end), Some(runs)) = (slab.edges[n], runs) {
                    decals.extend(runs.iter().map(|(y, color)| slab.edge(n == 1, end, *y, *color)));
                }
            }
        }
        decals
    }

    /// La textura de una cara extendida, vista por delante o por detrás: `cloth`, la de la tela blanca, con todo lo
    /// que lleva pintado, y transparente donde no lleva nada. Cuatro bytes por punto, de arriba abajo.
    pub fn tile(&self, print: &Print, cloth: &[u8], front: bool) -> Vec<u8> {
        let edge = (cloth.len() / 4).isqrt();
        let texel = |at: f32| ((at / 16.0 * edge as f32) as usize).min(edge - 1);
        let point = |at: f32, n: usize| {
            let point = at / self.size[n];
            (point >= 0.0 && point < self.points[n] as f32).then_some(point as usize)
        };
        // Cada columna de la textura: las de la tela, que pueden ser dos si está tejida más fina, y la del dibujo.
        let columns: Vec<_> = (0..TILE[0])
            .map(|u| {
                let (across, x) = match u.checked_sub(FACE) {
                    None => {
                        let across = (u as f32 + 0.5) / FINE[0] as f32 - MARGIN as f32;
                        let across = across.clamp(INSET, 16.0 - INSET);
                        (across, if front { 16.0 - across } else { across })
                    }
                    // Un canto lleva la columna más oscura de la tela, con lo que hay pintado justo a su lado.
                    Some(n) => (0.5, (n / 2 * 2) as f32 + if n % 2 == 0 { INSET } else { 2.0 - INSET }),
                };
                let threads = [across - HALF, across + HALF].map(texel);
                (threads, point((16 * self.cell.at[0] + 16) as f32 - x, 0))
            })
            .collect();
        let (mut tile, mut last) = (Vec::with_capacity(4 * TILE[0] * TILE[1]), None);
        for v in 0..TILE[1] {
            let down = (v as f32 + 0.5) / FINE[1] as f32;
            let (line, row) = (texel(down) * edge, point((16 * self.cell.at[1]) as f32 + down - ABOVE, 1));
            // Muchas filas son como la de antes.
            if last.replace((line, row)) == Some((line, row)) {
                tile.extend_from_within(tile.len() - 4 * TILE[0]..);
                continue;
            }
            for (threads, column) in &columns {
                let color = column.zip(row).and_then(|(column, row)| print.at(column, row));
                // Los huecos de la tela se quedan sin pintar. Lo que está a medias entre un hilo y un hueco se
                // pinta, que si no asomaría la tela.
                let [one, other] = threads.map(|across| &cloth[4 * (line + across)..][..4]);
                let white = if one[3] > 0 { one } else { other };
                let part = |n: usize, color: u32| (u32::from(white[n]) * (color >> (16 - 8 * n) & 0xFF) / 0xFF) as u8;
                tile.extend(color.map_or([0; 4], |color| [part(0, color), part(1, color), part(2, color), white[3]]));
            }
        }
        tile
    }

    /// Lo mismo que [`decals`](Self::decals) en la tela extendida, con la textura de [`tile`](Self::tile): en cada
    /// trozo, una sola cara que abarca todo lo pintado, y otra en cada canto.
    pub fn strips(&self, print: &Print, slabs: &[Slab]) -> Vec<Decal> {
        const WHITE: u32 = 0xFF_FF_FF;
        let both = |a: [f32; 2], b: [f32; 2]| [a[0].min(b[0]), a[1].max(b[1])];
        let mut strips = Vec::new();
        for slab in slabs {
            let (columns, rows) = (self.columns(slab.x, Spread::Flat), self.rows(slab.y));
            // Desde dónde y hasta dónde está pintada una columna.
            let reach = |column: usize| {
                let painted = rows.iter().filter(|(_, row)| print.at(column, *row).is_some());
                painted.map(|(y, _)| *y).reduce(both)
            };
            let painted = columns.iter().filter_map(|(x, column)| Some((*x, reach(*column)?)));
            let Some((x, y)) = painted.reduce(|a, b| (both(a.0, b.0), both(a.1, b.1))) else {
                continue;
            };
            let face = slab.face(x, y, WHITE);
            let [_, v0, _, v1] = face.uv;
            let [left, right] = slab.sides(x);
            let [u0, u1] = if slab.front { [16.0 - right, 16.0 - left] } else { [left, right] };
            strips.push(Decal { uv: [u0 + INSET, v0 + INSET, u1 - INSET, v1 - INSET], ..face });
            for (high, column) in [(false, columns.last()), (true, columns.first())] {
                let y = column.and_then(|(_, column)| reach(*column));
                if let (Some(end), Some(y)) = (slab.edges[usize::from(high)], y) {
                    let edge = slab.edge(high, end, y, WHITE);
                    // El centro de su columna.
                    let u = (16 + MARGIN) as f32 + (slab.x[0] + f32::from(u8::from(high)) + 0.5) / FINE[0] as f32;
                    let [_, v0, _, v1] = edge.uv;
                    strips.push(Decal { uv: [u, v0 + INSET, u, v1 - INSET], ..edge });
                }
            }
        }
        strips
    }
}

impl Decal {
    /// Las esquinas de su recorte en la textura de [`Window::tile`], en puntos, en el orden de las de la cara.
    pub fn points(&self) -> [[f32; 2]; 4] {
        let [u0, v0, u1, v1] = self.uv;
        [[u0, v0], [u0, v1], [u1, v1], [u1, v0]].map(|[u, v]| [(u + MARGIN as f32) * FINE[0] as f32, v * FINE[1] as f32])
    }
}

impl Slab {
    /// Las esquinas respecto al origen del trozo.
    fn place(&self, corners: [[f32; 3]; 4]) -> [[f32; 3]; 4] {
        corners.map(|corner| [0, 1, 2].map(|n| corner[n] - self.origin[n]))
    }

    /// La hondura a la que va lo pintado, un poco por delante de la tela.
    fn paint(&self) -> f32 {
        if self.front { self.z - PROUD } else { self.z + PROUD }
    }

    /// Hasta dónde baja lo que empieza en `y`: si la tela sigue por debajo, se pisa un poco con lo de allí para
    /// que no quede una rendija.
    fn down(&self, y: f32) -> f32 {
        if y == self.y[0] && self.goes_on { y - PROUD } else { y }
    }

    /// Hasta dónde llega a los lados lo que va de `x0` a `x1`: cubre también la tela que se mete bajo la de al
    /// lado, y en las esquinas llega hasta lo pintado del canto.
    fn sides(&self, [x0, x1]: [f32; 2]) -> [f32; 2] {
        let corner = |n: usize| if self.edges[n].is_some() { PROUD } else { 0.0 };
        let left = if x0 == self.x[0] { self.wide[0] - corner(0) } else { x0 };
        let right = if x1 == self.x[1] { self.wide[1] + corner(1) } else { x1 };
        [left, right]
    }

    fn face(&self, x: [f32; 2], [y0, y1]: [f32; 2], color: u32) -> Decal {
        let (y0, z, [left, right]) = (self.down(y0), self.paint(), self.sides(x));
        let [u0, u1, v0, v1] = [left, right, 16.0 - y1, 16.0 - y0].map(|at| at.clamp(0.0, 16.0));
        let (corners, uv) = if self.front {
            ([[right, y1, z], [right, y0, z], [left, y0, z], [left, y1, z]], [16.0 - u1, v0, 16.0 - u0, v1])
        } else {
            ([[left, y1, z], [left, y0, z], [right, y0, z], [right, y1, z]], [u0, v0, u1, v1])
        };
        Decal { patch: self.patch, corners: self.place(corners), uv, color, toward: Toward::Viewer }
    }

    /// Un tramo de un canto, que va desde la cara hasta `end`, con la columna oscura de la tela.
    fn edge(&self, high: bool, end: f32, [y0, y1]: [f32; 2], color: u32) -> Decal {
        let (y0, z0, z1) = (self.down(y0), self.paint().min(end), self.paint().max(end));
        let (corners, toward) = if high {
            let x = self.x[1] + PROUD;
            ([[x, y1, z1], [x, y0, z1], [x, y0, z0], [x, y1, z0]], Toward::High)
        } else {
            let x = self.x[0] - PROUD;
            ([[x, y1, z0], [x, y0, z0], [x, y0, z1], [x, y1, z1]], Toward::Low)
        };
        let uv = [0.0, 16.0 - y1, 1.0, (16.0 - y0).min(16.0)];
        Decal { patch: self.patch, corners: self.place(corners), uv, color, toward }
    }
}

/// Lo que ocupa el dibujo en una cortina de `size` piezas, en píxeles.
fn area(size: [i32; 2]) -> [f32; 2] {
    let [wide, tall] = size.map(|n| 16.0 * n as f32);
    [wide, tall - ABOVE - BELOW]
}

/// Las veces que se repite a lo ancho y a lo alto para que no quede muy estirado. Entre dos parecidas, la que
/// menos lo repite.
fn copies(size: [i32; 2]) -> [usize; 2] {
    let [wide, tall] = area(size);
    let cost = |[across, down]: [usize; 2]| {
        let shape = (wide / across as f32) / (tall / down as f32) * (HEIGHT as f32 / WIDTH as f32);
        shape.ln().abs() + 0.15 * ((across * down) as f32).ln()
    };
    // Repetirlo en las dos direcciones no lo mejora.
    let along = |n: i32| 1..=n.max(1) as usize;
    let options = along(size[0]).map(|n| [n, 1]).chain(along(size[1]).skip(1).map(|n| [1, n]));
    options.min_by(|a, b| cost(*a).total_cmp(&cost(*b))).unwrap_or([1, 1])
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cloth::{Fold, Sheet};
    use crate::curtain::Hang;

    fn layer(pattern: &str, color: &str) -> Tag {
        Tag::compound([("pattern", Tag::String(pattern.into())), ("color", Tag::String(color.into()))])
    }

    /// Un patrón que pinta los puntos en los que se cumple `on`.
    fn mask(on: impl Fn(usize, usize) -> bool) -> Mask {
        let mut alpha = vec![0; 64 * 64];
        for (y, x) in (0..HEIGHT).flat_map(|y| (0..WIDTH).map(move |x| (y, x))) {
            alpha[(y + 1) * 64 + x + 1] = if on(x, y) { 255 } else { 0 };
        }
        Mask::new(64, &alpha).unwrap()
    }

    fn sheet(front: bool, bar: bool, hem: bool) -> Sheet {
        Sheet { hang: Hang::Wall, bar, hem, front, fine: false, sheer: false }
    }

    /// Lo que se ve pintado en un punto de la pieza: lo de la tira que hay ahí, que tapa lo que las de al lado
    /// tienen debajo.
    fn seen(decals: &[Decal], slabs: &[Slab], x: f32, y: f32) -> Option<u32> {
        let inside = |[from, to]: [f32; 2], at: f32| from <= at && at < to;
        let here = slabs.iter().find(|slab| inside(slab.x, x) && inside(slab.y, y));
        let mut color = None;
        for decal in decals.iter().filter(|decal| decal.toward == Toward::Viewer) {
            let slab = slabs.iter().find(|slab| slab.patch == decal.patch).unwrap();
            let span = |n: usize| {
                let at = decal.corners.map(|corner| corner[n] + slab.origin[n]);
                [at.into_iter().fold(f32::MAX, f32::min), at.into_iter().fold(f32::MIN, f32::max)]
            };
            if !inside(span(0), x) || !inside(span(1), y) {
                continue;
            }
            let here = here.expect("pintado fuera de la tela");
            if here.patch == slab.patch {
                assert!(color.replace(decal.color).is_none(), "pintado dos veces en {x}, {y}");
            } else {
                assert!(if slab.front { span(2)[0] > here.z } else { span(2)[1] < here.z }, "asoma en {x}, {y}");
            }
        }
        color
    }

    #[test]
    fn colors_are_those_of_the_cloth() {
        let source = include_str!("../tools/generar_recursos.py");
        for (name, [r, g, b]) in COLORS.iter().zip(CLOTH) {
            assert!(source.contains(&format!("\"{name}\": ({r}, {g}, {b})")), "{name}");
        }
    }

    #[test]
    fn it_survives_being_saved_and_carried() {
        let components = Compound::from([(PATTERNS.into(), Tag::List(vec![layer("creeper", "red"), layer("a:b/c", "blue")]))]);
        let design = Design::of_item(Some(&components), 15).unwrap();
        assert_eq!(design.base, 15);
        assert_eq!(Design::of_item(Some(&design.components()), 3), Some(design.clone()));
        let layers: Vec<_> = design.layers().collect();
        assert_eq!(layers, [(texture("minecraft", "creeper"), 14), ("a:textures/entity/banner/b/c.png".to_owned(), 11)]);

        let cell = Cell { at: [1, 0], size: [2, 3] };
        assert_eq!(Design::read(&Design::write(Some((&design, cell)))), Some((design.clone(), cell)));
        assert_eq!(Design::read(&Design::write(None)), None);
        assert!(is_plain(&Design::write(None)) && !is_plain(&Design::write(Some((&design, cell)))));
        assert_eq!(Design::read(&Compound::new()), None);
        // Un estandarte liso no tiene dibujo, y un trozo de fuera no vale.
        assert_eq!(Design::of_item(Some(&Compound::from([(PATTERNS.into(), Tag::List(vec![]))])), 1), None);
        assert_eq!(Design::of_item(None, 1), None);
        for (at, size) in [([2, 0], [2, 3]), ([0, 0], [i32::MAX, 1]), ([0, 0], [1, i32::MAX]), ([0, 0], [0, -1])] {
            assert_eq!(Design::read(&Design::write(Some((&design, Cell { at, size })))), None, "{size:?}");
        }
    }

    #[test]
    fn each_piece_gets_its_part() {
        // Mirando al norte, la izquierda de quien la ve de frente es el este.
        let pieces = [[4, 10, 0], [5, 10, 0], [4, 9, 0], [5, 9, 0], [4, 8, 0]];
        let at: Vec<_> = cells(Facing::North, &pieces).into_iter().map(|cell| (cell.at, cell.size)).collect();
        assert_eq!(at, [([1, 0], [2, 3]), ([0, 0], [2, 3]), ([1, 1], [2, 3]), ([0, 1], [2, 3]), ([1, 2], [2, 3])]);
        let at: Vec<_> = cells(Facing::East, &[[0, 0, 7], [0, 0, 8]]).into_iter().map(|cell| cell.at).collect();
        assert_eq!(at, [[1, 0], [0, 0]]);
    }

    #[test]
    fn it_is_repeated_rather_than_stretched() {
        for (size, wanted) in [
            ([1, 1], [1, 1]), ([1, 2], [1, 1]), ([1, 3], [1, 1]), ([1, 4], [1, 2]), ([2, 2], [2, 1]), ([2, 3], [1, 1]),
            ([2, 4], [1, 1]), ([3, 3], [2, 1]), ([4, 4], [2, 1]), ([4, 2], [4, 1]),
        ] {
            assert_eq!(copies(size), wanted, "{size:?}");
        }
    }

    #[test]
    fn every_point_is_painted_where_it_goes() {
        // Un tablero, para que cada punto se distinga de los de al lado, y un borde de otro color.
        let (board, left) = (mask(|x, y| (x + y) % 2 == 0), mask(|x, _| x == 0));
        let print = Print::new(0, 0, &[(&board, 14), (&left, 11)]);
        for (size, front) in [([1, 2], true), ([1, 2], false), ([2, 3], true), ([3, 2], true)] {
            let [wide, tall] = area(size);
            let copies = copies(size);
            for (column, row) in (0..size[0]).flat_map(|x| (0..size[1]).map(move |y| (x, y))) {
                let window = Window::new(Cell { at: [column, row], size });
                let slabs = sheet(front, row == 0, row == size[1] - 1).slabs();
                let decals = window.decals(&print, &slabs, Spread::Flat);
                for (x, y) in (0..32).flat_map(|x| (0..32).map(move |y| (x, y))) {
                    let (x, y) = (x as f32 / 2.0 + 0.21, y as f32 / 2.0 + 0.23);
                    let (across, down) = (16.0 * column as f32 + 16.0 - x, 16.0 * row as f32 + 16.0 - y - ABOVE);
                    let point = |at: f32, all: f32, copies: usize, points: usize| {
                        (at / all * (copies * points) as f32).floor() as usize % points
                    };
                    let inside = down > 0.0 && down < tall;
                    let wanted = inside.then(|| {
                        print.at(point(across, wide, copies[0], WIDTH), point(down, tall, copies[1], HEIGHT))
                    });
                    assert_eq!(seen(&decals, &slabs, x, y), wanted.flatten(), "{size:?} {column},{row}: {x}, {y}");
                }
            }
        }
    }

    /// Lo que hay pintado en un trozo en el punto (x, y), y en qué parte de su cara cae.
    fn look<'a>(decals: &'a [Decal], slab: &Slab, toward: Toward, x: f32, y: f32) -> Option<(&'a Decal, [f32; 2])> {
        decals.iter().filter(|decal| decal.patch == slab.patch && decal.toward == toward).find_map(|decal| {
            let [a, b, c, _] = decal.corners.map(|corner| [0, 1, 2].map(|n| corner[n] + slab.origin[n]));
            let (down, right) = ((a[1] - y) / (a[1] - b[1]), (x - b[0]) / (c[0] - b[0]));
            let right = if toward == Toward::Viewer { right } else { 0.5 };
            let inside = (0.0..1.0).contains(&down) && (0.0..1.0).contains(&right);
            inside.then_some((decal, [right, down]))
        })
    }

    #[test]
    fn a_texture_shows_the_same_with_fewer_faces() {
        let (board, left) = (mask(|x, y| (x + 2 * y) % 3 == 0), mask(|x, y| x == 0 && y < 30));
        let print = Print::new(0, 0, &[(&board, 14), (&left, 11)]);
        // Una tela con todos los puntos distintos.
        let cloth: Vec<u8> = (0..=255).flat_map(|n: u8| [n, 255 - n, n ^ 0x55, 255]).collect();
        let (mut faces, mut seen) = ([0, 0], 0);
        for size in [[1, 1], [1, 2], [2, 2], [2, 3], [3, 3]] {
            for (column, row) in (0..size[0]).flat_map(|x| (0..size[1]).map(move |y| (x, y))) {
                let window = Window::new(Cell { at: [column, row], size });
                for (front, fine) in [(true, false), (false, false), (true, true), (false, true)] {
                    let slabs = Sheet { fine, ..sheet(front, row == 0, row == size[1] - 1) }.slabs();
                    let (decals, strips) = (window.decals(&print, &slabs, Spread::Flat), window.strips(&print, &slabs));
                    let tile = window.tile(&print, &cloth, front);
                    assert_eq!(tile.len(), 4 * TILE[0] * TILE[1]);
                    (faces[0], faces[1]) = (faces[0] + decals.len(), faces[1] + strips.len());
                    for (x, y) in (0..40).flat_map(|x| (0..53).map(move |y| (x, y))) {
                        // Los centros de los puntos de la textura.
                        let (x, y) = (0.3 + 0.4 * x as f32, 0.25 + 0.3 * y as f32);
                        let inside = |[from, to]: [f32; 2], at: f32| from <= at && at < to;
                        let Some(slab) = slabs.iter().find(|slab| inside(slab.x, x) && inside(slab.y, y)) else {
                            continue;
                        };
                        for toward in [Toward::Viewer, Toward::Low, Toward::High] {
                            // La tela que hay ahí. Los cantos llevan su columna más oscura.
                            let u = if toward != Toward::Viewer { 0.0 } else if front { 16.0 - x } else { x };
                            let wanted = look(&decals, slab, toward, x, y).map(|(decal, _)| {
                                let n = 4 * ((16.0 - y) as usize * 16 + u as usize);
                                let part = |k: usize| u32::from(cloth[n + k]) * (decal.color >> (16 - 8 * k) & 0xFF) / 0xFF;
                                [part(0), part(1), part(2), 255]
                            });
                            let found = look(&strips, slab, toward, x, y).map(|(strip, [right, down])| {
                                assert_eq!(strip.color, 0xFF_FF_FF);
                                let [a, b, c, _] = strip.points();
                                let (u, v) = (b[0] + (c[0] - b[0]) * right, a[1] + (b[1] - a[1]) * down);
                                let n = 4 * (v as usize * TILE[0] + u as usize);
                                [0, 1, 2, 3].map(|k| u32::from(tile[n + k]))
                            });
                            let found = found.filter(|found| found[3] > 0);
                            assert_eq!(found, wanted, "{size:?} {column},{row} {front} {toward:?}: {x}, {y}");
                            seen += usize::from(wanted.is_some());
                        }
                    }
                }
            }
        }
        assert!(faces[1] * 7 < faces[0] && seen > 50_000, "{faces:?} {seen}");
    }

    #[test]
    fn plain_shapes_take_few_pieces() {
        let print = Print::new(3, 3, &[(&mask(|_, y| (15..25).contains(&y)), 0)]);
        let window = Window::new(Cell { at: [0, 0], size: [1, 2] });
        let slabs = sheet(true, true, false).slabs();
        let decals = window.decals(&print, &slabs, Spread::Flat);
        // Una franja a lo ancho: uno por tira, y los dos cantos de las que sobresalen.
        let toward = |toward| decals.iter().filter(|decal| decal.toward == toward).count();
        assert_eq!([toward(Toward::Viewer), toward(Toward::Low), toward(Toward::High)], [8, 4, 4]);
        // Lo que tiene el color de la tela no se pinta.
        assert!(window.decals(&Print::new(3, 5, &[(&mask(|_, _| true), 3)]), &slabs, Spread::Flat).is_empty());
        // Y un fondo de otro color la tapa entera.
        assert_eq!(window.decals(&Print::new(3, 5, &[]), &slabs, Spread::Flat).len(), 16);
    }

    #[test]
    fn a_gradient_is_a_few_bands() {
        // Al doble de tamaño, como con un paquete de recursos.
        let row = |n: usize| ((n / 128) / 2).saturating_sub(1).min(39);
        let alpha: Vec<u8> = (0..128 * 128).map(|n| 255 - (row(n) * 255 / 39) as u8).collect();
        let print = Print::new(0, 0, &[(&Mask::new(128, &alpha).unwrap(), 15)]);
        let column: Vec<_> = (0..HEIGHT).map(|row| print.at(7, row)).collect();
        assert!(column[0] < column[20] && column[39].is_none());
        let bands = 1 + column.windows(2).filter(|pair| pair[0] != pair[1]).count();
        assert_eq!(bands, STEPS as usize + 1);
        assert_eq!(Mask::new(128, &alpha[..96]), None);
    }

    #[test]
    fn gathered_cloth_shows_its_half() {
        // La mitad izquierda del dibujo roja y la derecha azul, en una cortina de una sola copia.
        let print = Print::new(0, 0, &[(&mask(|x, _| x < 10), 14), (&mask(|x, _| x >= 10), 11)]);
        let window = Window::new(Cell { at: [0, 1], size: [2, 3] });
        let fold = Fold { hang: Hang::Wall, bar: false, hem: false, front: true, wide: true };
        let colors = |left| {
            let mut colors: Vec<u32> = window
                .decals(&print, &fold.slabs(), Spread::Gathered { left, width: fold.width() })
                .into_iter()
                .map(|decal| decal.color)
                .collect();
            colors.dedup();
            colors
        };
        let [red, blue] = [print.at(0, 0).unwrap(), print.at(19, 0).unwrap()];
        assert_eq!((colors(true), colors(false)), (vec![red], vec![blue]));
    }
}
