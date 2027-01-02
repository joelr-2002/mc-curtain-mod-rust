//! El dibujo de las cortinas que se mueven. Una cara puede tener cientos de puntos pintados, y ponerlos uno a uno
//! en cada fotograma sale caro. Aquí cada cara tiene una imagen con todos ellos, y basta con pegarla en las tiras
//! de la tela.
//!
//! Las imágenes se hacen entre un fotograma y otro. Mientras la de una cara no está, su dibujo se pone punto a
//! punto, que se ve igual. Con shaders se pone siempre así, porque a estas texturas no les dan ni luz ni sombra, y
//! se ve a través de ellas.

use crate::Fabric;
use crate::curtain::Facing;
use crate::design::{Cell, Decal, Print, TILE, Window};
use mod_api::{ClientHost, DynamicTextureError, Identifier, RenderTypeRef};
use std::collections::HashMap;
use std::sync::Arc;

/// Lo que mide de lado cada textura, en puntos, y cuántas puede haber.
const EDGE: usize = 1024;
const PAGES: usize = 4;

/// Las imágenes que caben en una textura, a lo ancho y en total.
const ACROSS: usize = EDGE / TILE[0];
const ROOM: usize = ACROSS * (EDGE / TILE[1]);

/// Las que se hacen en un tick, como mucho.
const BATCH: usize = 6;

/// Lo que tiene que llevar una sin usarse para que otra ocupe su sitio, en ticks.
const REST: f64 = 20.0;

/// Las dos luces con las que el juego sombrea lo que no es un bloque.
const LIGHTS: [[f32; 3]; 2] = [[0.161_7, 0.808_5, -0.565_9], [-0.161_7, 0.808_5, 0.565_9]];

/// Lo que cambia de una cara a otra con el mismo dibujo: si se ve por delante, si tiene dobladillo, si es de un
/// visillo y cuánto se aclara.
#[derive(Clone, Copy)]
pub struct Side {
    pub front: bool,
    pub hem: bool,
    pub sheer: bool,
    pub gain: f32,
}

/// Qué cara es: su dibujo, el trozo que le toca y cómo es.
type Key = (usize, Cell, [bool; 3], u32);

/// Una cara cuya imagen hace falta.
struct Wanted {
    key: Key,
    print: Arc<Print>,
    window: Window,
    side: Side,
}

/// El sitio de una imagen. Mientras esté guarda su dibujo, para que no haya otro en la misma dirección.
struct Slot {
    key: Key,
    _print: Arc<Print>,
    used: f64,
}

/// Una imagen ya hecha.
#[derive(Clone, Copy)]
pub struct Tile {
    pub page: RenderTypeRef,
    at: [usize; 2],
    gain: f32,
}

impl Tile {
    /// Dónde caen en su textura las esquinas de una de las caras de [`Window::strips`].
    pub fn uv(self, strip: &Decal) -> [[f32; 2]; 4] {
        strip.points().map(|point| [0, 1].map(|n| (self.at[n] as f32 + point[n]) / EDGE as f32))
    }

    /// El tinte con el que una cara queda con el tono `shade`. El juego sombrea estas según hacia dónde miran, y no
    /// se le puede pedir que no lo haga: se descuenta. A una muy volcada hacia abajo no le llega, y se oscurece.
    pub fn tint(self, corners: [[f32; 3]; 4], shade: u32) -> u32 {
        tint(shade, self.gain * lit(normal(corners)))
    }
}

/// El tinte que da `shade` a lo que solo conserva una parte de su color.
fn tint(shade: u32, part: f32) -> u32 {
    let of = |n: u32| ((shade >> n & 0xFF) as f32 / part).round().min(255.0) as u32;
    of(16) << 16 | of(8) << 8 | of(0)
}

/// Hacia dónde mira una cara.
fn normal([a, b, c, _]: [[f32; 3]; 4]) -> [f32; 3] {
    let ([p, q, r], [s, t, u]) = ([0, 1, 2].map(|n| b[n] - a[n]), [0, 1, 2].map(|n| c[n] - b[n]));
    [q * u - r * t, r * s - p * u, p * t - q * s]
}

/// La parte de su color que deja el juego a algo que mira hacia `normal`.
fn lit(normal: [f32; 3]) -> f32 {
    let dot = |other: [f32; 3]| (0..3).map(|n| normal[n] * other[n]).sum::<f32>();
    let size = dot(normal).sqrt().max(f32::EPSILON);
    (0.4 + 0.6 * LIGHTS.iter().map(|light| (dot(*light) / size).max(0.0)).sum::<f32>()).min(1.0)
}

/// Lo que hay que aclarar las imágenes de una cortina que mira hacia `facing` para que derecha quede con el tono
/// `shade`.
pub fn gain(facing: Facing, shade: u32) -> f32 {
    let normal = if matches!(facing, Facing::North | Facing::South) { [0.0, 0.0, 1.0] } else { [1.0, 0.0, 0.0] };
    (shade & 0xFF) as f32 / 255.0 / lit(normal)
}

/// Todas las imágenes.
#[derive(Default)]
pub struct Atlas {
    pages: Vec<RenderTypeRef>,
    /// El juego no ha dejado hacer más texturas.
    is_denied: bool,
    slots: Vec<Slot>,
    found: HashMap<Key, usize>,
    wanted: Vec<Wanted>,
    /// La tela blanca, sin dobladillo y con él, y la de los visillos.
    cloth: Option<[[Vec<u8>; 2]; 2]>,
    /// La hora del último fotograma en el que hizo falta una.
    time: f64,
}

/// La esquina de un sitio en su textura.
fn corner(slot: usize) -> [usize; 2] {
    let n = slot % ROOM;
    [n % ACROSS * TILE[0], n / ACROSS * TILE[1]]
}

impl Atlas {
    /// La imagen de una cara, si está hecha. Si no, la encarga.
    pub fn find(&mut self, print: &Arc<Print>, window: &Window, side: Side, time: f64) -> Option<Tile> {
        self.time = time;
        let kind = [side.front, side.hem, side.sheer];
        let key = (Arc::as_ptr(print) as usize, window.cell, kind, side.gain.to_bits());
        if let Some(&slot) = self.found.get(&key) {
            self.slots[slot].used = time;
            return Some(Tile { page: self.pages[slot / ROOM], at: corner(slot), gain: side.gain });
        }
        if self.wanted.len() < BATCH && self.wanted.iter().all(|wanted| wanted.key != key) {
            self.wanted.push(Wanted { key, print: print.clone(), window: *window, side });
        }
        None
    }

    /// Hace las que se han encargado.
    pub fn paint(&mut self, host: &mut dyn ClientHost) {
        for Wanted { key, print, window, side } in std::mem::take(&mut self.wanted) {
            let Some(cloth) = self.cloth(host) else {
                return;
            };
            let cloth = &cloth[usize::from(side.sheer)][usize::from(side.hem)];
            let mut image = window.tile(&print, cloth, side.front);
            for part in image.chunks_exact_mut(4).flat_map(|point| &mut point[..3]) {
                *part = (f32::from(*part) * side.gain).round().min(255.0) as u8;
            }
            let Some(slot) = self.room(host) else {
                return;
            };
            let (origin, size) = (corner(slot).map(|n| n as u32), TILE.map(|n| n as u32));
            if host.update_dynamic_texture_region(&page(slot / ROOM), origin, size, &image).is_err() {
                return;
            }
            let made = Slot { key, _print: print, used: self.time };
            match self.slots.get_mut(slot) {
                Some(old) => *old = made,
                None => self.slots.push(made),
            }
            self.found.insert(key, slot);
        }
    }

    /// Lo que se ve de la tela blanca, si el juego ya la tiene.
    fn cloth(&mut self, host: &dyn ClientHost) -> Option<&[[Vec<u8>; 2]; 2]> {
        if self.cloth.is_none() {
            let white = |sheer: bool| {
                let names = [false, true].map(|hem| Fabric { color: 0, sheer }.sprite("", hem));
                let sprites = host.texture_sprites(&names.each_ref().map(String::as_str));
                let pixels = host.sprite_pixels(&sprites.into_iter().collect::<Option<Vec<_>>>()?).ok()?;
                pixels.into_iter().collect::<Option<Vec<_>>>()?.try_into().ok()
            };
            self.cloth = Some([white(false)?, white(true)?]);
        }
        self.cloth.as_ref()
    }

    /// Un sitio para otra imagen: uno sin usar o el de la que lleve más tiempo sin hacer falta.
    fn room(&mut self, host: &mut dyn ClientHost) -> Option<usize> {
        if self.slots.len() == self.pages.len() * ROOM && self.pages.len() < PAGES && !self.is_denied {
            match add_page(host, self.pages.len()) {
                Some(page) => self.pages.push(page),
                None => self.is_denied = true,
            }
        }
        if self.slots.len() < self.pages.len() * ROOM {
            return Some(self.slots.len());
        }
        let (slot, oldest) = self.slots.iter().enumerate().min_by(|(_, a), (_, b)| a.used.total_cmp(&b.used))?;
        if self.time - oldest.used < REST {
            return None;
        }
        self.found.remove(&oldest.key);
        Some(slot)
    }

    /// Las olvida todas, pero no las texturas, que valen para otras.
    pub fn clear(&mut self) {
        let (pages, is_denied) = (std::mem::take(&mut self.pages), self.is_denied);
        *self = Self { pages, is_denied, ..Self::default() };
    }
}

/// El nombre de una textura.
fn page(n: usize) -> Identifier {
    Identifier::parse(&format!("cortinas:designs_{n}")).expect("es un nombre válido")
}

/// Le pide al juego otra textura.
fn add_page(host: &mut dyn ClientHost, n: usize) -> Option<RenderTypeRef> {
    let (id, edge, blank) = (page(n), EDGE as u32, vec![0; 4 * EDGE * EDGE]);
    match host.create_dynamic_texture(&id, edge, edge, &blank) {
        // Una de antes de volver a cargar el mod.
        Err(DynamicTextureError::NameTaken) => host.update_dynamic_texture(&id, edge, edge, &blank),
        made => made,
    }
    .ok()?;
    Some(host.render_assets().entity_cutout(&id))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Las esquinas de una cara que mira hacia `facing`, volcada hacia arriba lo que diga `up`.
    fn face(facing: Facing, up: f32) -> [[f32; 3]; 4] {
        let ([x, _, z], [i, _, j]) = (facing.normal().map(|n| n as f32), facing.turned(1).normal().map(|n| n as f32));
        // De arriba a la izquierda a arriba a la derecha, pasando por abajo.
        [[0.0, 1.0], [0.0, 0.0], [1.0, 0.0], [1.0, 1.0]]
            .map(|[side, high]| [side * -i - x * up * high, high, side * -j - z * up * high])
    }

    #[test]
    fn cloth_keeps_its_tone_however_the_game_shades_it() {
        for (facing, front, edge) in
            [(Facing::North, 0xCC, 0x66), (Facing::South, 0xCC, 0x66), (Facing::East, 0x99, 0x88), (Facing::West, 0x99, 0x88)]
        {
            let gain = gain(facing, front);
            for (up, shade) in [(0.0, front), (0.0, edge), (0.2, front), (0.5, edge)] {
                let lit = lit(normal(face(facing, up)));
                let seen = tint(shade * 0x01_01_01, gain * lit) & 0xFF;
                let tone = seen as f32 * gain * lit;
                assert!((tone - shade as f32).abs() < 1.0, "{facing:?} {up} {shade}: {tone}");
            }
            // Las luces vienen de arriba.
            let [down, straight, up] = [-0.3, 0.0, 0.3].map(|up| lit(normal(face(facing, up))));
            assert!(down < straight && straight < up, "{facing:?}: {down} {straight} {up}");
        }
    }
}
