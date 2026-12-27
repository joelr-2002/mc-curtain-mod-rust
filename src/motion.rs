//! Cómo se desliza la tela mientras una cortina se abre o se cierra, sin el juego detrás.
//!
//! El bloque de una pieza en movimiento solo tiene la barra. La tela se dibuja aparte en cada
//! fotograma: medias piezas que se estrechan hacia su lado como un acordeón y, en cada extremo,
//! el montón de tela recogida, que crece. Al empezar y al acabar coincide con la del bloque.

use crate::curtain::{Curtain, Edge, Facing, Hang, Pos};
use std::collections::BTreeMap;

/// Lo que tarda en abrirse o en cerrarse, en ticks.
pub const TICKS: i32 = 10;

/// Lo que se sigue dibujando con el bloque ya quieto, mientras el juego rehace su malla.
const LINGER: f64 = 3.0;

/// Lo que ocupa la tela recogida, en píxeles: menos si comparte la pieza con la del otro lado.
const NARROW: f32 = 3.0;
const WIDE: f32 = 5.0;

/// Lo que se estira cada trozo sobre el siguiente. El juego redondea por separado las esquinas de
/// cada uno, y sin esto se vería alguna rendija entre ellos.
const OVERLAP: f32 = 0.0005;

/// Un trozo de tela con modelo propio.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Patch {
    /// Media pieza de tela extendida.
    Half,
    /// Tela recogida en un extremo.
    FoldNarrow,
    FoldWide,
}

/// El modelo de un trozo de tela.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Model {
    /// El número del color.
    pub color: usize,
    pub patch: Patch,
    pub row: &'static str,
}

impl Model {
    /// Todos los de `colors` colores.
    pub fn all(colors: usize) -> impl Iterator<Item = Self> {
        let patches = [Patch::Half, Patch::FoldNarrow, Patch::FoldWide];
        (0..colors).flat_map(move |color| {
            patches.into_iter().flat_map(move |patch| Curtain::ROWS.map(|row| Self { color, patch, row }))
        })
    }

    /// El nombre de su archivo, sin la carpeta de su color.
    pub fn name(self) -> String {
        let patch = match self.patch {
            Patch::Half => "half",
            Patch::FoldNarrow => "fold_narrow",
            Patch::FoldWide => "fold_wide",
        };
        format!("{patch}_{}", self.row)
    }
}

/// Un trozo de tela colocado en un fotograma.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Drawn {
    pub pos: Pos,
    piece: Curtain,
    /// Si el bloque ya está cerrado y quieto, y solo falta que se vea su malla.
    shut: bool,
    pub model: Model,
    /// Matriz de 3 x 4 por filas, en bloques y respecto a `pos`.
    pub transform: [f32; 12],
}

impl Drawn {
    /// La luz que recibe, de bloques y del cielo, vista desde `camera`. `at` da la que hay en un
    /// bloque.
    pub fn light(&self, camera: [f64; 3], at: impl Fn(Pos) -> Option<[u8; 2]>) -> Option<[u8; 2]> {
        let own = at(self.pos)?;
        if self.piece.hang == Hang::Wall {
            return Some(own);
        }
        // Cerrada en medio de un hueco, dentro de su bloque no hay luz: cada cara tiene la de su
        // lado, como en el modelo del bloque. Mientras se mueve, la que le llega de los dos.
        let ahead: f64 =
            (0..3).map(|n| (camera[n] - f64::from(self.pos[n]) - 0.5) * f64::from(self.piece.facing.normal()[n])).sum();
        let side = if ahead > 0.0 { self.piece.facing } else { self.piece.facing.opposite() };
        let beside = at(side.step(self.pos))?;
        Some(if self.shut { beside } else { [0, 1].map(|n| own[n].max(beside[n].saturating_sub(1))) })
    }
}

/// Una pieza en movimiento.
#[derive(Clone, Copy, Debug)]
struct Slide {
    color: usize,
    piece: Curtain,
    /// Lo abierta que estaba al empezar, de 0 a 1.
    from: f32,
    start: f64,
    end: f64,
    /// Desde cuándo está quieto el bloque.
    settled: Option<f64>,
    /// Piezas que tiene a la izquierda en su fila, y las que hay en total.
    left: i32,
    width: i32,
}

impl Slide {
    /// Lo abierta que está, de 0 a 1; arranca y frena con suavidad.
    fn openness(&self, now: f64) -> f32 {
        let time = ((now - self.start) / (self.end - self.start)).clamp(0.0, 1.0) as f32;
        let to = if self.piece.open { 1.0 } else { 0.0 };
        self.from + (to - self.from) * time * time * (3.0 - 2.0 * time)
    }

    fn over(&self, now: f64) -> bool {
        now >= self.end && self.settled.is_some_and(|since| now >= since + LINGER)
    }
}

/// Las cortinas que se mueven en la pantalla de un jugador.
#[derive(Debug, Default)]
pub struct Stage {
    slides: BTreeMap<Pos, Slide>,
    /// La hora del último fotograma, en ticks.
    now: f64,
    /// Si hay que volver a medir las filas.
    changed: bool,
}

impl Stage {
    /// Lo que había en `pos` era `old` y ahora es `new`; `None` si no es una cortina.
    pub fn change(&mut self, pos: Pos, color: usize, old: Option<Curtain>, new: Option<Curtain>) {
        match new {
            Some(piece) if piece.moving => {
                let start = self.now;
                // El servidor da el movimiento por acabado a los TICKS de empezar, aunque a medio
                // camino se cambie de idea: lo que queda se recorre en lo que falta.
                let (from, end) = match self.slides.get(&pos).filter(|slide| start < slide.end) {
                    Some(slide) => (slide.openness(start), slide.end),
                    None => {
                        let was_open = old.map_or(!piece.open, |old| old.open);
                        (if was_open { 1.0 } else { 0.0 }, start + f64::from(TICKS))
                    }
                };
                let slide = Slide { color, piece, from, start, end, settled: None, left: 0, width: 1 };
                self.slides.insert(pos, slide);
                self.changed = true;
            }
            Some(_) => {
                if let Some(slide) = self.slides.get_mut(&pos) {
                    slide.settled.get_or_insert(self.now);
                }
            }
            None => self.changed |= self.slides.remove(&pos).is_some(),
        }
    }

    /// La tela que hay que dibujar a la hora `now`.
    pub fn frame(&mut self, now: f64) -> Vec<Drawn> {
        self.now = now;
        self.slides.retain(|_, slide| !slide.over(now));
        if std::mem::take(&mut self.changed) {
            self.measure();
        }
        self.slides.iter().flat_map(|(pos, slide)| cloth(*pos, slide, slide.openness(now))).collect()
    }

    /// Cuenta las piezas de cada fila.
    fn measure(&mut self) {
        let ends: Vec<Pos> = self.slides.keys().copied().filter(|pos| self.beside(*pos, Edge::Left).is_none()).collect();
        for end in ends {
            let row: Vec<Pos> = std::iter::successors(Some(end), |pos| self.beside(*pos, Edge::Right)).collect();
            for (left, pos) in row.iter().enumerate() {
                if let Some(slide) = self.slides.get_mut(pos) {
                    (slide.left, slide.width) = (left as i32, row.len() as i32);
                }
            }
        }
    }

    /// La pieza que sigue a la de `pos` por `edge`, si también se mueve.
    fn beside(&self, pos: Pos, edge: Edge) -> Option<Pos> {
        let slide = self.slides.get(&pos)?;
        let next = edge.step(slide.piece.facing, pos);
        let other = self.slides.get(&next)?;
        let joined = slide.piece.links[edge as usize] && slide.color == other.color && slide.piece.joins(other.piece);
        joined.then_some(next)
    }
}

/// La tela de una pieza abierta en `open`, de 0 a 1.
fn cloth(pos: Pos, slide: &Slide, open: f32) -> impl Iterator<Item = Drawn> {
    let Slide { color, piece, left, width, .. } = *slide;
    let right = width - 1 - left;
    let (fold, fold_patch) = if width == 1 { (NARROW, Patch::FoldNarrow) } else { (WIDE, Patch::FoldWide) };
    // Los modelos son los de una cortina de pared.
    let shift = match piece.hang {
        Hang::Wall => 0.0,
        Hang::Center => -6.0,
    };
    let shut = slide.settled.is_some() && !piece.open;
    let drawn = move |patch, across, depth: (f32, f32)| Drawn {
        pos,
        piece,
        shut,
        model: Model { color, patch, row: piece.row() },
        transform: transform(piece.facing, across, (depth.0, depth.1 + shift)),
    };

    // La mitad de la fila va hacia cada lado y acaba dentro de su montón. En los modelos, la
    // izquierda de quien mira es x = 16.
    let scale = 1.0 + open * (fold / (8 * width) as f32 - 1.0);
    let half = move |second: bool| {
        let to_left = 2 * left + i32::from(second) < width;
        let still = if to_left { 16 * (left + 1) } else { -16 * right } as f32;
        let start = if second { 0.0 } else { 8.0 };
        // Un poco más fina según se recoge, para quedar dentro del montón.
        let thin = 1.0 - 0.15 * open;
        drawn(Patch::Half, (scale, still + scale * (start - still)), (thin, 14.0 * (1.0 - thin)))
    };
    let folded = move |at_left: bool| {
        let still = if at_left { 16.0 } else { 0.0 };
        let start = if at_left { 16.0 - fold } else { 0.0 };
        drawn(fold_patch, (open, still + open * (start - still)), (1.0, 0.0))
    };
    [
        Some(half(false)),
        Some(half(true)),
        (left == 0 && open > 0.02).then(|| folded(true)),
        (right == 0 && open > 0.02).then(|| folded(false)),
    ]
    .into_iter()
    .flatten()
}

/// La matriz de un modelo dibujado para una cortina que mira al norte, con su escala y su
/// desplazamiento (en píxeles) a lo ancho y a lo hondo, y girado hacia `facing`.
fn transform(facing: Facing, across: (f32, f32), depth: (f32, f32)) -> [f32; 12] {
    let (a, b) = (across.0 + OVERLAP, across.1 / 16.0);
    let (c, d) = (depth.0, depth.1 / 16.0);
    // Cada cuarto de vuelta lleva (x, z) a (1 - z, x).
    let (x, z) = match facing {
        Facing::North => ([a, 0.0, 0.0, b], [0.0, 0.0, c, d]),
        Facing::East => ([0.0, 0.0, -c, 1.0 - d], [a, 0.0, 0.0, b]),
        Facing::South => ([-a, 0.0, 0.0, 1.0 - b], [0.0, 0.0, -c, 1.0 - d]),
        Facing::West => ([0.0, 0.0, c, d], [-a, 0.0, 0.0, 1.0 - b]),
    };
    let mut out = [0.0; 12];
    out[..4].copy_from_slice(&x);
    out[5] = 1.0 + OVERLAP;
    out[8..].copy_from_slice(&z);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn curtain(facing: Facing) -> Curtain {
        Curtain { facing, hang: Hang::Wall, open: false, moving: false, powered: false, links: [false; 4] }
    }

    /// Una fila de `width` piezas quietas que mira al norte; la primera es la de la izquierda.
    fn row(width: i32) -> Vec<(Pos, Curtain)> {
        (0..width)
            .map(|n| ([-n, 0, 0], curtain(Facing::North).linked(Edge::Left, n > 0).linked(Edge::Right, n < width - 1)))
            .collect()
    }

    /// Abre o cierra la fila entera.
    fn draw(stage: &mut Stage, row: &[(Pos, Curtain)], open: bool) {
        for &(pos, piece) in row {
            stage.change(pos, 0, Some(Curtain { open: !open, ..piece }), Some(Curtain { open, moving: true, ..piece }));
        }
    }

    fn settle(stage: &mut Stage, row: &[(Pos, Curtain)], open: bool) {
        for &(pos, piece) in row {
            stage.change(pos, 0, None, Some(Curtain { open, ..piece }));
        }
    }

    /// De dónde a dónde va cada trozo de una fila que mira al norte, en píxeles desde su
    /// extremo izquierdo y hacia la derecha.
    fn spans(cloth: &[Drawn], halves: bool) -> Vec<(f32, f32)> {
        let mut spans: Vec<_> = cloth
            .iter()
            .filter(|drawn| (drawn.model.patch == Patch::Half) == halves)
            .map(|drawn| {
                let size = match drawn.model.patch {
                    Patch::Half => 8.0,
                    Patch::FoldNarrow => NARROW,
                    Patch::FoldWide => WIDE,
                };
                let at = |x: f32| {
                    16.0 - (drawn.transform[0] * x + 16.0 * drawn.transform[3]) - 16.0 * drawn.pos[0] as f32
                };
                (at(size), at(0.0))
            })
            .collect();
        spans.sort_by(|a, b| a.0.total_cmp(&b.0));
        spans
    }

    fn near(a: f32, b: f32) -> bool {
        (a - b).abs() < 0.01
    }

    #[test]
    fn it_starts_as_a_closed_curtain_and_ends_in_its_folds() {
        for width in 1..=5 {
            let mut stage = Stage::default();
            draw(&mut stage, &row(width), true);
            // Extendida: medias piezas de 8 píxeles, una tras otra, y nada recogido.
            let cloth = stage.frame(0.0);
            assert!(spans(&cloth, false).is_empty());
            for (n, span) in spans(&cloth, true).into_iter().enumerate() {
                let start = 8.0 * n as f32;
                assert!(near(span.0, start) && near(span.1, start + 8.0), "{width}: {span:?}");
            }
            // Abierta: un montón en cada extremo, con toda la tela dentro.
            let cloth = stage.frame(f64::from(TICKS));
            let (fold, end) = (if width == 1 { NARROW } else { WIDE }, 16.0 * width as f32);
            let folds = spans(&cloth, false);
            assert_eq!(folds.len(), 2);
            assert!(near(folds[0].0, 0.0) && near(folds[0].1, fold), "{folds:?}");
            assert!(near(folds[1].0, end - fold) && near(folds[1].1, end), "{folds:?}");
            for span in spans(&cloth, true) {
                assert!(span.1 <= fold + 0.01 || span.0 >= end - fold - 0.01, "{width}: {span:?}");
            }
        }
    }

    #[test]
    fn the_cloth_parts_in_the_middle_and_nowhere_else() {
        for width in 1..=5 {
            let mut stage = Stage::default();
            draw(&mut stage, &row(width), true);
            for time in 1..TICKS {
                let halves = spans(&stage.frame(f64::from(time)), true);
                assert_eq!(halves.len(), 2 * width as usize);
                assert!(near(halves[0].0, 0.0) && near(halves[halves.len() - 1].1, 16.0 * width as f32));
                let gaps: Vec<usize> =
                    (1..halves.len()).filter(|n| !near(halves[n - 1].1, halves[*n].0)).collect();
                assert_eq!(gaps, [width as usize], "{width} a {time}");
            }
        }
    }

    #[test]
    fn a_change_of_mind_goes_on_from_where_it_was() {
        let mut stage = Stage::default();
        let row = row(2);
        draw(&mut stage, &row, true);
        let before = spans(&stage.frame(3.0), true);
        draw(&mut stage, &row, false);
        let after = spans(&stage.frame(3.0), true);
        assert!(before.iter().zip(&after).all(|(a, b)| near(a.0, b.0) && near(a.1, b.1)), "{before:?} {after:?}");
        // Y acaba cuando iba a acabar.
        assert!(!near(spans(&stage.frame(f64::from(TICKS) - 1.0), true)[0].1, 8.0));
        assert!(near(spans(&stage.frame(f64::from(TICKS)), true)[0].1, 8.0));
    }

    #[test]
    fn it_is_drawn_until_the_block_has_its_cloth_again() {
        let mut stage = Stage::default();
        let row = row(3);
        draw(&mut stage, &row, false);
        // El bloque sigue sin tela: se dibuja lo que haga falta.
        assert!(!stage.frame(500.0).is_empty());
        settle(&mut stage, &row, false);
        assert!(!stage.frame(501.0).is_empty());
        assert!(stage.frame(500.0 + LINGER).is_empty());
        // Si se quita el bloque, se va al momento.
        draw(&mut stage, &row, true);
        for (pos, _) in row {
            stage.change(pos, 0, None, None);
        }
        assert!(stage.frame(504.0).is_empty());
    }

    #[test]
    fn a_quiet_curtain_is_left_to_the_game() {
        let mut stage = Stage::default();
        settle(&mut stage, &row(2), true);
        assert!(stage.frame(1.0).is_empty());
    }

    #[test]
    fn it_turns_like_the_block_does() {
        // Un punto de la izquierda, delante: en el bloque girado queda donde lo pone el juego.
        let near = |a: f32, b: f32| (a - b).abs() < 0.001;
        for (facing, expected) in [
            (Facing::North, (0.75, 0.25)),
            (Facing::East, (0.75, 0.75)),
            (Facing::South, (0.25, 0.75)),
            (Facing::West, (0.25, 0.25)),
        ] {
            let m = transform(facing, (1.0, 0.0), (1.0, 0.0));
            let at = |row: usize| m[row] * 0.75 + m[row + 2] * 0.25 + m[row + 3];
            assert!(near(at(0), expected.0) && near(at(8), expected.1), "{facing:?}");
        }
    }

    #[test]
    fn cloth_takes_the_light_of_the_side_it_is_seen_from() {
        // Delante, al norte, es de día; detrás hay una sala a oscuras.
        let light = |inside: u8| {
            move |pos: Pos| match pos[2] {
                -1 => Some([0, 15]),
                0 => Some([0, inside]),
                _ => Some([3, 0]),
            }
        };
        let (outside, room) = ([0.5, 1.6, -4.0], [0.5, 1.6, 5.0]);
        for (hang, moving, shut) in [
            (Hang::Wall, [[0, 14], [0, 14]], [[0, 0], [0, 0]]),
            (Hang::Center, [[0, 14], [2, 14]], [[0, 15], [3, 0]]),
        ] {
            let mut stage = Stage::default();
            let row = [([0, 0, 0], Curtain { hang, ..curtain(Facing::North) })];
            draw(&mut stage, &row, false);
            let seen = |stage: &mut Stage, now, inside| {
                let cloth = stage.frame(now);
                [outside, room].map(|camera| cloth[0].light(camera, light(inside)).unwrap())
            };
            assert_eq!(seen(&mut stage, 5.0, 14), moving, "{hang:?}");
            stage.frame(10.0);
            settle(&mut stage, &row, false);
            assert_eq!(seen(&mut stage, 11.0, 0), shut, "{hang:?}");
        }
    }
}
