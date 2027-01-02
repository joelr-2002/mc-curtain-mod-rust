//! Cómo se mueve la tela en la pantalla de un jugador, sin el juego detrás.
//!
//! El bloque de una pieza en movimiento solo tiene la barra: la tela se dibuja aparte en cada
//! fotograma, y [`Stage`] dice cómo queda. Se corre al abrir y al cerrar, se aparta al paso de quien la
//! cruza y se balancea con el viento. En reposo coincide con la del bloque.

use crate::cloth::{self, Drape, EDGES, Fold, Pose, ROD, Sheet};
use crate::curtain::{self, Curtain, Edge, Hang, Pos, World};
use crate::touch::{self, Contact, Gap, Parting, Plane, Row, Touch, Walker};
use crate::wind::{self, Around, Exposure, Wind};
use std::collections::{BTreeMap, BTreeSet};

/// Lo que tarda en abrirse o en cerrarse, en ticks.
pub const TICKS: i32 = 10;

/// Lo que se sigue dibujando con el bloque ya quieto, mientras el juego rehace su malla.
const LINGER: f64 = 3.0;

/// Cada cuánto se vuelve a mirar si a una cortina le da el aire, en ticks, y lo que tarda en notarse.
const LOOK: f64 = 40.0;
const EASE: f32 = 20.0;

/// Desde qué distancia no hace falta que se apague el viento, en bloques, y los que gana en cada tick cuando ya
/// no hay ninguna quieta tan cerca.
const FREE: f64 = 64.0;
const SPREAD: f64 = 0.2;

/// Las piezas que tiene que haber sueltas a cada lado de quien la aparta, y las que tiene que haber encima.
const ROOM: [i32; 2] = [3, 4];

/// Las piezas de las que se recuerda el sitio, como mucho.
const REMEMBERED: usize = 8192;

/// El lado de las zonas en las que se apunta dónde hay cortinas, en bloques.
const ZONE: i32 = 4;

/// Una pieza que se abre o se cierra.
#[derive(Clone, Copy, Debug)]
struct Slide {
    /// Lo abierta que estaba al empezar y lo que va a estar, de 0 a 1.
    from: f32,
    to: f32,
    start: f64,
    end: f64,
}

impl Slide {
    /// Lo abierta que está; arranca y frena con suavidad.
    fn openness(&self, now: f64) -> f32 {
        let time = ((now - self.start) / (self.end - self.start)) as f32;
        self.from + (self.to - self.from) * touch::smooth(time)
    }
}

/// El sitio de una pieza en su cortina.
#[derive(Clone, Copy, Debug)]
struct Place {
    piece: Curtain,
    /// El número de la cortina.
    whole: u32,
    /// Las piezas que tiene en su fila a la izquierda y a la derecha, y en su columna por encima.
    left: i32,
    right: i32,
    above: i32,
}

/// Una cortina entera.
#[derive(Debug)]
struct Whole {
    pieces: Vec<Pos>,
    exposure: Exposure,
    /// Lo que ya se nota el viento, de 0 a 1.
    wind: f32,
    /// A cuántos bloques de la cámara tiene que haberse apagado: antes de la primera pieza quieta, para que no
    /// se vea un corte entre ella y las que se mueven.
    free: f64,
    /// Cuándo se miró por última vez.
    looked: f64,
    /// Si falta alguna pieza por cargar o ha cambiado algo: hay que medirla otra vez.
    partial: bool,
    changed: bool,
}

impl Whole {
    /// Hasta dónde se nota el viento en ella, cuando en las demás se nota hasta `sight`.
    fn sight(&self, [near, far]: [f64; 2]) -> [f64; 2] {
        [near.min(self.free / 2.0), far.min(self.free)]
    }
}

/// Lo que hace falta saber de un fotograma.
#[derive(Clone, Copy, Debug)]
pub struct Moment {
    /// La hora de las animaciones, en ticks. Se para con el juego y nunca vuelve atrás.
    pub time: f64,
    /// La hora del mundo, en ticks.
    pub now: f64,
    pub camera: [f64; 3],
    /// Hasta dónde se nota el viento, con [`wind::in_sight`].
    pub sight: [f64; 2],
    /// Lo que llueve y lo que truena, de 0 a 1.
    pub rain: f32,
    pub thunder: f32,
}

/// Las cortinas que se mueven en la pantalla de un jugador.
#[derive(Debug, Default)]
pub struct Stage {
    /// El último fotograma, y el viento que hacía.
    last: Option<(Moment, Wind)>,
    slides: BTreeMap<Pos, Slide>,
    /// Las que se acaban de quedar quietas, y desde cuándo.
    resting: BTreeMap<Pos, f64>,
    places: BTreeMap<Pos, Place>,
    wholes: BTreeMap<u32, Whole>,
    next: u32,
    /// Las zonas en las que hay, o ha habido, alguna.
    zones: BTreeSet<Pos>,
    touch: Touch,
    /// Las filas que ya se han mirado en este fotograma por si las aparta alguien, por la pieza de su extremo
    /// derecho y las que tiene de más.
    openings: BTreeMap<(Pos, i32), Opening>,
    /// Si en este fotograma ya se ha mirado el aire que le da a alguna.
    busy: bool,
}

impl Stage {
    /// Lo que había en `pos` era `old` y ahora es `new`; `None` si no es una cortina. `clock` es la hora
    /// del mundo.
    pub fn change(&mut self, pos: Pos, clock: f64, old: Option<Curtain>, new: Option<Curtain>) {
        // La del último fotograma es más exacta, si es que se ha dibujado alguna cortina hace poco.
        let now = self.last.map(|(last, _)| last.now).filter(|now| (now - clock).abs() <= 2.0).unwrap_or(clock);
        match (old, new) {
            (Some(old), Some(new)) if old.open != new.open && new.moving => {
                // El servidor da el movimiento por acabado a los TICKS de empezar, aunque a medio camino se
                // cambie de idea: lo que queda se recorre en lo que falta.
                let degree = |open| if open { 1.0 } else { 0.0 };
                let (from, end) = match self.slides.get(&pos).filter(|slide| now < slide.end) {
                    Some(slide) => (slide.openness(now), slide.end),
                    None => (degree(old.open), now + f64::from(TICKS)),
                };
                self.slides.insert(pos, Slide { from, to: degree(new.open), start: now, end });
            }
            (Some(_), Some(new)) if new.moving => {}
            _ => drop(self.slides.remove(&pos)),
        }
        match (old, new) {
            (Some(old), Some(new)) if old.moving && !new.moving => drop(self.resting.insert(pos, now)),
            _ => drop(self.resting.remove(&pos)),
        }
        let shape = |piece: Curtain| (piece.facing, piece.hang, piece.links);
        if old.map(shape) != new.map(shape) {
            self.disturb(pos);
        }
        match new {
            Some(new) => drop(self.places.get_mut(&pos).map(|place| place.piece = new)),
            None => drop(self.places.remove(&pos)),
        }
    }

    /// Algo ha cambiado en `pos`: hay que volver a medir la cortina que haya y las de al lado.
    pub fn disturb(&mut self, pos: Pos) {
        let [x, y, z] = pos;
        for near in [pos, [x - 1, y, z], [x + 1, y, z], [x, y - 1, z], [x, y + 1, z], [x, y, z - 1], [x, y, z + 1]] {
            if let Some(whole) = self.places.get(&near).and_then(|place| self.wholes.get_mut(&place.whole)) {
                whole.changed = true;
            }
        }
    }

    /// La hora de las animaciones en el último fotograma.
    pub fn time(&self) -> f64 {
        self.last.map_or(f64::MIN, |(last, _)| last.time)
    }

    /// Si `time`, la hora de las animaciones, es la de un fotograma nuevo.
    pub fn is_new(&self, time: f64) -> bool {
        self.last.is_none_or(|(last, _)| last.time != time)
    }

    /// Si puede haber alguna cortina a unos pocos bloques de `point`.
    pub fn is_near(&self, point: [f64; 3]) -> bool {
        let [x, y, z] = zone(point.map(|n| n.floor() as i32)).map(|n| n - 1..=n + 1);
        let mut cells = x.flat_map(|x| y.clone().map(move |y| (x, y)));
        cells.any(|(x, y)| z.clone().any(|z| self.zones.contains(&[x, y, z])))
    }

    /// Empieza un fotograma, con quienes pueden apartar la tela donde están.
    pub fn advance(&mut self, moment: Moment, walkers: &[Walker]) {
        // Si no se ha visto ninguna cortina en un rato, todo ha seguido su curso.
        let ticks = self.last.map_or(0.0, |(last, _)| moment.time - last.time).clamp(0.0, 200.0) as f32;
        let now = moment.now;
        self.slides.retain(|_, slide| now < slide.end && now > slide.start - 2.0);
        self.resting.retain(|_, since| now < *since + LINGER && now > *since - 2.0);
        // De una cortina enorme solo se sueltan las piezas más cercanas. Dónde está la primera de las quietas.
        let mut still: BTreeMap<u32, f64> = BTreeMap::new();
        for (pos, place) in self.places.iter().filter(|(_, place)| !place.piece.moving) {
            let nearest = still.entry(place.whole).or_insert(FREE);
            *nearest = nearest.min(away(moment.camera, *pos));
        }
        for (id, whole) in &mut self.wholes {
            let step = ticks / EASE;
            whole.wind += (whole.exposure.wind - whole.wind).clamp(-step, step);
            whole.free = (whole.free + SPREAD * f64::from(ticks)).min(still.get(id).copied().unwrap_or(FREE));
        }
        let places = &self.places;
        self.touch.advance(walkers, ticks / 20.0, |walker| rows(places, &still, walker));
        self.openings.clear();
        self.last = Some((moment, Wind::at(moment.time / 20.0, moment.rain, moment.thunder)));
        self.busy = false;
        if self.places.len() > REMEMBERED {
            self.places.clear();
            self.wholes.clear();
            self.zones.clear();
        }
    }

    /// Si la tela de la pieza que hay en `pos` hay que dibujarla: el bloque no la tiene, o la acaba de
    /// recuperar.
    pub fn draws(&self, pos: Pos, piece: Curtain) -> bool {
        piece.moving || self.resting.contains_key(&pos)
    }

    /// Lo abierta que está la pieza de `pos`, de 0 a 1.
    fn openness(&self, pos: Pos, piece: Curtain, now: f64) -> f32 {
        let still = if piece.open { 1.0 } else { 0.0 };
        self.slides.get(&pos).map_or(still, |slide| slide.openness(now))
    }

    /// Cómo queda en este fotograma la tela de la pieza que hay en `pos`.
    pub fn shape(&mut self, pos: Pos, piece: Curtain, room: &(impl World + Around)) -> Option<Shape> {
        let (moment, wind) = self.last?;
        let place = self.place(pos, piece, room, moment.time)?;
        let whole = self.wholes.get(&place.whole)?;
        let open = self.openness(pos, piece, moment.now);
        // Se abre igual para todas las piezas de la fila.
        let contacts = self.touch.contacts();
        let opening = if open < 1.0 && !contacts.is_empty() {
            let left = piece.facing.turned(1).normal();
            let start = [0, 1, 2].map(|n| pos[n] - place.right * left[n]);
            let more = place.left + place.right;
            Some(self.openings.entry((start, more)).or_insert_with(|| Opening::new(contacts, &piece, start, more)))
        } else {
            None
        };
        Some(Shape::new(pos, place, open, whole, &wind, &moment, opening))
    }

    /// Las piezas de la cortina que están encima o debajo de la de `pos`, y ella misma.
    pub fn column(&self, pos: Pos) -> impl Iterator<Item = Pos> + '_ {
        let whole = self.places.get(&pos).and_then(|place| self.wholes.get(&place.whole));
        let pieces = whole.into_iter().flat_map(|whole| &whole.pieces).copied();
        pieces.filter(move |other| [other[0], other[2]] == [pos[0], pos[2]])
    }

    /// El sitio de la pieza de `pos`. La primera vez se mide la cortina entera.
    fn place(&mut self, pos: Pos, piece: Curtain, room: &(impl World + Around), time: f64) -> Option<Place> {
        let known = self.places.get(&pos).copied().filter(|place| {
            place.piece.links == piece.links && place.piece.joins(piece) && self.wholes.contains_key(&place.whole)
        });
        let Some(place) = known else {
            self.measure(pos, piece, room, time);
            return self.places.get(&pos).copied();
        };
        let whole = self.wholes.get_mut(&place.whole)?;
        let late = time > whole.looked + LOOK && !std::mem::replace(&mut self.busy, true);
        if whole.changed || late && whole.partial {
            self.measure(pos, piece, room, time);
        } else if late {
            whole.looked = time;
            whole.exposure = Exposure::of(&whole.pieces, piece.facing, piece.hang, room);
        }
        self.places.get(&pos).copied()
    }

    /// Mide la cortina a la que pertenece la pieza de `pos`.
    fn measure(&mut self, pos: Pos, piece: Curtain, room: &(impl World + Around), time: f64) {
        let found = curtain::pieces(room, pos, piece);
        // Si ya se movía, sigue como estaba.
        let old: BTreeSet<u32> = found.iter().filter_map(|(pos, _)| Some(self.places.get(pos)?.whole)).collect();
        let old = old.iter().filter_map(|whole| self.wholes.remove(whole)).map(|whole| (whole.wind, whole.free));
        let (wind, free) = old.fold((0.0, FREE), |all, one| (one.0.max(all.0), one.1.min(all.1)));

        let id = self.next;
        self.next = self.next.wrapping_add(1);
        let all: BTreeMap<Pos, Curtain> = found.iter().copied().collect();
        let beside = |pos: Pos, edge: Edge| {
            let next = edge.step(piece.facing, pos);
            (all[&pos].links[edge as usize] && all.contains_key(&next)).then_some(next)
        };
        let line = |start: Pos, edge: Edge| std::iter::successors(Some(start), move |pos| beside(*pos, edge));
        let mut places: BTreeMap<Pos, Place> = all
            .iter()
            .map(|(pos, piece)| (*pos, Place { piece: *piece, whole: id, left: 0, right: 0, above: 0 }))
            .collect();
        for start in all.keys().filter(|pos| beside(**pos, Edge::Left).is_none()) {
            let row: Vec<Pos> = line(*start, Edge::Right).take(all.len()).collect();
            for (left, pos) in row.iter().enumerate() {
                let place = places.get_mut(pos).expect("es de la cortina");
                (place.left, place.right) = (left as i32, (row.len() - 1 - left) as i32);
            }
        }
        for start in all.keys().filter(|pos| beside(**pos, Edge::Up).is_none()) {
            for (above, pos) in line(*start, Edge::Down).take(all.len()).enumerate() {
                places.get_mut(&pos).expect("es de la cortina").above = above as i32;
            }
        }
        let partial = all.iter().any(|(pos, piece)| {
            Edge::ALL.into_iter().any(|edge| piece.links[edge as usize] && !all.contains_key(&edge.step(piece.facing, *pos)))
        });
        let pieces: Vec<Pos> = all.into_keys().collect();
        let exposure = Exposure::of(&pieces, piece.facing, piece.hang, room);
        self.zones.extend(pieces.iter().copied().map(zone));
        self.places.append(&mut places);
        self.wholes.insert(id, Whole { pieces, exposure, wind, free, looked: time, partial, changed: false });
    }
}

/// La zona en la que está `pos`.
fn zone(pos: Pos) -> Pos {
    pos.map(|n| n.div_euclid(ZONE))
}

/// Los bloques que hay de `camera` al bloque de `pos`, por lo menos.
fn away(camera: [f64; 3], pos: Pos) -> f64 {
    let to = [0, 1, 2].map(|n| f64::from(pos[n]) + 0.5 - camera[n]);
    (to.iter().map(|n| n * n).sum::<f64>().sqrt() - 0.75f64.sqrt()).max(0.0)
}

/// Si cerca de la pieza de `pos` hay alguna quieta en su cortina: la tela no se puede apartar entera.
fn is_held(places: &BTreeMap<Pos, Place>, pos: Pos, place: &Place) -> bool {
    let left = place.piece.facing.turned(1).normal();
    let [beside, above] = ROOM;
    let near = (-beside..=beside).flat_map(|n| (-1..=above).map(move |y| (n, y)));
    let near = near.map(|(n, y)| [pos[0] + n * left[0], pos[1] + y, pos[2] + n * left[2]]);
    near.filter_map(|pos| places.get(&pos)).any(|other| other.whole == place.whole && !other.piece.moving)
}

/// Las filas de tela que `walker` tiene al alcance: una por plano. `still` son las cortinas que tienen alguna
/// pieza quieta.
fn rows(places: &BTreeMap<Pos, Place>, still: &BTreeMap<u32, f64>, walker: &Walker) -> Vec<Row> {
    let cells = |n: usize, low: f64, high: f64| {
        (walker.feet[n] + low).floor() as i32..=(walker.feet[n] + high).floor() as i32
    };
    let (beside, height) = (walker.body.reach(), f64::from(walker.body.size[1]));
    let edge = (height / 3.0).min(0.1);
    let mut rows: Vec<Row> = Vec::new();
    for y in cells(1, edge, height - edge) {
        for (x, z) in cells(0, -beside, beside).flat_map(|x| cells(2, -beside, beside).map(move |z| (x, z))) {
            let pos = [x, y, z];
            let Some(place) = places.get(&pos).filter(|place| place.piece.moving) else {
                continue;
            };
            if still.contains_key(&place.whole) && is_held(places, pos, place) {
                continue;
            }
            let plane = Plane::of(&place.piece, pos);
            let start = cloth::corner(plane.facing, pos)[0];
            let row = Row {
                plane,
                ends: [start - 16.0 * f64::from(place.right), start + 16.0 + 16.0 * f64::from(place.left)],
            };
            // De dos filas del mismo plano, la que tiene delante.
            let at = cloth::along(plane.facing, walker.feet)[0];
            let outside = |row: &Row| (row.ends[0] - at).max(at - row.ends[1]);
            match rows.iter_mut().find(|other| other.plane == plane) {
                Some(other) if outside(&row) < outside(other) => *other = row,
                Some(_) => {}
                None => rows.push(row),
            }
        }
    }
    rows
}

/// Un hueco en una pieza a una altura, y el punto en reposo por el que se abre.
type Part = (f32, Gap);

/// Cómo abren en un fotograma una fila de tela los que la tocan. A lo ancho se mide desde su extremo derecho.
#[derive(Debug)]
struct Opening {
    /// A qué altura está, y lo que mide.
    height: f64,
    wide: f32,
    /// Quiénes la abren, y por dónde.
    partings: Vec<(f32, Parting)>,
    /// Los huecos que hay a cada altura con la fila así de abierta.
    parts: Vec<([f32; 2], Vec<Part>)>,
}

impl Opening {
    /// La de la fila que empieza en `start`, donde cuelga `piece`, y tiene `more` piezas más.
    fn new(contacts: &[Contact], piece: &Curtain, start: Pos, more: i32) -> Self {
        let [low, _, height] = cloth::corner(piece.facing, start);
        let wide = 16.0 + 16.0 * more as f32;
        let row = Row { plane: Plane::of(piece, start), ends: [low, low + f64::from(wide)] };
        let partings = touch::partings(contacts, &row).into_iter();
        let partings = partings.map(|parting| ((parting.split - low) as f32, parting)).collect();
        Self { height, wide, partings, parts: Vec::new() }
    }

    /// Los huecos que hay a la altura `y` si la fila está `open` abierta, de 0 a 1.
    fn parts(&mut self, y: f32, open: f32) -> &[Part] {
        let known = self.parts.iter().position(|(at, _)| *at == [y, open]);
        let n = known.unwrap_or_else(|| {
            let mut parts: Vec<Part> = Vec::new();
            let height = self.height + f64::from(y);
            for (split, parting) in &self.partings {
                let shown = (1.0 - open) * parting.shown(height);
                if shown < 0.001 {
                    // Está muy por encima o muy por debajo.
                    continue;
                }
                let rest = slid(*split, *split, [0.0, self.wide], open);
                let from = [false, true].map(|to_left| {
                    let side = |other: f32| if *split == other { to_left } else { *split > other };
                    parts.iter().fold(rest, |at, (other, gap)| gap.part(at, side(*other)))
                });
                // Si alguien más la ha corrido ya por ahí, solo hace falta lo que falte. La que le ha echado
                // encima la devuelve según lo que se le note.
                let missing = |shift: f32, moved: f32| (shift - moved.max(shown * moved)).max(0.0);
                let [right, left] = parting.shifts(height).map(|n| n * (1.0 - open));
                let shifts = [missing(right, rest - from[0]), missing(left, from[1] - rest)];
                parts.push((*split, Gap::new(from, shifts, [from[0], self.wide - from[1]], parting.reach)));
            }
            self.parts.push(([y, open], parts));
            self.parts.len() - 1
        });
        &self.parts[n].1
    }
}

/// Dónde queda, solo por lo abierta que está la fila que va de `low` a `high`, el punto `x` de un trozo que
/// tiene el centro en `middle`. Cada mitad de la fila va hacia su lado y acaba dentro de su montón.
fn slid(x: f32, middle: f32, [low, high]: [f32; 2], open: f32) -> f32 {
    if open <= 0.0 {
        return x;
    }
    let half = (high - low) / 2.0;
    let fold = if half > 8.0 { cloth::WIDE } else { cloth::NARROW };
    let end = if high - middle < half { high } else { low };
    end + (1.0 + open * (fold / half - 1.0)) * (x - end)
}

/// Cómo queda la tela de una pieza en un fotograma.
#[derive(Clone, Debug)]
pub struct Shape {
    piece: Curtain,
    /// Lo abierta que está, de 0 a 1.
    open: f32,
    /// Si la aparta alguien.
    fine: bool,
    /// Las piezas que tiene en su fila a la izquierda y a la derecha.
    left: i32,
    right: i32,
    /// Los huecos y lo que se va hacia atrás en cada altura de [`Sheet::levels`].
    parts: [Vec<Part>; 3],
    depths: [[f32; EDGES]; 3],
}

impl Shape {
    /// La de una pieza que no se mueve, que es la que tiene su bloque.
    pub fn resting(piece: Curtain) -> Self {
        let beside = |edge: Edge| i32::from(piece.links[edge as usize]);
        Self {
            piece,
            open: if piece.open { 1.0 } else { 0.0 },
            fine: false,
            left: beside(Edge::Left),
            right: beside(Edge::Right),
            parts: [const { Vec::new() }; 3],
            depths: [[0.0; EDGES]; 3],
        }
    }

    fn new(
        pos: Pos,
        place: Place,
        open: f32,
        whole: &Whole,
        wind: &Wind,
        moment: &Moment,
        mut opening: Option<&mut Opening>,
    ) -> Self {
        let Place { piece, left, right, above, .. } = place;
        let (facing, hang) = (piece.facing, piece.hang);
        let corner = cloth::corner(facing, pos);
        let mut shape = Self {
            piece,
            open,
            fine: false,
            left,
            right,
            parts: [const { Vec::new() }; 3],
            depths: [[0.0; EDGES]; 3],
        };
        let shut = 1.0 - open;
        if shut <= 0.0 {
            return shape;
        }

        // Dónde empieza la pieza en su fila, y los huecos que mueven su tela.
        let start = 16.0 * right as f32;
        if let Some(opening) = &mut opening {
            shape.fine = true;
            for (level, y) in shape.sheet(true).levels().iter().enumerate() {
                let mut edges = [shape.slid(0.0, 1.0), shape.slid(16.0, 15.0)];
                for (split, gap) in opening.parts(*y, open) {
                    let (split, gap) = (split - start, gap.seen_from(start));
                    if let Some(pulled) = gap.pull(edges, split) {
                        edges = pulled;
                        shape.parts[level].push((split, gap));
                    }
                }
            }
            shape.fine = shape.parts.iter().flatten().any(|(_, gap)| gap.shift() > 0.03);
            if !shape.fine {
                shape.parts = [const { Vec::new() }; 3];
            }
        }
        let levels = shape.sheet(true).levels();
        let partings = opening.map_or(&[][..], |opening| &opening.partings);
        let pushing = || {
            let partings = partings.iter().map(|(split, parting)| (split - start, parting));
            partings.filter(|(split, parting)| split + parting.reach > 0.0 && split - parting.reach < 16.0)
        };

        // Lejos el viento ya no se nota. Se mira en las cuatro esquinas, que son también las de las de
        // al lado.
        let (blown, near) = (whole.wind * shut, whole.sight(moment.sight));
        let sight = |x: f32, y: f32| {
            let (turn, by) = cloth::turn(facing);
            let (sin, cos) = turn.sin_cos();
            let z = cloth::axis(hang);
            let local = [x * cos + z * sin + by[0], y, z * cos - x * sin + by[2]];
            let point = [0, 1, 2].map(|n| f64::from(pos[n]) + f64::from(local[n]) / 16.0);
            wind::in_sight(point, moment.camera, near)
        };
        let seen = if blown > 0.0 { [16.0, 0.0].map(|y| [0.0, 16.0].map(|x| sight(x, y))) } else { [[0.0; 2]; 2] };
        let windy = blown > 0.0 && seen.iter().flatten().any(|n| *n > 0.0);
        for (level, y) in levels.iter().enumerate() {
            let below = ROD - y + 16.0 * above as f32;
            let mut depths = [0.0; EDGES];
            if windy {
                depths = wind.depths(facing, hang, corner, below, whole.exposure.blocked);
                let down = 1.0 - y / 16.0;
                let [right, left] = [0, 1].map(|side| seen[0][side] + (seen[1][side] - seen[0][side]) * down);
                for (n, depth) in depths.iter_mut().enumerate() {
                    *depth *= blown * (right + (left - right) * n as f32 / (EDGES - 1) as f32);
                }
            }
            let bar = corner[2] + f64::from(y + below);
            // Varios a la vez no se la llevan más lejos que el que más.
            let mut most = [(0.0f32, 0.0f32); EDGES];
            for (split, parting) in pushing() {
                let push = parting.push(below, bar);
                for (n, (back, ahead)) in most.iter_mut().enumerate() {
                    let push = push * parting.near(2.0 * n as f32 - split);
                    (*back, *ahead) = (back.min(push), ahead.max(push));
                }
            }
            for (depth, (back, ahead)) in depths.iter_mut().zip(most) {
                *depth += shut * (back + ahead);
            }
            if hang == Hang::Wall {
                // Detrás está la pared.
                depths = depths.map(|depth| depth.min(0.0));
            }
            shape.depths[level] = depths;
        }
        shape
    }

    /// Lo abierta que está, de 0 a 1.
    pub fn open(&self) -> f32 {
        self.open
    }

    /// Si cuelga igual que la del bloque cerrado.
    pub fn is_still(&self) -> bool {
        self.open <= 0.0 && !self.fine && self.depths == [[0.0; EDGES]; 3]
    }

    /// El modelo de la tela extendida, vista por delante o por detrás.
    pub fn sheet(&self, front: bool) -> Sheet {
        let [up, down, ..] = self.piece.links;
        Sheet { hang: self.piece.hang, bar: !up, hem: !down, front, fine: self.fine, sheer: false }
    }

    /// Los montones de tela recogida que hay en esta pieza, y dónde.
    pub fn folds(&self, front: bool) -> impl Iterator<Item = (Fold, Pose)> {
        let [up, down, ..] = self.piece.links;
        let wide = self.left + self.right > 0;
        let fold = Fold { hang: self.piece.hang, bar: !up, hem: !down, front, wide };
        let (open, ends) = (self.open, [(self.left, true), (self.right, false)]);
        ends.into_iter()
            .filter(move |(beside, _)| *beside == 0 && open > 0.02)
            .map(move |(_, at_left)| (fold, fold.pose(at_left, open)))
    }

    /// Dónde queda, solo por lo abierta que está, el punto `x` de un trozo que tiene el centro en `middle`.
    fn slid(&self, x: f32, middle: f32) -> f32 {
        slid(x, middle, [-16.0 * self.right as f32, 16.0 + 16.0 * self.left as f32], self.open)
    }
}

impl Drape for Shape {
    fn across(&self, strip: usize, level: usize) -> [f32; 2] {
        let middle = 2.0 * strip as f32 + 1.0;
        let edges = [middle - 1.0, middle + 1.0].map(|x| self.slid(x, middle));
        self.parts[level].iter().fold(edges, |edges, (split, gap)| gap.strip(edges, split - middle))
    }

    fn depths(&self, level: usize) -> [f32; EDGES] {
        self.depths[level]
    }

    /// Un poco más fina según se recoge, para quedar dentro del montón.
    fn thin(&self) -> f32 {
        1.0 - 0.15 * self.open
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cloth::tests::placed;
    use crate::cloth::{NARROW, STRIPS, WIDE};
    use crate::curtain::Facing;
    use crate::touch::Body;

    /// Una cortina de `size` piezas de ancho y de alto, y lo que se ve de ella. Está al aire libre o
    /// dentro de una casa.
    struct Scene {
        cells: BTreeMap<Pos, Curtain>,
        facing: Facing,
        outside: bool,
        stage: Stage,
    }

    impl World for Scene {
        fn curtain(&self, pos: Pos) -> Option<(Curtain, bool)> {
            self.cells.get(&pos).map(|piece| (*piece, true))
        }
        fn free(&self, _: Pos) -> bool {
            false
        }
    }
    impl Around for Scene {
        fn stops(&self, _: Pos, _: Facing) -> bool {
            false
        }
        fn is_outside(&self, _: Pos) -> bool {
            self.outside
        }
    }

    impl Scene {
        fn new(size: [i32; 2], facing: Facing, hang: Hang) -> Self {
            let piece = Curtain { facing, hang, open: false, moving: true, powered: false, links: [false; 4] };
            let left = facing.turned(1).normal();
            let cells = (0..size[0]).flat_map(|n| (0..size[1]).map(move |y| (n, y))).map(|(n, y)| {
                let links = [(Edge::Up, y < size[1] - 1), (Edge::Down, y > 0), (Edge::Left, n < size[0] - 1), (Edge::Right, n > 0)];
                let piece = links.into_iter().fold(piece, |piece, (edge, joined)| piece.linked(edge, joined));
                ([n * left[0], y, n * left[2]], piece)
            });
            Self { cells: cells.collect(), facing, outside: false, stage: Stage::default() }
        }

        /// La cambia entera, y se lo cuenta a la pantalla.
        fn set(&mut self, clock: f64, open: bool, moving: bool) {
            for (pos, piece) in &mut self.cells {
                let old = std::mem::replace(piece, Curtain { open, moving, ..*piece });
                self.stage.change(*pos, clock, Some(old), Some(*piece));
            }
        }

        /// Deja quietas las que están a `far` bloques o más de la primera.
        fn hold(&mut self, clock: f64, far: i32) {
            for (pos, piece) in self.cells.iter_mut().filter(|(pos, _)| pos[0].abs() >= far) {
                let old = std::mem::replace(piece, Curtain { moving: false, ..*piece });
                self.stage.change(*pos, clock, Some(old), Some(*piece));
            }
        }

        fn frame(&mut self, now: f64, walkers: &[Walker]) -> BTreeMap<Pos, Shape> {
            let (camera, sight) = ([0.5, 1.6, 3.0], [18.0, 28.0]);
            let moment = Moment { time: now, now, camera, sight, rain: 0.0, thunder: 0.0 };
            self.stage.advance(moment, walkers);
            let mut stage = std::mem::take(&mut self.stage);
            let drawn = self.cells.iter().filter(|(pos, piece)| stage.draws(**pos, **piece));
            let drawn: Vec<(Pos, Curtain)> = drawn.map(|(pos, piece)| (*pos, *piece)).collect();
            let shapes = drawn.into_iter().map(|(pos, piece)| (pos, stage.shape(pos, piece, self).unwrap())).collect();
            self.stage = stage;
            shapes
        }

        /// Dónde empieza y acaba cada fila, con la medida de [`cloth::along`].
        fn ends(&self) -> [f64; 2] {
            let starts = || self.cells.keys().map(|pos| cloth::corner(self.facing, *pos)[0]);
            [starts().fold(f64::MAX, f64::min), starts().fold(f64::MIN, f64::max) + 16.0]
        }

        /// Los bordes de cada tira de una fila a la altura `y`, de derecha a izquierda y con la medida de
        /// [`cloth::along`].
        fn strips(&self, shapes: &BTreeMap<Pos, Shape>, row: i32, y: f32) -> Vec<(f64, f64)> {
            let mut strips = Vec::new();
            for (pos, shape) in shapes.iter().filter(|(pos, _)| pos[1] == row) {
                let start = cloth::corner(self.facing, *pos)[0];
                let levels = shape.sheet(true).levels();
                let n = levels.iter().position(|level| *level <= y).unwrap();
                let part = if n == 0 { 1.0 } else { (levels[n - 1] - y) / (levels[n - 1] - levels[n]) };
                for strip in 0..STRIPS {
                    let [low, high] = [n, n.saturating_sub(1)].map(|n| shape.across(strip, n));
                    let [from, to] = [0, 1].map(|side| start + f64::from(high[side] + (low[side] - high[side]) * part));
                    strips.push((from, to));
                }
            }
            // Por el centro: el borde de una sin ancho y el de la que la sigue solo difieren en el redondeo.
            strips.sort_by(|a, b| (a.0 + a.1).total_cmp(&(b.0 + b.1)));
            strips
        }
    }

    /// Los huecos de una fila que va de `low` a `high`: los que hay entre dos tiras y los de los extremos.
    fn gaps(strips: &[(f64, f64)], [low, high]: [f64; 2]) -> Vec<f64> {
        let from = std::iter::once(low).chain(strips.iter().map(|strip| strip.1));
        let to = strips.iter().map(|strip| strip.0).chain(std::iter::once(high));
        from.zip(to).map(|(from, to)| to - from).collect()
    }

    /// Las rendijas por las que se ve desde `eye`, en píxeles, lo que hay al otro lado de una cortina que
    /// mira al norte y de la que se dibuja un solo lado. No cuenta el hueco que se abre entre los bordes
    /// `split` de sus tiras.
    fn holes(shapes: &BTreeMap<Pos, Shape>, front: bool, eye: [f32; 3], split: &[f32]) -> Vec<[f32; 2]> {
        // Todo se lleva, visto desde ahí, a un mismo plano.
        let onto = |v: [f32; 3]| {
            let part = (8.0 - eye[2]) / (v[2] - eye[2]);
            [0, 1].map(|n| eye[n] + (v[n] - eye[n]) * part)
        };
        let (mut faces, mut knots) = (Vec::new(), Vec::new());
        let mut beside: BTreeMap<(i32, i32), [Vec<[f32; 2]>; 2]> = BTreeMap::new();
        let ends = [0, 1].map(|n| shapes.keys().map(|pos| pos[n]).max().unwrap() as f32 * 16.0 + 16.0);
        for (pos, shape) in shapes {
            let corner = pos.map(|n| 16.0 * n as f32);
            for (patch, place) in placed(shape.sheet(front), shape) {
                for (n, face) in patch.faces.iter().enumerate() {
                    let world = face.corners.map(|v| {
                        let at = place(v);
                        [at[0] + corner[0], at[1] + corner[1], at[2]]
                    });
                    let seen = world.map(onto);
                    faces.push(seen);
                    if face.normal[2] == 0.0 {
                        continue;
                    }
                    let rest = face.corners.map(|v| [0, 1].map(|n| v[n] + patch.origin[n] + corner[n]));
                    let middle = (rest[0][1] + rest[1][1]) / 2.0;
                    for (rest, (world, seen)) in rest.into_iter().zip(world.into_iter().zip(seen)) {
                        if rest[1] > 0.4 && rest[1] < ends[1] - 0.4 {
                            knots.push(seen);
                        }
                        if n == 0 && split.iter().any(|split| (rest[0] - split).abs() < 0.5) {
                            let level = beside.entry((pos[1], patch.origin[1] as i32)).or_default();
                            let level = &mut level[usize::from(rest[1] < middle)];
                            level.push(seen);
                            // En un extremo, el hueco llega hasta el marco.
                            if rest[0] <= 0.0 || rest[0] >= ends[0] {
                                level.push(onto([rest[0], world[1], world[2]]));
                            }
                        }
                    }
                }
            }
        }
        // El marco.
        for (x, out) in [(0.0, -40.0), (ends[0], ends[0] + 40.0)] {
            for [a, b] in [[[x, 0.0], [x, 16.0]], [[x, 0.0], [out, 0.0]], [[x, 16.0], [out, 16.0]]] {
                let at = |[x, z]: [f32; 2], y: f32| onto([x, y, z]);
                faces.push([at(a, ends[1] + 40.0), at(a, 0.0), at(b, 0.0), at(b, ends[1] + 40.0)]);
            }
        }
        for [a, b] in [[[0.0, 0.0], [0.0, 16.0]], [[0.0, 0.0], [40.0, 0.0]], [[0.0, 16.0], [40.0, 16.0]]] {
            let at = |[y, z]: [f32; 2], x: f32| onto([x, ends[1] + y, z]);
            faces.push([at(a, -40.0), at(a, ends[0] + 40.0), at(b, ends[0] + 40.0), at(b, -40.0)]);
        }
        // El hueco, que se ve entre las dos tiras de al lado.
        for [high, low] in beside.into_values() {
            let end = |points: &[[f32; 2]], side: f32| {
                points.iter().copied().max_by(|a, b| (side * a[0]).total_cmp(&(side * b[0]))).unwrap()
            };
            faces.push([end(&high, -1.0), end(&low, -1.0), end(&low, 1.0), end(&high, 1.0)]);
        }
        let covers = |face: &[[f32; 2]; 4], p: [f32; 2]| {
            [(0, 1, 2), (0, 2, 3)].into_iter().any(|(a, b, c)| {
                let side = |a: [f32; 2], b: [f32; 2]| (b[0] - a[0]) * (p[1] - a[1]) - (b[1] - a[1]) * (p[0] - a[0]);
                let sides = [side(face[a], face[b]), side(face[b], face[c]), side(face[c], face[a])];
                sides.iter().all(|n| *n >= 0.0) || sides.iter().all(|n| *n <= 0.0)
            })
        };
        // Solo puede haberlas donde se juntan las esquinas.
        let mut holes = Vec::new();
        for knot in knots {
            let close = |face: &&[[f32; 2]; 4]| {
                (0..2).all(|n| face.iter().any(|v| v[n] < knot[n] + 0.8) && face.iter().any(|v| v[n] > knot[n] - 0.8))
            };
            let close: Vec<_> = faces.iter().filter(close).collect();
            for (x, y) in (-9..=9).flat_map(|x| (-9..=9).map(move |y| (x, y))) {
                let p = [knot[0] + 0.043 + 0.08 * x as f32, knot[1] + 0.031 + 0.08 * y as f32];
                // Más abajo del suelo no se ve nada.
                let far = if eye[2] < 8.0 { 16.0 } else { 0.0 };
                let floor = eye[1] + (p[1] - eye[1]) * (far - eye[2]) / (8.0 - eye[2]);
                if floor > 0.0 && !close.iter().any(|face| covers(face, p)) {
                    holes.push(p);
                }
            }
        }
        holes
    }

    #[test]
    fn nothing_moves_beside_the_ones_that_stay_still() {
        for (facing, hang) in [(Facing::North, Hang::Center), (Facing::South, Hang::Wall)] {
            let mut scene = Scene::new([12, 3], facing, hang);
            scene.outside = true;
            let side = f64::from(facing.turned(1).normal()[0]);
            let far = |pos: Pos| if side < 0.0 { -pos[0] } else { pos[0] };
            let near = Walker { id: 7, ..walker(0.5 + 1.5 * side, 0.5) };
            let (mut blown, mut parted) = (0.0f32, 0);
            for frame in 0..400 {
                if frame == 100 {
                    scene.hold(200.0, 8);
                }
                // Uno pasa por donde se mueve entera y otro junto a las quietas.
                let walkers = [near, walker(0.5 + 6.5 * side, 0.5)];
                let shapes = scene.frame(2.0 * f64::from(frame), if frame < 200 { &[] } else { &walkers });
                for (pos, shape) in shapes.iter().filter(|_| frame > 100) {
                    let levels = shape.sheet(true).levels().len();
                    let last = shape.depths[..levels].iter().map(|depths| depths[EDGES - 1].abs()).fold(0.0, f32::max);
                    match far(*pos) {
                        0 => blown = blown.max(last),
                        1 | 2 => parted += i32::from(shape.fine),
                        5..=7 => assert!(!shape.fine, "{facing:?} {hang:?} {frame} {pos:?}"),
                        _ => {}
                    }
                    assert!(far(*pos) < 7 || last < 0.001, "{facing:?} {hang:?} {frame} {pos:?}: {last}");
                }
            }
            assert!(blown > 0.5 && parted > 100, "{facing:?} {hang:?}: {blown} {parted}");
        }
    }

    #[test]
    fn the_cloth_never_jumps_when_someone_leaves() {
        for (apart, higher) in [(0.3, 0.0), (0.6, 0.0), (1.0, 0.0), (-0.5, 1.2), (0.4, 2.0), (-0.8, 2.6)] {
            let mut scene = Scene::new([5, 5], Facing::North, Hang::Center);
            let stays = walker(2.3, 0.5);
            let people = [stays, Walker { id: 2, feet: [2.3 + apart, higher, 0.5], ..stays }];
            let mut last: Vec<(f64, f64)> = Vec::new();
            for frame in 0..220 {
                // Primero se va uno y después el otro.
                let here = [60, 130].iter().filter(|leaves| frame < **leaves).count();
                let shapes = scene.frame(0.5 * f64::from(frame), &people[..here]);
                let strips = (0..5).flat_map(|row| [0.0, 8.0, 13.9].map(|y| scene.strips(&shapes, row, y)));
                let strips: Vec<(f64, f64)> = strips.flatten().collect();
                if frame > 40 {
                    for (now, then) in strips.iter().zip(&last) {
                        // Las que cambian de lado casi no tienen ancho.
                        let thin = (now.1 - now.0).max(then.1 - then.0) < 1.0;
                        let by = (now.0 - then.0).abs().max((now.1 - then.1).abs());
                        assert!(by < 2.5 || thin, "a {apart} y {higher}, fotograma {frame}: {then:?} {now:?}");
                    }
                }
                last = strips;
            }
        }
    }

    #[test]
    fn nothing_shows_through_the_moving_cloth() {
        // Quien mira, y el sol, que ve las mismas caras que quien mira pero desde el otro lado.
        let eyes = [
            (true, [16.0, 26.0, -40.0]),
            (true, [50.0, 40.0, -30.0]),
            (false, [16.0, 26.0, 56.0]),
            (false, [-20.0, 45.0, 40.0]),
            (true, [3000.0, 4000.0, 9000.0]),
            (false, [-2000.0, 6000.0, -9000.0]),
        ];
        for (hang, axis) in [(Hang::Wall, 0.85), (Hang::Center, 0.5)] {
            let mut scene = Scene::new([2, 2], Facing::North, hang);
            scene.outside = true;
            // Desde dónde y hasta dónde anda, a lo largo de la cortina, antes de pararse.
            let walks = [
                None,
                None,
                None,
                Some((0.95, 0.95, -0.3)),
                Some((1.2, 1.2, 0.0)),
                Some((0.6, 0.6, 0.2)),
                Some((1.8, 1.8, 0.5)),
                Some((0.4, 1.23, 0.1)),
                Some((1.9, 0.72, -0.2)),
                Some((0.3, 1.02, 0.4)),
                Some((0.3, 0.3, 0.0)),
                Some((0.65, 0.65, 0.0)),
                Some((1.38, 1.38, 0.1)),
                Some((1.31, 1.45, 0.0)),
                Some((0.8, 0.62, 0.1)),
            ];
            for (n, at) in walks.into_iter().enumerate() {
                let walkers = |k: i32| at.map(|(from, to, z)| walker(from + (to - from) * f64::from(k.min(25)) / 25.0, axis + z));
                let frames = (0..50).map(|k| scene.frame(97.0 * n as f64 + f64::from(k), walkers(k).as_slice()));
                let shapes = frames.last().unwrap();
                // El borde entre las dos tiras que se separan. La que está cambiando de lado casi no se ve, y
                // entonces es entre las que tiene al lado.
                let (pos, piece) = scene.cells.first_key_value().unwrap();
                let row = Row { plane: Plane::of(piece, *pos), ends: scene.ends() };
                let partings = touch::partings(scene.stage.touch.contacts(), &row);
                let split = partings.first().map_or(Vec::new(), |parting| {
                    let strip = parting.split as f32 / 2.0;
                    let changing = (strip.fract() - 0.5).abs() < 0.25;
                    if changing { vec![2.0 * strip.floor(), 2.0 * strip.ceil()] } else { vec![2.0 * strip.round()] }
                });
                assert_eq!(shapes.values().any(|shape| shape.fine), at.is_some());
                for (front, eye) in eyes {
                    let holes = holes(&shapes, front, eye, &split);
                    assert!(holes.is_empty(), "{hang:?} {at:?} {front} {eye:?}: {} {:?}", holes.len(), holes.first());
                }
            }
        }
    }

    fn near(a: f64, b: f64) -> bool {
        (a - b).abs() < 0.01
    }

    /// Alguien que cruza por x = `at` y está en z = `z`.
    fn walker(at: f64, z: f64) -> Walker {
        Walker { id: 1, feet: [at, 0.0, z], body: Body { size: [0.6, 1.8], upright: true }, rider: None }
    }

    #[test]
    fn it_starts_as_a_closed_curtain_and_ends_in_its_folds() {
        for width in 1..=5 {
            let mut scene = Scene::new([width, 1], Facing::North, Hang::Wall);
            scene.set(0.0, false, false);
            scene.frame(0.0, &[]);
            scene.set(0.0, true, true);
            // Extendida: una tira tras otra, y nada recogido.
            let shapes = scene.frame(0.0, &[]);
            assert!(shapes.values().all(|shape| shape.folds(true).count() == 0));
            for (n, strip) in scene.strips(&shapes, 0, 0.0).into_iter().enumerate() {
                assert!(near(strip.0, 2.0 * n as f64) && near(strip.1, 2.0 * n as f64 + 2.0), "{width}: {strip:?}");
            }
            // Abierta: un montón en cada extremo, con toda la tela dentro.
            let shapes = scene.frame(f64::from(TICKS), &[]);
            let (fold, end) = (f64::from(if width == 1 { NARROW } else { WIDE }), 16.0 * f64::from(width));
            let folds: Vec<(f64, f64)> = shapes
                .iter()
                .flat_map(|(pos, shape)| shape.folds(true).map(|(fold, pose)| (16 * pos[0], fold.width(), pose)))
                .map(|(x, width, pose)| (f64::from(x) + f64::from(pose.at[0]), f64::from(width * pose.scale[0])))
                .collect();
            assert_eq!(folds.len(), 2);
            for (at, wanted) in [(0.0, fold), (end - fold, fold)] {
                assert!(folds.iter().any(|fold| near(fold.0, at) && near(fold.1, wanted)), "{folds:?}");
            }
            for strip in scene.strips(&shapes, 0, 0.0) {
                assert!(strip.1 <= fold + 0.01 || strip.0 >= end - fold - 0.01, "{width}: {strip:?}");
            }
        }
    }

    #[test]
    fn the_cloth_parts_in_the_middle_and_nowhere_else() {
        for width in 1..=5 {
            let mut scene = Scene::new([width, 1], Facing::South, Hang::Center);
            scene.frame(0.0, &[]);
            scene.set(0.0, true, true);
            for time in 1..TICKS {
                let shapes = scene.frame(f64::from(time), &[]);
                let strips = scene.strips(&shapes, 0, 0.0);
                let ends = scene.strips(&Scene::new([width, 1], Facing::South, Hang::Center).frame(0.0, &[]), 0, 0.0);
                assert!(near(strips[0].0, ends[0].0) && near(strips[strips.len() - 1].1, ends[ends.len() - 1].1));
                let gaps: Vec<usize> = (1..strips.len()).filter(|n| !near(strips[n - 1].1, strips[*n].0)).collect();
                assert_eq!(gaps, [4 * width as usize], "{width} a {time}");
            }
        }
    }

    #[test]
    fn a_change_of_mind_goes_on_from_where_it_was() {
        let mut scene = Scene::new([2, 1], Facing::North, Hang::Wall);
        let open = |shapes: &BTreeMap<Pos, Shape>| shapes[&[0, 0, 0]].open();
        scene.frame(100.0, &[]);
        scene.set(100.0, true, true);
        let before = open(&scene.frame(103.0, &[]));
        // La hora del mundo va a saltos; la del fotograma, no.
        scene.set(102.0, false, true);
        let after = open(&scene.frame(103.0, &[]));
        assert!(before > 0.1 && (before - after).abs() < 0.001, "{before} {after}");
        // Y acaba cuando iba a acabar.
        assert!(open(&scene.frame(109.0, &[])) > 0.0);
        assert_eq!(open(&scene.frame(110.0, &[])), 0.0);
    }

    #[test]
    fn it_is_drawn_until_the_block_has_its_cloth_again() {
        let mut scene = Scene::new([3, 1], Facing::North, Hang::Wall);
        // El bloque está sin tela: se dibuja lo que haga falta.
        assert_eq!(scene.frame(500.0, &[]).len(), 3);
        scene.set(501.0, false, false);
        assert_eq!(scene.frame(501.0, &[]).len(), 3);
        assert_eq!(scene.frame(501.0 + LINGER, &[]).len(), 0);
        // Y al revés, desde el primer momento.
        scene.set(510.0, false, true);
        assert_eq!(scene.frame(510.0, &[]).len(), 3);
        // Si se quita el bloque, se va con él.
        scene.set(511.0, false, false);
        let gone = std::mem::take(&mut scene.cells);
        gone.into_iter().for_each(|(pos, piece)| scene.stage.change(pos, 511.0, Some(piece), None));
        assert!(scene.frame(511.0, &[]).is_empty() && scene.stage.resting.is_empty() && scene.stage.places.is_empty());
    }

    #[test]
    fn a_player_parts_it_without_tearing_it() {
        for (size, facing, hang) in [
            ([1, 2], Facing::North, Hang::Center),
            ([1, 3], Facing::South, Hang::Wall),
            ([2, 3], Facing::South, Hang::Center),
            ([3, 2], Facing::North, Hang::Wall),
            ([5, 2], Facing::North, Hang::Center),
        ] {
            // De quien va pegado a un extremo a quien va pegado al otro.
            for step in 0..=12 {
                let mut scene = Scene::new(size, facing, hang);
                let left = scene.facing.turned(1).normal()[0];
                let at = 0.5 + f64::from(left) * ((f64::from(size[0]) - 0.6) * f64::from(step) / 12.0 - 0.2);
                let axis = f64::from(cloth::axis(hang)) / 16.0;
                let plane = if facing == Facing::North { axis } else { 1.0 - axis };
                scene.frame(0.0, &[walker(at, plane - 2.0)]);
                let ends = scene.ends();
                // Lo que cabe a cada lado de su centro: en una de un bloque de ancho, solo el cuerpo.
                let half = if size[0] > 1 { 7.0 } else { 4.85 };
                let mut parted = false;
                for n in 1..=60 {
                    let time = f64::from(n);
                    let walker = walker(at, plane - 2.0 + 4.3 * time / 60.0);
                    let shapes = scene.frame(time / 3.0, &[walker]);
                    let middle = cloth::along(facing, walker.feet)[0];
                    for (row, y) in (0..size[1]).flat_map(|row| [0.0, 5.0, 8.0, 13.0].map(|y| (row, y))) {
                        let strips = scene.strips(&shapes, row, y);
                        let seen = format!("{size:?} {facing:?} {hang:?} {at}, {row} {y}, {middle}: {strips:?}");
                        // Van una tras otra, sin salirse, y no hay más que un hueco.
                        let gaps = gaps(&strips, ends);
                        assert!(gaps.iter().all(|gap| *gap > -0.01), "{seen}");
                        assert!(gaps.iter().filter(|gap| **gap > 0.01).count() <= 1, "{seen}");
                        assert!(strips.iter().all(|strip| strip.1 >= strip.0 - 0.001), "{seen}");
                        // A la altura de los hombros cabe el cuerpo: no tiene tela delante.
                        if (walker.feet[2] - plane).abs() < 0.1 && row == 1 && y < 8.0 {
                            let clear = strips.iter().all(|strip| strip.1 < middle - half || strip.0 > middle + half);
                            assert!(clear, "{seen}");
                            // Y no se abre mucho más de lo que hace falta.
                            assert!(gaps.iter().copied().fold(0.0, f64::max) < 20.0, "{seen}");
                            parted = true;
                        }
                    }
                }
                assert!(parted);
                // Al rato, como si nada.
                let shapes = scene.frame(23.0, &[]);
                assert!(shapes.values().any(|shape| shape.fine));
                (24..400).for_each(|time| drop(scene.frame(f64::from(time), &[])));
                let still = scene.frame(400.0, &[]);
                assert!(still.values().all(|shape| !shape.fine && shape.depths == [[0.0; EDGES]; 3]));
            }
        }
    }

    #[test]
    fn it_opens_once_for_who_walks_along_it() {
        for (size, facing, hang, beside, rate) in [
            ([3, 2], Facing::North, Hang::Center, 0.2, 240),
            ([5, 3], Facing::South, Hang::Center, 0.0, 240),
            ([4, 2], Facing::North, Hang::Wall, -0.3, 240),
            ([5, 1], Facing::North, Hang::Center, -0.1, 20),
            ([5, 2], Facing::South, Hang::Wall, 0.2, 60),
            ([2, 4], Facing::South, Hang::Wall, 0.1, 144),
        ] {
            let mut scene = Scene::new(size, facing, hang);
            let axis = f64::from(cloth::axis(hang)) / 16.0;
            let z = beside + if facing == Facing::North { axis } else { 1.0 - axis };
            let far = f64::from(facing.turned(1).normal()[0] * (size[0] - 1));
            let (low, high) = (far.min(0.0) - 0.8, far.max(0.0) + 1.8);
            let heights: Vec<(i32, f32)> = (0..size[1]).flat_map(|row| [0.0, 5.0, 8.0, 13.0].map(|y| (row, y))).collect();
            let ends = scene.ends();
            let rest = scene.frame(0.0, &[]);
            let still: Vec<Vec<(f64, f64)>> = heights.iter().map(|(row, y)| scene.strips(&rest, *row, *y)).collect();
            let (mut before, mut wide) = (still, 0);
            for n in 1.. {
                let time = f64::from(n) / f64::from(rate);
                let walker = walker(low + 4.3 * time, z);
                if walker.feet[0] > high {
                    break;
                }
                let shapes = scene.frame(20.0 * time, &[walker]);
                let middle = cloth::along(facing, walker.feet)[0];
                for ((row, y), before) in heights.iter().zip(&mut before) {
                    let strips = scene.strips(&shapes, *row, *y);
                    let seen = format!("{size:?} {facing:?} a {time}, {row} {y}, {middle}: {strips:?}");
                    // Van una tras otra, sin salirse, y no hay más que un hueco.
                    let gaps = gaps(&strips, ends);
                    assert!(gaps.iter().all(|gap| *gap > -0.01), "{seen}");
                    assert!(gaps.iter().filter(|gap| **gap > 0.01).count() <= 1, "{seen}");
                    assert!(strips.iter().all(|strip| strip.1 >= strip.0 - 0.001), "{seen}");
                    // Donde está el cuerpo no hay tela.
                    if (ends[0]..ends[1]).contains(&middle) && f64::from(*y) + 16.0 * f64::from(*row) < 24.0 {
                        assert!(strips.iter().all(|strip| strip.1 < middle - 6.5 || strip.0 > middle + 6.5), "{seen}");
                        wide += 1;
                    }
                    // Y nada salta de un fotograma a otro, salvo las que cambian de lado, que casi no
                    // tienen ancho: el que les da tiempo a recuperar. Junto a un extremo cambian más deprisa.
                    for (old, new) in before.iter().zip(&strips) {
                        let moved = (new.0 - old.0).abs().max((new.1 - old.1).abs());
                        let thin = (old.1 - old.0).max(new.1 - new.0) < 7.0 * 16.0 * 4.3 / f64::from(rate);
                        assert!(moved < 300.0 / f64::from(rate) || thin, "{seen}\n{old:?} {new:?}");
                    }
                    *before = strips;
                }
            }
            assert!(wide > 0, "{size:?}");
            // Al rato, como si nada.
            (0..400).for_each(|time| drop(scene.frame(200.0 + f64::from(time), &[])));
            assert!(scene.frame(601.0, &[]).values().all(Shape::is_still), "{size:?}");
        }
    }

    #[test]
    fn those_who_cross_together_have_no_cloth_in_front() {
        // Dos personas a la vez: por el mismo sitio, una al lado de la otra, por los dos extremos, separadas.
        for (first, second) in [(2.5, 2.5), (2.2, 2.8), (0.3, 0.3), (0.3, 1.0), (4.7, 4.1), (0.3, 4.7), (1.0, 3.4), (2.0, 3.2)] {
            for late in [0.0, 0.1, 0.4] {
                let mut scene = Scene::new([5, 2], Facing::North, Hang::Center);
                scene.frame(0.0, &[]);
                let ends = scene.ends();
                for n in 1..=90 {
                    let time = f64::from(n) / 60.0;
                    let people = [(first, 0.0), (second, late)].map(|(at, late)| walker(at, -1.5 + 4.3 * (time - late)));
                    let people = [people[0], Walker { id: 8, ..people[1] }];
                    let shapes = scene.frame(20.0 * time, &people);
                    for (row, y) in [(0, 5.0), (0, 13.0), (1, 5.0), (1, 13.0)] {
                        let strips = scene.strips(&shapes, row, y);
                        let seen = format!("{first} {second} {late} a {time}, {row} {y}: {strips:?}");
                        assert!(gaps(&strips, ends).iter().all(|gap| *gap > -0.01), "{seen}");
                        assert!(strips.iter().all(|strip| strip.1 >= strip.0 - 0.001), "{seen}");
                        for walker in people.iter().filter(|walker| (walker.feet[2] - 0.5).abs() < 0.1 && row == 0 || row == 1 && y < 8.0 && (walker.feet[2] - 0.5).abs() < 0.1) {
                            let middle = 16.0 * walker.feet[0];
                            assert!(strips.iter().all(|strip| strip.1 < middle - 5.0 || strip.0 > middle + 5.0), "{middle} {seen}");
                        }
                        // Y no se abre mucho más de lo que hace falta para los dos.
                        let apart = 16.0 * f64::abs(first - second);
                        let widest = gaps(&strips, ends).into_iter().fold(0.0, f64::max);
                        assert!(widest < 18.0 + apart.min(18.0) + 6.0, "{widest} {seen}");
                    }
                }
                (0..400).for_each(|time| drop(scene.frame(40.0 + f64::from(time), &[])));
                assert!(scene.frame(441.0, &[]).values().all(Shape::is_still));
            }
        }
    }

    #[test]
    fn animals_part_it_without_tearing_it() {
        // Una gallina, un caballo con su jinete y un devastador.
        let person = Body { size: [0.6, 1.8], upright: true };
        for (size, rider) in [([0.4, 0.7], None), ([1.4, 1.6], Some((0.9, person))), ([1.95, 2.2], None)] {
            let mut scene = Scene::new([5, 3], Facing::North, Hang::Center);
            let rest = scene.frame(0.0, &[]);
            let whole = scene.strips(&rest, 0, 0.0);
            let ends = (whole[0].0, whole[whole.len() - 1].1);
            let mut most: f64 = 0.0;
            for n in 0..=120 {
                let body = Body { size, upright: false };
                let walker = Walker { body, rider, ..walker(2.3, -2.0 + 5.0 * f64::from(n) / 120.0) };
                let shapes = scene.frame(1.0 + f64::from(n) / 3.0, &[walker]);
                for (row, y) in (0..3).flat_map(|row| [0.0, 8.0, 13.0].map(|y| (row, y))) {
                    let strips = scene.strips(&shapes, row, y);
                    assert!(strips.windows(2).all(|pair| pair[0].1 <= pair[1].0 + 0.01), "{size:?} {strips:?}");
                    assert!(strips.iter().all(|strip| strip.1 >= strip.0 - 0.001), "{size:?} {strips:?}");
                    assert!(near(strips[0].0, ends.0) && near(strips[strips.len() - 1].1, ends.1), "{strips:?}");
                    let gap = strips.windows(2).map(|pair| pair[1].0 - pair[0].1).fold(0.0, f64::max);
                    // Nunca es mucho más ancho que quien pasa.
                    assert!(gap < 16.0 * f64::from(size[0]) + 14.0, "{size:?}: {gap}");
                    most = if row == 0 { most.max(gap) } else { most };
                }
            }
            assert!(most > 16.0 * f64::from(size[0]) * 0.9, "{size:?}: {most}");
            (0..400).for_each(|time| drop(scene.frame(50.0 + f64::from(time), &[])));
            assert!(scene.frame(451.0, &[]).values().all(Shape::is_still), "{size:?}");
        }
    }

    #[test]
    fn it_knows_who_is_near_a_curtain() {
        let mut scene = Scene::new([2, 2], Facing::North, Hang::Center);
        assert!(!scene.stage.is_near([0.5, 0.5, 0.5]));
        scene.frame(0.0, &[]);
        for (point, near) in [([0.5, 0.0, 3.0], true), ([-3.5, 1.0, -3.0], true), ([12.5, 0.0, 0.0], false), ([0.5, 9.0, 0.5], false)] {
            assert_eq!(scene.stage.is_near(point), near, "{point:?}");
        }
    }

    #[test]
    fn an_open_curtain_has_nothing_to_part() {
        let mut scene = Scene::new([1, 2], Facing::North, Hang::Center);
        scene.set(0.0, true, true);
        scene.set(0.0, true, false);
        (0..20).for_each(|time| drop(scene.frame(f64::from(time), &[walker(0.5, 0.5)])));
        assert!(scene.stage.touch.contacts().is_empty());
    }

    #[test]
    fn it_is_one_cloth_from_block_to_block() {
        for (facing, hang) in Facing::ALL.into_iter().flat_map(|facing| [(facing, Hang::Center), (facing, Hang::Wall)]) {
            let mut scene = Scene::new([3, 3], facing, hang);
            scene.outside = true;
            let inside = Walker { feet: [0.7, 0.3, 0.6], ..walker(0.0, 0.0) };
            (0..90).for_each(|time| drop(scene.frame(f64::from(time) / 2.0, &[inside])));
            let shapes = scene.frame(46.0, &[inside]);
            let moved = shapes.values().flat_map(|shape| shape.depths).flatten().fold(0.0, |a: f32, b| a.max(b.abs()));
            assert!(moved > 1.0, "{facing:?} {hang:?}: {moved}");
            for (pos, shape) in &shapes {
                let bottom = |shape: &Shape| shape.sheet(true).levels().len() - 1;
                if let Some(under) = shapes.get(&Edge::Down.step(facing, *pos)) {
                    let (above, below) = (shape.depths(bottom(shape)), under.depths(0));
                    assert!(above.iter().zip(below).all(|(a, b)| (a - b).abs() < 0.01), "{above:?} {below:?}");
                    for strip in 0..STRIPS {
                        let [a, b] = [shape.across(strip, bottom(shape)), under.across(strip, 0)];
                        assert!(a.iter().zip(b).all(|(a, b)| (a - b).abs() < 0.04), "{a:?} {b:?}");
                    }
                }
                if let Some(left) = shapes.get(&Edge::Left.step(facing, *pos)) {
                    for (level, other) in [(0, 0), (bottom(shape), bottom(left))] {
                        let (own, beside) = (shape.depths(level)[EDGES - 1], left.depths(other)[0]);
                        assert!((own - beside).abs() < 0.03, "{facing:?} {hang:?} {pos:?}: {own} {beside}");
                    }
                }
            }
        }
    }

    #[test]
    fn only_a_curtain_in_the_open_air_sways() {
        for outside in [false, true] {
            let mut scene = Scene::new([2, 2], Facing::North, Hang::Center);
            scene.outside = outside;
            let mut most: f32 = 0.0;
            for time in 0..400 {
                for shape in scene.frame(f64::from(time), &[]).values() {
                    let depths = shape.depths.iter().flatten().fold(0.0, |a: f32, b| a.max(b.abs()));
                    // Empieza poco a poco.
                    assert!(time > 2 || depths < 0.7, "{time}: {depths}");
                    most = most.max(depths);
                }
            }
            assert!(if outside { most > 2.5 } else { most == 0.0 }, "{most}");
        }
    }

    #[test]
    fn it_notices_when_the_curtain_grows() {
        let mut scene = Scene::new([2, 1], Facing::North, Hang::Center);
        assert_eq!(scene.frame(0.0, &[])[&[0, 0, 0]].left, 1);
        let bigger = Scene::new([3, 1], Facing::North, Hang::Center);
        for (pos, piece) in &bigger.cells {
            let old = scene.cells.insert(*pos, *piece);
            if old != Some(*piece) {
                scene.stage.change(*pos, 1.0, old, Some(*piece));
            }
        }
        let shapes = scene.frame(1.0, &[]);
        assert_eq!((shapes[&[0, 0, 0]].left, shapes[&[2, 0, 0]].right), (2, 2));
        assert_eq!(scene.stage.wholes.len(), 1);
    }
}
