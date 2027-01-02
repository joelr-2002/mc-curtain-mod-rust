//! El dibujo de las cortinas quietas. Va en la malla del terreno, como su tela, y así no cuesta nada mientras no
//! cambie ningún bloque de su sección.
//!
//! La malla la hace el juego en otro hilo, y ahí el mod no puede preguntarle por los patrones ni por lo que es
//! cada estado: lo apunta antes [`View::note`], cuando llegan los datos de una pieza.

use super::{Paint, View, multiply};
use crate::curtain::{Curtain, Facing, Hang, Pos};
use crate::design::Toward;
use crate::lock;
use crate::motion::Shape;
use mod_api::{BlockAndTintGetter, Compound, LightLayer, SectionGeometry, SectionGeometryContext, SectionQuad};
use std::collections::{BTreeSet, HashMap};
use std::sync::{Arc, Mutex};

/// Lo que mide de lado una sección del terreno, en bloques.
const SECTION: i32 = 16;

/// Lo que puede tardar en verse una malla recién hecha, en ticks. Mientras, el dibujo se sigue poniendo aparte.
const LINGER: f64 = 4.0;

/// Con qué se pinta una malla. Si cambia, lo que lleva ya no vale.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Style {
    /// La versión de los recursos del juego, y si hay unos shaders, que oscurecen las caras a su manera.
    pub resources: u64,
    pub shaders: bool,
}

/// El dibujo de una pieza en la malla.
#[derive(Debug)]
struct Meshed {
    data: Compound,
    style: Style,
    /// La hora del último fotograma cuando se hizo.
    at: f64,
}

/// Las piezas quietas con dibujo, por la sección del terreno en la que están.
#[derive(Debug, Default)]
pub struct Meshes {
    painted: HashMap<Pos, BTreeSet<Pos>>,
    done: HashMap<Pos, HashMap<Pos, Meshed>>,
    /// Las que no caben: una sección tiene un tope de caras.
    refused: BTreeSet<Pos>,
}

impl Meshes {
    /// La pieza de `pos` lleva un dibujo, o ya no.
    pub fn note(&mut self, pos: Pos, is_painted: bool) {
        let section = section(pos);
        if is_painted {
            self.painted.entry(section).or_default().insert(pos);
        } else if let Some(painted) = self.painted.get_mut(&section)
            && painted.remove(&pos)
            && painted.is_empty()
        {
            self.painted.remove(&section);
        }
    }

    /// Si la malla que se ve ya lleva el dibujo `data` de la pieza de `pos`.
    pub fn has(&self, pos: Pos, data: &Compound, style: Style, time: f64) -> bool {
        let found = self.done.get(&section(pos)).and_then(|done| done.get(&pos));
        found.is_some_and(|found| found.style == style && time - found.at >= LINGER && found.data == *data)
    }

    /// Si no va a llevarlo.
    pub fn refuses(&self, pos: Pos) -> bool {
        self.refused.contains(&pos)
    }

    /// Las piezas con dibujo que tienen algo en la sección `section`: las suyas y las que la tocan, porque la tela
    /// asoma un poco de su bloque.
    fn around(&self, section: Pos) -> Vec<Pos> {
        if self.painted.is_empty() {
            return Vec::new();
        }
        let near = |n: usize| section[n] - 1..=section[n] + 1;
        let sections = near(0).flat_map(|x| near(1).flat_map(move |y| near(2).map(move |z| [x, y, z])));
        let touches = |pos: &Pos| (0..3).all(|n| (-1..=SECTION).contains(&(pos[n] - SECTION * section[n])));
        sections.filter_map(|near| self.painted.get(&near)).flatten().copied().filter(touches).collect()
    }
}

/// La sección en la que está `pos`.
fn section(pos: Pos) -> Pos {
    pos.map(|n| n.div_euclid(SECTION))
}

/// Las esquinas de una cara respecto a la sección, sin lo que se sale de ella. `None` si no queda nada. Las caras
/// van a escuadra con los bloques, así que basta con recortar cada coordenada.
fn clip(corners: [[f32; 3]; 4], by: [f32; 3]) -> Option<[[f32; 3]; 4]> {
    let end = SECTION as f32;
    let corners = corners.map(|corner| [0, 1, 2].map(|n| corner[n] + by[n]));
    let span = |corners: &[[f32; 3]; 4], n: usize| {
        corners.iter().fold([f32::MAX, f32::MIN], |[low, high], corner| [low.min(corner[n]), high.max(corner[n])])
    };
    if (0..3).any(|n| span(&corners, n)[1] < 0.0 || span(&corners, n)[0] > end) {
        return None;
    }
    let cut = corners.map(|corner| corner.map(|n| n.clamp(0.0, end)));
    let wide = (0..3).filter(|n| span(&cut, *n)[1] > span(&cut, *n)[0]).count();
    (wide >= 2).then_some(cut)
}

/// La luz del cielo y la de los bloques que le llega a un lado de una pieza quieta.
fn light(level: &dyn BlockAndTintGetter, pos: Pos, piece: Curtain, front: bool) -> [u8; 2] {
    let side = if front { piece.facing } else { piece.facing.opposite() };
    let at = |pos| [LightLayer::Sky, LightLayer::Block].map(|layer| level.brightness(layer, pos).clamp(0, 15) as u8);
    match piece.hang {
        Hang::Wall if front => at(pos),
        // Recogida deja pasar la luz por su bloque.
        Hang::Center if piece.open => {
            let (own, beside) = (at(pos), at(side.step(pos)));
            [0, 1].map(|n| own[n].max(beside[n].saturating_sub(1)))
        }
        // Dentro del bloque no hay luz: cada cara tiene la de su lado.
        _ => at(side.step(pos)),
    }
}

/// Lo oscuras que van las caras y los cantos de una cortina que mira hacia `facing`, como los de un bloque. Los
/// shaders ya lo hacen a su manera.
pub fn shades(facing: Facing, shaders: bool) -> [u32; 2] {
    match facing {
        _ if shaders => [0xFF_FFFF; 2],
        Facing::North | Facing::South => [0xCC_CCCC, 0x66_6666],
        Facing::East | Facing::West => [0x99_9999, 0x88_8888],
    }
}

/// Quien pone en la malla del terreno el dibujo de las piezas quietas.
pub struct Still(pub Arc<Mutex<View>>);

impl SectionGeometry for Still {
    fn add(&self, origin: Pos, context: &mut dyn SectionGeometryContext) {
        lock(&self.0).mesh(origin, context);
    }
}

impl View {
    /// Añade a la malla de la sección que empieza en `origin` lo que le toca.
    fn mesh(&mut self, origin: Pos, context: &mut dyn SectionGeometryContext) {
        let own = section(origin);
        self.meshes.done.remove(&own);
        self.meshes.refused.retain(|pos| section(*pos) != own);
        let (style, at) = (self.style, self.stage.time());
        let mut done = HashMap::new();
        for pos in self.meshes.around(own) {
            let Some(Some((piece, fabric))) = self.known.get(&context.level().block_state(pos)).copied() else {
                continue;
            };
            let data = context.level().model_data(pos).filter(|_| !piece.moving).cloned();
            let Some((data, mut painting)) = data.and_then(|data| Some((data.clone(), self.painting(&data, fabric)?)))
            else {
                continue;
            };
            let by = [0, 1, 2].map(|n| (pos[n] - origin[n]) as f32);
            let (shape, tints) = (Shape::resting(piece), shades(piece.facing, style.shaders));
            // A un visillo cerrado le llega la luz como a una cortina abierta.
            let lit = Curtain { open: piece.open || fabric.sheer, ..piece };
            let mut quads = Vec::new();
            for front in [true, false] {
                let light = light(context.level(), pos, lit, front);
                // Contra una pared no hay quien la vea por detrás, y ahí nunca hay luz.
                if !front && piece.hang == Hang::Wall && light == [0; 2] {
                    continue;
                }
                painting.each(&shape, (piece.facing, front), None, &mut |paint, corners, decal| {
                    let (Paint::Sprite(sprite), Some(positions)) = (paint, clip(corners, by)) else {
                        return;
                    };
                    let [u0, v0, u1, v1] = decal.uv.map(|n| (n / 16.0).clamp(0.0, 1.0));
                    let uvs = [[u0, v0], [u0, v1], [u1, v1], [u1, v0]];
                    let color = 0xFF00_0000 | multiply(decal.color, tints[usize::from(decal.toward != Toward::Viewer)]);
                    quads.push((sprite.to_owned(), SectionQuad { positions, uvs, color, light, translucent: false }));
                });
            }
            // Lo que se añade de más hace que el juego no ponga nada.
            let fits = quads.len() <= context.remaining() as usize
                && quads.into_iter().all(|(sprite, quad)| context.add(&sprite, quad));
            if section(pos) != own {
                continue;
            }
            if fits {
                done.insert(pos, Meshed { data, style, at });
            } else {
                self.meshes.refused.insert(pos);
            }
        }
        if !done.is_empty() {
            self.meshes.done.insert(own, done);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Una cara de un bloque, en su plano z.
    fn face(z: f32) -> [[f32; 3]; 4] {
        [[1.01, 1.0, z], [1.01, 0.0, z], [-0.01, 0.0, z], [-0.01, 1.0, z]]
    }

    #[test]
    fn what_sticks_out_of_a_section_is_left_to_the_next_one() {
        assert_eq!(clip(face(0.5), [3.0; 3]), Some(face(0.5).map(|corner| corner.map(|n| n + 3.0))));
        // En la última columna se recorta, y lo que falta lo pone la de al lado.
        let cut = clip(face(0.5), [15.0, 0.0, 0.0]).unwrap();
        assert_eq!(cut.map(|corner| corner[0]), [16.0, 16.0, 14.99, 14.99]);
        let rest = clip(face(0.5), [-1.0, 0.0, 0.0]).unwrap();
        assert!(rest.iter().all(|corner| (0.0..0.02).contains(&corner[0])));
        // De un bloque más allá no hay nada, ni aplastado contra el borde.
        assert_eq!(clip(face(0.5), [0.0, 0.0, 16.0]), None);
        assert_eq!(clip(face(0.5), [0.0, 16.0, 0.0]), None);
        assert_eq!(clip(face(0.5), [0.0, -1.0, 0.0]), None);
    }

    #[test]
    fn a_piece_is_found_from_its_section_and_the_ones_it_touches() {
        let mut meshes = Meshes::default();
        assert!(meshes.around([0; 3]).is_empty());
        for pos in [[15, 3, -1], [5, 5, 5], [40, 3, 3]] {
            meshes.note(pos, true);
        }
        assert_eq!(meshes.around([0; 3]), [[15, 3, -1], [5, 5, 5]]);
        assert_eq!(meshes.around([1, 0, 0]), [[15, 3, -1]]);
        assert_eq!(meshes.around([0, 0, -1]), [[15, 3, -1]]);
        assert!(meshes.around([0, 1, 0]).is_empty());
        meshes.note([5, 5, 5], false);
        assert_eq!(meshes.around([0; 3]), [[15, 3, -1]]);
        assert_eq!(meshes.painted.len(), 2);
    }

    #[test]
    fn a_mesh_is_trusted_once_it_can_be_seen_and_while_nothing_changes() {
        let (pos, style, data) = ([1, 2, 3], Style::default(), Compound::from([("a".into(), mod_api::Tag::Int(1))]));
        let mut meshes = Meshes::default();
        assert!(!meshes.has(pos, &data, style, 100.0));
        let done = HashMap::from([(pos, Meshed { data: data.clone(), style, at: 100.0 })]);
        meshes.done.insert(section(pos), done);
        assert!(!meshes.has(pos, &data, style, 101.0));
        assert!(meshes.has(pos, &data, style, 100.0 + LINGER));
        assert!(!meshes.has(pos, &Compound::new(), style, 200.0));
        assert!(!meshes.has(pos, &data, Style { shaders: true, ..style }, 200.0));
    }
}
