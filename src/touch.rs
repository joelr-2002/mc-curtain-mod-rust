//! Cómo se aparta la tela para dejar pasar a un jugador, a un animal o a una flecha, sin el juego
//! detrás.
//!
//! Quien llega a una cortina cerrada la abre por donde va a cruzarla: la tela se corre por la barra
//! hacia los dos lados, lo justo para el cuerpo, y se va un poco con él. Al irse, se cierra y se queda
//! un momento balanceándose. Es solo lo que se ve: la cortina no frena a nadie.

use crate::cloth;
use crate::curtain::{Curtain, Facing, Hang, Pos};
use std::collections::BTreeMap;
use std::f32::consts::TAU;

/// Lo que le falta a un cuerpo para llegar al plano de la barra, en píxeles, cuando empieza a apartar
/// la tela. Cuando llega, ya la tiene apartada del todo.
const GRAZE: f32 = 6.4;

/// Lo que puede salirse por un extremo de la fila sin dejar de tocarla.
const OUTSIDE: f64 = 5.0;

/// Lo que se aleja, a lo ancho, de por donde la abrió antes de abrirla por otro sitio, por cada píxel
/// que necesita a cada lado.
const STRAY: f32 = 1.55;

/// Hasta dónde se nota a cada lado del hueco: como poco esto, y si hace falta sitio para un cuerpo muy
/// ancho, más. Y cuánto se puede apretar ahí la tela.
const REACH: f32 = 24.0;
const SQUEEZE: f32 = 0.7;

/// Lo que se lleva la tela consigo una persona que la cruza andando.
const PUSH: f32 = 4.5;

/// Más rápido que esto, en bloques por segundo, no camina: lo han llevado a otro sitio.
const TELEPORT: f64 = 100.0;

/// Lo más ancho que se hace el hueco, en bloques: a un ghast no hay cortina que le deje pasar.
const WIDEST: f32 = 3.0;

/// Un cuerpo visto de frente.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Body {
    /// Su ancho y su alto, en bloques.
    pub size: [f32; 2],
    /// Si va de pie: tiene hombros y cabeza. Si no, es igual de ancho de arriba abajo.
    pub upright: bool,
}

/// Quien puede apartar la tela: un jugador, un animal, una vagoneta, un objeto que cae...
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Walker {
    pub id: u32,
    /// Dónde tiene los pies, en bloques.
    pub feet: [f64; 3],
    pub body: Body,
    /// Quien va montado encima, y a qué altura tiene los pies.
    pub rider: Option<(f64, Body)>,
}

/// El plano en el que cuelga una cortina.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Plane {
    pub facing: Facing,
    pub hang: Hang,
    /// Dónde está el centro de la barra a lo hondo, con la medida de [`cloth::along`].
    depth: f64,
}

impl Plane {
    pub fn of(piece: &Curtain, pos: Pos) -> Self {
        let depth = cloth::corner(piece.facing, pos)[1] + f64::from(cloth::axis(piece.hang));
        Self { facing: piece.facing, hang: piece.hang, depth }
    }
}

/// Algo que va hacia su sitio como un muelle.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Spring {
    at: f32,
    speed: f32,
}

impl Spring {
    /// Lo que hace en `time` segundos si su sitio es `to`. `rate` es lo tirante que está, en radianes
    /// por segundo, y `damping` lo que se frena: con 1 llega sin pasarse y con menos oscila.
    fn pull(&mut self, to: f32, rate: f32, damping: f32, time: f32) {
        let Self { at, speed } = *self;
        let (off, fade) = (at - to, (-damping * rate * time).exp());
        let drive = speed + damping * rate * off;
        if damping >= 1.0 {
            self.at = to + fade * (off + drive * time);
            self.speed = fade * (speed - rate * drive * time);
        } else {
            let swing = rate * (1.0 - damping * damping).sqrt();
            let (sin, cos) = (swing * time).sin_cos();
            self.at = to + fade * (off * cos + drive / swing * sin);
            self.speed = fade * (speed * cos - (damping * rate * speed + rate * rate * off) / swing * sin);
        }
    }

    /// Si ya no se nota que se mueva: está a menos de `by` de su reposo.
    fn is_still(self, by: f32) -> bool {
        self.at.abs() < by && self.speed.abs() < 6.0 * by
    }
}

/// Alguien en una cortina.
#[derive(Clone, Copy, Debug)]
pub struct Contact {
    who: u32,
    plane: Plane,
    /// El punto de la tela por el que se abre, a lo ancho. Va siempre entre dos tiras.
    split: f64,
    /// Dónde está a lo ancho, y a qué altura tiene los pies.
    at: f64,
    feet: f64,
    body: Body,
    rider: Option<(f64, Body)>,
    /// Lo abierto que está el hueco, de 0 a 1, y lo que la tela se ha ido hacia atrás.
    open: Spring,
    push: Spring,
    /// Si sigue ahí.
    held: bool,
}

impl Body {
    /// La mitad de su ancho, y su alto, en píxeles.
    fn half(&self) -> f32 {
        8.0 * self.size[0].min(WIDEST)
    }
    fn tall(&self) -> f32 {
        16.0 * self.size[1]
    }

    /// Hasta dónde llega a tocar la tela desde su centro, en bloques.
    pub fn reach(&self) -> f64 {
        f64::from((self.half() + GRAZE + 1.6) / 16.0)
    }

    /// Lo que necesita a cada lado de su centro por donde es más ancho.
    fn widest(&self) -> f32 {
        if self.upright { 9.0 * self.half() / 4.8 } else { self.half() + 1.5 }
    }

    /// Lo que necesita a cada lado de su centro a la altura `y` sobre los pies.
    fn room(&self, y: f32) -> f32 {
        // Los hombros y la cabeza. De los hombros para abajo, la tela cae casi a plomo.
        const PERSON: [(f32, f32); 5] = [(0.0, 0.89), (0.6, 1.0), (0.82, 1.0), (0.9, 0.72), (1.0, 0.61)];
        const LUMP: [(f32, f32); 3] = [(0.0, 0.95), (0.7, 1.0), (1.0, 0.8)];
        let sides: &[(f32, f32)] = if self.upright { &PERSON } else { &LUMP };
        let part = y / self.tall().max(0.1);
        let (first, last) = (sides[0].1, sides[sides.len() - 1].1);
        let wide = if part <= 0.0 {
            first * (y / 10.0).exp()
        } else {
            sides
                .windows(2)
                .find(|pair| part <= pair[1].0)
                .map(|pair| pair[0].1 + (pair[1].1 - pair[0].1) * (part - pair[0].0) / (pair[1].0 - pair[0].0))
                .unwrap_or_else(|| last * ((self.tall() - y) / 12.0).exp())
        };
        wide * self.widest()
    }

    /// Lo que empuja la tela al pasar, comparado con una persona.
    fn weight(&self) -> f32 {
        (self.size[0] * self.size[1] / (0.6 * 1.8)).sqrt().clamp(0.3, 1.3)
    }
}

/// De 0 a 1, arrancando y frenando con suavidad.
pub fn smooth(n: f32) -> f32 {
    let n = n.clamp(0.0, 1.0);
    n * n * (3.0 - 2.0 * n)
}

impl Contact {
    pub fn plane(&self) -> Plane {
        self.plane
    }

    /// El punto por el que se abre, con la medida de [`cloth::along`].
    pub fn split(&self) -> f64 {
        self.split
    }

    /// Hasta dónde se nota a cada lado del punto por el que se abre.
    pub fn reach(&self) -> f32 {
        let rider = self.rider.map_or(0.0, |(_, body)| body.widest());
        (1.5 / SQUEEZE * self.body.widest().max(rider)).max(REACH)
    }

    /// Lo que se corre la tela a la altura `height` hacia x = 0 y hacia x = 16.
    pub fn shifts(&self, height: f64) -> [f32; 2] {
        let rider = self.rider.map_or(0.0, |(feet, body)| body.room((height - feet) as f32));
        let room = self.body.room((height - self.feet) as f32).max(rider);
        let aside = (self.at - self.split) as f32;
        [room - aside, room + aside].map(|shift| (self.open.at * shift).max(0.0))
    }

    /// Lo que se va hacia atrás la tela que está a `away` píxeles del hueco, a lo ancho, y cuelga `below`
    /// por debajo de la barra, que está a la altura `bar`.
    pub fn push(&self, away: f32, below: f32, bar: f64) -> f32 {
        let near = (1.0 - away.abs() / self.reach()).max(0.0);
        // La barra no se mueve, y lo que hay entre ella y el cuerpo va detrás de él.
        let body = (bar - self.feet) as f32 - 0.6 * self.body.tall();
        self.push.at * near * near * (below / (body + 10.0).max(24.0)).clamp(0.0, 1.0)
    }

    fn is_over(&self) -> bool {
        !self.held && self.open.is_still(0.004) && self.push.is_still(0.05)
    }

    fn advance(&mut self, open: f32, push: f32, time: f32) {
        // Se aparta en cuanto la tocan y vuelve a caer despacio.
        self.open.pull(open, if open >= self.open.at { 70.0 } else { 9.0 }, 1.0, time);
        self.open.at = self.open.at.clamp(0.0, 1.0);
        let (rate, damping) = if self.held { (2.0 * TAU, 0.5) } else { (TAU, 0.13) };
        self.push.pull(push, rate, damping, time);
    }
}

/// El hueco que hay en una pieza a una altura.
#[derive(Clone, Copy, Debug)]
pub struct Gap {
    split: f32,
    sides: [Side; 2],
}

#[derive(Clone, Copy, Debug)]
struct Side {
    shift: f32,
    reach: f32,
    /// Lo deprisa que se deja de notar al alejarse, entre 1 y 2.
    fade: f32,
}

impl Gap {
    /// El que se abre en `split` si a cada lado hay `ends` píxeles de tela y se nota hasta `reach`.
    pub fn new(split: f32, shifts: [f32; 2], ends: [f32; 2], reach: f32) -> Self {
        let side = |n: usize| {
            let reach = ends[n].clamp(0.01, reach);
            let shift = shifts[n].min(SQUEEZE * reach);
            Side { shift, reach, fade: (SQUEEZE * reach / shift.max(0.001)).clamp(1.0, 2.0) }
        };
        Self { split, sides: [side(0), side(1)] }
    }

    /// Dónde queda el punto `x`, que está del lado de x = 16 si `left`. Las tiras se aprietan junto al
    /// hueco sin llegar a cruzarse, y las del extremo de la fila no se mueven.
    pub fn part(&self, x: f32, left: bool) -> f32 {
        let side = self.sides[usize::from(left)];
        let away = if left { x - self.split } else { self.split - x };
        let near = (1.0 - away / side.reach).clamp(0.0, 1.0);
        let by = side.shift * near * (2.0 - side.fade + (side.fade - 1.0) * near);
        if left { x + by } else { x - by }
    }
}

/// Una fila de cortina al alcance de alguien: su plano y dónde empieza y acaba a lo ancho.
#[derive(Clone, Copy, Debug)]
pub struct Row {
    pub plane: Plane,
    pub ends: [f64; 2],
}

/// Quienes están tocando las cortinas.
#[derive(Debug, Default)]
pub struct Touch {
    /// Dónde estaba cada uno en el fotograma anterior.
    last: BTreeMap<u32, [f64; 3]>,
    contacts: Vec<Contact>,
}

impl Touch {
    pub fn contacts(&self) -> &[Contact] {
        &self.contacts
    }

    /// Pasa `time` segundos. `rows` da las filas que cada jugador tiene cerca.
    pub fn advance(&mut self, walkers: &[Walker], time: f32, rows: impl Fn(&Walker) -> Vec<Row>) {
        for contact in &mut self.contacts {
            contact.held = false;
        }
        let last = std::mem::take(&mut self.last);
        let mut wanted = vec![(0.0, 0.0); self.contacts.len()];
        for walker in walkers {
            self.last.insert(walker.id, walker.feet);
            let before = last.get(&walker.id);
            let speed = before
                .filter(|_| time > 0.0)
                .map(|before| [0, 1, 2].map(|n| (walker.feet[n] - before[n]) / f64::from(time)))
                .filter(|speed| speed.iter().all(|n| n.abs() < TELEPORT));
            for row in rows(walker) {
                self.meet(walker, speed, before.is_none(), row, &mut wanted);
            }
        }
        for (contact, (open, push)) in self.contacts.iter_mut().zip(wanted) {
            contact.advance(open, push, time);
        }
        self.contacts.retain(|contact| !contact.is_over());
    }

    /// Mira si `walker` toca la fila `row` y apunta en `wanted` cómo tiene que quedar la tela.
    fn meet(
        &mut self,
        walker: &Walker,
        speed: Option<[f64; 3]>,
        new: bool,
        row: Row,
        wanted: &mut Vec<(f32, f32)>,
    ) {
        let Row { plane, ends: [low, high] } = row;
        let [at, depth, feet] = cloth::along(plane.facing, walker.feet);
        let away = (depth - plane.depth) as f32;
        let open = smooth(1.0 - (away.abs() - walker.body.half()) / GRAZE);
        if open <= 0.0 || at < low - OUTSIDE || at > high + OUTSIDE {
            return;
        }
        let [across, onwards, _] = speed.map_or([0.0; 3], |speed| cloth::along(plane.facing, speed));
        let mine = |contact: &Contact| contact.who == walker.id && contact.plane == plane;
        // Si vuelve antes de que se cierre el hueco por el que pasó, sigue siendo el mismo.
        let known = self
            .contacts
            .iter()
            .enumerate()
            .filter(|(_, contact)| mine(contact) && !contact.held)
            .map(|(n, contact)| (n, (contact.split - at).abs()))
            .filter(|(_, stray)| *stray < f64::from((STRAY * walker.body.widest()).max(4.0)))
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(n, _)| n)
            .unwrap_or_else(|| {
                // La abre por donde va a cruzarla.
                let time = f64::from(-away) / onwards;
                let ahead = if time > 0.0 && time < 1.0 { (across * time).clamp(-10.0, 10.0) } else { 0.0 };
                let split = (2.0 * ((at + ahead) / 2.0).round()).clamp(low + 2.0, high - 2.0);
                self.contacts.push(Contact {
                    who: walker.id,
                    plane,
                    split,
                    at,
                    feet,
                    body: walker.body,
                    rider: None,
                    // Quien aparece ya dentro la tiene apartada desde el principio.
                    open: Spring { at: if new { open } else { 0.0 }, speed: 0.0 },
                    push: Spring::default(),
                    held: true,
                });
                wanted.push((0.0, 0.0));
                self.contacts.len() - 1
            });
        let contact = &mut self.contacts[known];
        (contact.at, contact.feet, contact.held) = (at, feet, true);
        contact.body = walker.body;
        contact.rider = walker.rider.map(|(feet, body)| (16.0 * feet, body));
        // Andando, se la lleva por delante.
        wanted[known] = (open, PUSH * walker.body.weight() * open * (onwards as f32 / 40.0).clamp(-1.0, 1.0));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Una fila de `width` bloques que mira al norte, con la barra en medio del bloque z = 0.
    fn row(width: f64) -> Row {
        Row { plane: Plane { facing: Facing::North, hang: Hang::Center, depth: 8.0 }, ends: [0.0, 16.0 * width] }
    }

    const PERSON: Body = Body { size: [0.6, 1.8], upright: true };
    const CHICKEN: Body = Body { size: [0.4, 0.7], upright: false };
    const HORSE: Body = Body { size: [1.4, 1.6], upright: false };

    /// Alguien que pasa por x = `at` a los `time` segundos andando a `speed` bloques por segundo.
    fn walker(at: f64, speed: f64, time: f64) -> Walker {
        Walker { id: 7, feet: [at, 0.0, 0.5 + speed * time], body: PERSON, rider: None }
    }

    /// Lo que pasa desde medio segundo antes de cruzar, a `rate` fotogramas por segundo: en cada uno, la
    /// hora, lo abierto que está el hueco y lo que se va la tela.
    fn cross(rate: i32, until: f64) -> Vec<(f64, f32, f32)> {
        let mut touch = Touch::default();
        (0..)
            .map(|n| f64::from(n) / f64::from(rate) - 0.5)
            .take_while(|time| *time <= until)
            .map(|time| {
                touch.advance(&[walker(2.5, 4.3, time)], 1.0 / rate as f32, |_| vec![row(5.0)]);
                assert!(touch.contacts().len() <= 1);
                let contact = touch.contacts().first();
                (time, contact.map_or(0.0, |contact| contact.open.at), contact.map_or(0.0, |contact| contact.push.at))
            })
            .collect()
    }

    fn at(seen: &[(f64, f32, f32)], time: f64) -> (f32, f32) {
        let near = seen.iter().min_by(|a, b| (a.0 - time).abs().total_cmp(&(b.0 - time).abs())).unwrap();
        (near.1, near.2)
    }

    #[test]
    fn it_opens_for_who_crosses_and_falls_back() {
        let seen = cross(60, 8.0);
        assert_eq!(at(&seen, -0.4).0, 0.0);
        assert!(at(&seen, 0.0).0 > 0.95, "{:?}", at(&seen, 0.0));
        assert!(at(&seen, 0.35).0 > 0.3 && at(&seen, 0.9).0 < 0.06, "{:?}", (at(&seen, 0.35), at(&seen, 0.9)));
        // Se la lleva hacia delante y luego se balancea, cada vez menos, hasta quedarse quieta.
        assert!(at(&seen, 0.1).1 > 2.0);
        let swings: Vec<f32> = seen
            .windows(3)
            .filter(|w| w[1].0 > 0.2 && w[1].2.abs() > 0.3 && (w[1].2 - w[0].2) * (w[2].2 - w[1].2) < 0.0)
            .map(|w| w[1].2)
            .collect();
        assert!((3..=8).contains(&swings.len()), "{swings:?}");
        assert!(swings.windows(2).all(|pair| pair[0] * pair[1] < 0.0 && pair[1].abs() < pair[0].abs()), "{swings:?}");
        assert_eq!(at(&seen, 8.0), (0.0, 0.0));
    }

    #[test]
    fn it_looks_the_same_at_any_frame_rate() {
        let (slow, fast) = (cross(30, 3.0), cross(240, 3.0));
        for n in 0..14 {
            let time = 0.4 + 0.2 * f64::from(n);
            let (a, b) = (at(&slow, time), at(&fast, time));
            assert!((a.0 - b.0).abs() < 0.08 && (a.1 - b.1).abs() < 0.7, "{time}: {a:?} {b:?}");
        }
    }

    #[test]
    fn the_strips_never_cross() {
        for (split, shifts, ends) in [
            (8.0, [9.0, 9.0], [8.0, 8.0]),
            (2.0, [9.0, 9.0], [2.0, 14.0]),
            (40.0, [15.0, 3.0], [40.0, 40.0]),
            (40.0, [0.0, 23.0], [40.0, 40.0]),
        ] {
            let gap = Gap::new(split, shifts, ends, REACH);
            let (low, high) = (split - ends[0], split + ends[1]);
            let points = |left: bool| {
                let (from, to) = if left { (split, high) } else { (low, split) };
                (0..=200).map(|n| gap.part(from + (to - from) * n as f32 / 200.0, left)).collect::<Vec<f32>>()
            };
            let all = [points(false), points(true)].concat();
            assert!(all.windows(2).all(|pair| pair[1] >= pair[0]), "{gap:?}");
            assert!((all[0] - low).abs() < 0.001 && (all[all.len() - 1] - high).abs() < 0.001, "{gap:?}");
        }
    }

    #[test]
    fn walking_along_it_opens_it_further_on() {
        let mut touch = Touch::default();
        let mut most = 0;
        for n in 0..=300 {
            // A lo largo de la cortina, rozándola.
            let mut walker = walker(0.5 + 4.3 * f64::from(n) / 300.0, 0.0, 0.0);
            walker.feet[2] = 0.7;
            touch.advance(&[walker], 1.0 / 60.0, |_| vec![row(5.0)]);
            let held: Vec<&Contact> = touch.contacts().iter().filter(|contact| contact.held).collect();
            assert_eq!(held.len(), 1);
            assert!((held[0].split - 16.0 * walker.feet[0]).abs() < 14.0 && held[0].split % 2.0 == 0.0);
            most = most.max(touch.contacts().len());
        }
        assert!((2..=5).contains(&most), "{most}");
    }

    #[test]
    fn it_opens_where_a_diagonal_crosses() {
        let mut touch = Touch::default();
        let feet = |time: f64| [2.5 + 2.0 * time, 0.0, 0.5 + 3.0 * time];
        for n in 0..=30 {
            let walker = Walker { feet: feet(f64::from(n) / 60.0 - 0.5), ..walker(0.0, 0.0, 0.0) };
            touch.advance(&[walker], 1.0 / 60.0, |_| vec![row(5.0)]);
        }
        assert_eq!(touch.contacts().len(), 1);
        assert!((touch.contacts()[0].split - 40.0).abs() <= 3.0, "{:?}", touch.contacts()[0]);
    }

    #[test]
    fn who_is_far_or_beside_it_does_not_touch_it() {
        for feet in [[2.5, 0.0, 1.3], [2.5, 0.0, -0.3], [5.5, 0.0, 0.5], [-0.5, 0.0, 0.5]] {
            let mut touch = Touch::default();
            for _ in 0..3 {
                touch.advance(&[Walker { feet, ..walker(0.0, 0.0, 0.0) }], 0.05, |_| vec![row(5.0)]);
            }
            assert!(touch.contacts().is_empty(), "{feet:?}");
        }
    }

    /// Lo que se abre a cada altura, en píxeles, para `walker` parado en medio de la tela.
    fn opened(walker: Walker, heights: impl IntoIterator<Item = f64>) -> Vec<f32> {
        let mut touch = Touch::default();
        (0..30).for_each(|_| touch.advance(&[walker], 0.05, |_| vec![row(9.0)]));
        let [contact] = touch.contacts() else { panic!("{:?}", touch.contacts()) };
        heights.into_iter().map(|y| contact.shifts(y).iter().sum()).collect()
    }

    #[test]
    fn each_body_gets_the_room_it_needs() {
        let alone = |body| Walker { body, ..walker(4.5, 0.0, 0.0) };
        // La gallina solo la abre por abajo, y menos que una persona; el caballo, bastante más.
        let [chicken, person, horse] = [CHICKEN, PERSON, HORSE].map(|body| opened(alone(body), [4.0, 16.0, 34.0]));
        assert!(chicken[0] > 6.4 && chicken[0] < 12.0 && chicken[2] < 1.5, "{chicken:?}");
        assert!(person.iter().zip(&chicken).all(|(person, chicken)| person > chicken), "{person:?}");
        assert!(horse[1] > 22.4 && horse[1] < 30.0 && horse[2] < 0.5 * horse[1], "{horse:?}");
        // Y con alguien montado, también por arriba.
        let ridden = opened(Walker { rider: Some((0.9, PERSON)), ..alone(HORSE) }, [4.0, 16.0, 34.0]);
        assert_eq!(ridden[..2], horse[..2]);
        assert!(ridden[2] > 16.0, "{ridden:?}");
    }

    #[test]
    fn it_opens_before_they_reach_it() {
        for body in [CHICKEN, PERSON, HORSE] {
            let touches = |away: f64| {
                let mut touch = Touch::default();
                let feet = [2.5, 0.0, 0.5 + f64::from(body.size[0]) / 2.0 + away];
                touch.advance(&[Walker { feet, body, ..walker(0.0, 0.0, 0.0) }], 0.05, |_| vec![row(5.0)]);
                touch.contacts().first().map(|contact| contact.open.at)
            };
            assert_eq!((touches(0.0), touches(0.45)), (Some(1.0), None), "{body:?}");
        }
    }

    #[test]
    fn it_closes_behind_a_passing_arrow() {
        let mut touch = Touch::default();
        let mut open = Vec::new();
        for n in -30..240 {
            let feet = [2.5, 1.2, 0.5 + f64::from(n)];
            let arrow = Body { size: [0.5, 0.5], upright: false };
            touch.advance(&[Walker { feet, body: arrow, ..walker(0.0, 0.0, 0.0) }], 1.0 / 60.0, |_| vec![row(5.0)]);
            // Solo se abre a su altura.
            assert!(touch.contacts().iter().all(|contact| contact.shifts(0.0)[0] < 1.0));
            open.push(touch.contacts().iter().map(|contact| contact.shifts(23.0).iter().sum()).fold(0.0, f32::max));
        }
        let most = open.iter().copied().fold(0.0, f32::max);
        assert!(open[..30].iter().all(|open| *open == 0.0) && most > 7.0 && most < 14.0, "{:?}", &open[28..40]);
        assert!(open[70] < 0.2 * most && touch.contacts().is_empty(), "{:?}", &open[30..70]);
    }
}
