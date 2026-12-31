//! Cómo se aparta la tela para dejar pasar a un jugador, a un animal o a una flecha, sin el juego
//! detrás.
//!
//! Quien llega a una cortina cerrada la abre por donde va a cruzarla: la tela se corre por la barra
//! hacia los dos lados, lo justo para el cuerpo, y se va un poco con él. Pegado a un extremo no cabe a los
//! dos lados, y se recoge entera hacia dentro. Si anda a lo largo de ella, el hueco es siempre el mismo y
//! va con él. Al irse, se cierra y se queda un momento balanceándose. Es solo lo que se ve: la cortina no
//! frena a nadie.

use crate::cloth;
use crate::curtain::{Curtain, Facing, Hang, Pos};
use std::collections::BTreeMap;
use std::f32::consts::TAU;

/// Lo que le falta a un cuerpo para llegar al plano de la barra, en píxeles, cuando empieza a apartar
/// la tela. Cuando llega, ya la tiene apartada del todo.
const GRAZE: f32 = 6.4;

/// Lo que se aparta, a lo ancho, del punto por el que la abrió antes de llevárselo consigo, por cada
/// píxel que necesita a cada lado.
const DRAG: f32 = 0.5;

/// Lo lejos que puede estar ese punto de quien todavía va hacia él, en píxeles.
const AHEAD: f64 = 10.0;

/// Si vuelve, el hueco que dejó cerrándose sigue siendo el suyo a menos de esta distancia, por cada píxel
/// que necesita a cada lado, y a cualquiera si aún está más abierto que esto. En estos segundos ha
/// recorrido casi dos tercios de lo que le falta para volver a estar donde él.
const NEARBY: f32 = 2.0;
const SEEN: f32 = 0.06;
const CATCH: f32 = 0.05;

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
    /// El punto por el que la abre si hay tela de sobra a los dos lados, a lo ancho.
    split: f64,
    /// Dónde está el hueco a lo ancho, que es donde él mientras no lo deje, y a qué altura tiene los pies.
    at: f64,
    feet: f64,
    body: Body,
    rider: Option<(f64, Body)>,
    /// Lo abierto que está el hueco, de 0 a 1, y lo que la tela se ha ido hacia atrás.
    open: Spring,
    push: Spring,
    /// Si sigue ahí, y si estaba en el fotograma anterior.
    held: bool,
    before: bool,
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
        let part = (y / self.tall().max(0.1)).clamp(0.0, 1.0);
        let wide = sides
            .windows(2)
            .find(|pair| part <= pair[1].0)
            .map(|pair| pair[0].1 + (pair[1].1 - pair[0].1) * (part - pair[0].0) / (pair[1].0 - pair[0].0));
        wide.unwrap_or(1.0) * self.fade(y) * self.widest()
    }

    /// Lo que se nota a la altura `y` sobre los pies: todo a lo alto del cuerpo, y cada vez menos por
    /// debajo y por encima.
    fn fade(&self, y: f32) -> f32 {
        (y / 10.0).min((self.tall() - y) / 12.0).min(0.0).exp()
    }

    /// Lo que empuja la tela al pasar, comparado con una persona.
    fn weight(&self) -> f32 {
        (self.size[0] * self.size[1] / (0.6 * 1.8)).sqrt().clamp(0.3, 1.3)
    }
}

impl Walker {
    /// Lo que necesita a cada lado de su centro por donde es más ancho, con quien lleve encima.
    fn widest(&self) -> f32 {
        self.rider.map_or(0.0, |(_, body)| body.widest()).max(self.body.widest())
    }
}

/// La tela que cabe, bien apretada, donde queda este sitio.
fn fits(room: f64) -> f64 {
    room.max(0.0) / f64::from(1.0 - SQUEEZE)
}

/// De 0 a 1, arrancando y frenando con suavidad.
pub fn smooth(n: f32) -> f32 {
    let n = n.clamp(0.0, 1.0);
    n * n * (3.0 - 2.0 * n)
}

impl Contact {
    /// Lo que necesita a cada lado de su centro por donde es más ancho, con quien lleve encima.
    fn widest(&self) -> f32 {
        self.rider.map_or(0.0, |(_, body)| body.widest()).max(self.body.widest())
    }

    /// Si toca una fila de tela.
    fn touches(&self, row: &Row) -> bool {
        let widest = f64::from(self.widest());
        self.plane == row.plane && (row.ends[0] - widest..=row.ends[1] + widest).contains(&self.at)
    }

    /// Si está en el mismo plano que `other` y a su altura.
    fn is_beside(&self, other: &Contact) -> bool {
        let top = |one: &Contact| {
            let tops = std::iter::once((one.feet, one.body)).chain(one.rider);
            tops.map(|(feet, body)| feet + f64::from(body.tall())).fold(f64::MIN, f64::max)
        };
        self.plane == other.plane && self.feet < top(other) && other.feet < top(self)
    }

    /// Lo que ocupa a lo ancho en una fila de `wide` píxeles con la parte `open` de su hueco abierta.
    fn span(&self, open: f32, wide: f64) -> [f64; 2] {
        // En una estrecha no hay sitio para apartar tanta.
        let widest = f64::from(self.widest()).min(f64::from(SQUEEZE) / 2.0 * wide);
        let half = f64::from(open.clamp(0.0, 1.0)) * widest;
        [self.at - half, self.at + half]
    }

    fn is_over(&self) -> bool {
        !self.held && self.open.is_still(0.004) && self.push.is_still(0.05)
    }

    /// En `time` segundos se ha movido `moved` píxeles a lo ancho, hasta `at`. El hueco va con él.
    fn follow(&mut self, at: f64, moved: f64, time: f32) {
        let part = f64::from(1.0 - (-time / CATCH).exp());
        self.at += moved + (at - moved - self.at) * part;
        let stray = self.at - self.split;
        let drag = f64::from(DRAG * self.widest());
        // Quien va hacia el punto por el que la abrió todavía no se lo lleva.
        let over = stray.abs() - if stray * moved < 0.0 { drag.max(AHEAD) } else { drag };
        if over > 0.0 {
            let by = over.min(moved.abs()).max(over * part);
            self.split += by.copysign(stray);
        }
    }

    /// Entre dos que apartan la misma tela solo queda la que cabe. Muy juntos no cabe ninguna, y pasan por
    /// el mismo hueco: el que acaba de llegar, por el que ya estaba abierto.
    fn share(&mut self, other: &mut Contact) {
        let (near, far) = if self.at <= other.at { (self, other) } else { (other, self) };
        let most = fits(far.at - near.at - f64::from(near.widest() + far.widest()));
        let between = far.split - near.split;
        let by = between - between.clamp(0.0, most);
        let part = f64::from(far.open.at / (near.open.at + far.open.at));
        near.split += by * part;
        far.split -= by * (1.0 - part);
    }

    fn advance(&mut self, open: f32, push: f32, time: f32) {
        // Se aparta en cuanto la tocan y vuelve a caer despacio.
        self.open.pull(open, if open >= self.open.at { 70.0 } else { 9.0 }, 1.0, time);
        self.open.at = self.open.at.clamp(0.0, 1.0);
        let (rate, damping) = if self.held { (2.0 * TAU, 0.5) } else { (TAU, 0.13) };
        self.push.pull(push, rate, damping, time);
    }
}

/// Cómo abre alguien una fila de tela.
#[derive(Clone, Copy, Debug)]
pub struct Parting {
    contact: Contact,
    /// El punto por el que la abre, con la medida de [`cloth::along`]. La tela se reparte a sus lados.
    pub split: f64,
    /// Hasta dónde se nota a cada lado de ese punto.
    pub reach: f32,
}

impl Parting {
    fn new(contact: Contact, split: f64) -> Self {
        let (widest, aside) = (contact.widest(), (contact.at - split) as f32);
        let reach = ((1.5 * widest).max(widest + aside.abs()) / SQUEEZE).max(REACH);
        Self { contact, split, reach }
    }

    /// Lo que se ha apartado de ese punto quien la abre.
    fn aside(&self) -> f32 {
        (self.contact.at - self.split) as f32
    }

    /// Lo más que da `measure` a la altura `height`, entre él y quien lleve encima.
    fn most(&self, height: f64, measure: impl Fn(&Body, f32) -> f32) -> f32 {
        let bodies = std::iter::once((self.contact.feet, self.contact.body)).chain(self.contact.rider);
        bodies.map(|(feet, body)| measure(&body, (height - feet) as f32)).fold(0.0, f32::max)
    }

    /// Lo que se nota a la altura `height`, de 0 a 1.
    pub fn shown(&self, height: f64) -> f32 {
        self.contact.open.at * self.most(height, Body::fade)
    }

    /// Lo que se corre la tela a la altura `height` hacia x = 0 y hacia x = 16. Negativo es lo que aún puede
    /// acercársele la de ese lado sin tocarlo.
    pub fn shifts(&self, height: f64) -> [f32; 2] {
        let room = self.contact.open.at * self.most(height, Body::room);
        let aside = self.shown(height) * self.aside();
        [room - aside, room + aside]
    }

    /// Lo que se va hacia atrás en el hueco la tela que cuelga `below` por debajo de la barra, que está a la
    /// altura `bar`.
    pub fn push(&self, below: f32, bar: f64) -> f32 {
        // La barra no se mueve, y lo que hay entre ella y el cuerpo va detrás de él.
        let body = (bar - self.contact.feet) as f32 - 0.6 * self.contact.body.tall();
        self.contact.push.at * (below / (body + 10.0).max(24.0)).clamp(0.0, 1.0)
    }

    /// La parte de eso que se nota a `away` píxeles del hueco, a lo ancho.
    pub fn near(&self, away: f32) -> f32 {
        let near = (1.0 - away.abs() / self.reach).max(0.0);
        near * near
    }
}

/// Cómo abren entre todos una fila de tela, de los que la tocan. Entre uno y un extremo, o entre dos, solo
/// queda la tela que cabe: pegado a un extremo no cabe ninguna, y se va toda hacia el otro lado.
pub fn partings(contacts: &[Contact], row: &Row) -> Vec<Parting> {
    let [low, high] = row.ends;
    let found: Vec<&Contact> = contacts.iter().filter(|contact| contact.touches(row)).collect();
    let split = |contact: &Contact| {
        // Los demás cuentan según lo abierto que tengan ya su hueco.
        let others = found.iter().filter(|other| !std::ptr::eq(**other, contact) && other.is_beside(contact));
        let mut spans: Vec<_> = others.map(|other| other.span(other.open.at, high - low)).collect();
        spans.push(contact.span(1.0, high - low));
        spans.sort_by(|a, b| a[0].total_cmp(&b[0]));
        // Lo que queda libre a cada lado de él.
        let (mut free, mut edge) = ([0.0; 2], low);
        for [from, to] in spans.into_iter().chain([[high, high]]) {
            free[usize::from(from > contact.at)] += (from.min(high) - edge).max(0.0);
            edge = edge.max(to);
        }
        let [from, to] = [high - fits(free[1]), low + fits(free[0])];
        // Si no cabe toda, le toca por igual a cada lado.
        let split = if from <= to { contact.split.clamp(from, to) } else { (from + to) / 2.0 };
        split.clamp(low, high)
    };
    found.iter().map(|contact| Parting::new(**contact, split(contact))).collect()
}

/// El hueco que abre alguien a una altura.
#[derive(Clone, Copy, Debug)]
pub struct Gap {
    sides: [Side; 2],
}

#[derive(Clone, Copy, Debug)]
struct Side {
    /// Dónde empieza la tela de ese lado, y lo que se corre.
    from: f32,
    shift: f32,
    reach: f32,
    /// Lo deprisa que se deja de notar al alejarse, entre 1 y 2.
    fade: f32,
}

impl Gap {
    /// El que se abre si la tela de cada lado empieza en `from`, que es el mismo sitio si no estaba ya
    /// abierta, hay `ends` píxeles de ella y se nota hasta `reach`.
    pub fn new(from: [f32; 2], shifts: [f32; 2], ends: [f32; 2], reach: f32) -> Self {
        let side = |n: usize| {
            let reach = ends[n].clamp(0.01, reach);
            let shift = shifts[n].min(SQUEEZE * reach);
            Side { from: from[n], shift, reach, fade: (SQUEEZE * reach / shift.max(0.001)).clamp(1.0, 2.0) }
        };
        Self { sides: [side(0), side(1)] }
    }

    /// El mismo, si se mide desde `start`.
    pub fn seen_from(self, start: f32) -> Self {
        Self { sides: self.sides.map(|side| Side { from: side.from - start, ..side }) }
    }

    /// Lo que más corre la tela.
    pub fn shift(&self) -> f32 {
        self.sides[0].shift.max(self.sides[1].shift)
    }

    /// Hasta dónde lleva los bordes de una pieza, que ya están en `edges`, si la fila se abre por `split`, a
    /// contar desde el derecho. `None` si a esa pieza no le llega.
    pub fn pull(&self, edges: [f32; 2], split: f32) -> Option<[f32; 2]> {
        let [right, left] = &self.sides;
        let near = split > 0.0 && right.shift > 0.0 && edges[1] > right.from - right.reach
            || split < 16.0 && left.shift > 0.0 && edges[0] < left.from + left.reach;
        near.then(|| [self.part(edges[0], split <= 0.0), self.part(edges[1], split < 16.0)])
    }

    /// Dónde queda el punto `x`, que está del lado de x = 16 si `left`. Las tiras se aprietan junto al
    /// hueco sin llegar a cruzarse, y el extremo hacia el que van no se mueve.
    pub fn part(&self, x: f32, left: bool) -> f32 {
        let side = self.sides[usize::from(left)];
        let away = if left { x - side.from } else { side.from - x };
        let near = (1.0 - away / side.reach).clamp(0.0, 1.0);
        let by = side.shift * near * (2.0 - side.fade + (side.fade - 1.0) * near);
        if left { x + by } else { x - by }
    }

    /// Dónde quedan los bordes de una tira que van de `edges[0]` a `edges[1]`. La tela se abre a `past`
    /// medias tiras de su centro, hacia x = 16: a menos de una, la tira está cambiando de lado.
    pub fn strip(&self, edges: [f32; 2], past: f32) -> [f32; 2] {
        let left = past <= 0.0;
        let mut strip = edges.map(|x| self.part(x, left));
        let given = 1.0 - past.abs();
        if given > 0.0 {
            let (near, far) = if left { (0, 1) } else { (1, 0) };
            let side = self.sides[usize::from(left)];
            let lip = side.from + if left { side.shift } else { -side.shift };
            // No se la ve cruzar: se queda sin ancho junto a las de un lado y lo recupera junto a las del
            // otro. Donde apenas hay hueco, lo tapa.
            let gone = lip + (strip[far] - lip) * given;
            let whole = strip[near] + (self.part(edges[near], !left) - strip[near]) * given;
            strip[near] = whole + (gone - whole) * smooth(self.sides[0].shift + self.sides[1].shift - 0.5);
        }
        strip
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
            (contact.before, contact.held) = (contact.held, false);
        }
        let last = std::mem::take(&mut self.last);
        let mut wanted = vec![(0.0, 0.0); self.contacts.len()];
        for walker in walkers {
            self.last.insert(walker.id, walker.feet);
            let speed = last
                .get(&walker.id)
                .map(|before| [0, 1, 2].map(|n| (walker.feet[n] - before[n]) / f64::from(time.max(1e-6))))
                .filter(|speed| speed.iter().all(|n| n.abs() < TELEPORT));
            for row in rows(walker) {
                self.meet(walker, speed, time, row, &mut wanted);
            }
        }
        for (contact, (open, push)) in self.contacts.iter_mut().zip(wanted) {
            contact.advance(open, push, time);
        }
        for n in 1..self.contacts.len() {
            let (before, [contact, ..]) = self.contacts.split_at_mut(n) else { unreachable!() };
            for other in before {
                if other.is_beside(contact) && other.open.at.min(contact.open.at) > SEEN {
                    contact.share(other);
                }
            }
        }
        self.contacts.retain(|contact| !contact.is_over());
    }

    /// Mira si `walker` toca la fila `row` y apunta en `wanted` cómo tiene que quedar la tela. `speed` es
    /// lo deprisa que ha ido estos `time` segundos; `None` si acaba de aparecer ahí.
    fn meet(
        &mut self,
        walker: &Walker,
        speed: Option<[f64; 3]>,
        time: f32,
        row: Row,
        wanted: &mut Vec<(f32, f32)>,
    ) {
        let Row { plane, ends: [low, high] } = row;
        let [at, depth, feet] = cloth::along(plane.facing, walker.feet);
        let away = (depth - plane.depth) as f32;
        let open = smooth(1.0 - (away.abs() - walker.body.half()) / GRAZE);
        // Aunque se salga por un extremo, la toca con el costado.
        let widest = f64::from(walker.widest());
        if open <= 0.0 || at < low - widest || at > high + widest {
            return;
        }
        let [across, onwards, _] = speed.map_or([0.0; 3], |speed| cloth::along(plane.facing, speed));
        let moved = across * f64::from(time);
        // Solo hay un hueco suyo por ahí: el que se lleva, aunque pase de una cortina a la de al lado, el que
        // dejó sin cerrar o el que está cerca.
        let near = (f64::from(NEARBY) * widest).max(8.0);
        let mine = |contact: &Contact| {
            let stray = (contact.split - at).abs();
            let here = contact.who == walker.id && contact.plane == plane && !contact.held;
            let order = match speed {
                Some(_) if contact.before => 0,
                Some(_) if contact.open.at > SEEN => 1,
                _ if stray < near => 2,
                _ => return None,
            };
            let beside = 2.0 * widest;
            (here && low - beside <= contact.split && contact.split <= high + beside).then_some((order, stray))
        };
        let known = self
            .contacts
            .iter()
            .enumerate()
            .filter_map(|(n, contact)| Some((n, mine(contact)?)))
            .min_by(|(_, a), (_, b)| a.0.cmp(&b.0).then(a.1.total_cmp(&b.1)))
            .map(|(n, _)| n)
            .unwrap_or_else(|| {
                // La abre por donde va a cruzarla.
                let left = f64::from(-away) / onwards;
                let ahead = if left > 0.0 && left < 1.0 { (across * left).clamp(-AHEAD, AHEAD) } else { 0.0 };
                let split = 2.0 * ((at + ahead) / 2.0).round();
                self.contacts.push(Contact {
                    who: walker.id,
                    plane,
                    split,
                    at: at - moved,
                    feet,
                    body: walker.body,
                    rider: None,
                    // Quien aparece ya dentro la tiene apartada desde el principio.
                    open: Spring { at: if speed.is_none() { open } else { 0.0 }, speed: 0.0 },
                    push: Spring::default(),
                    held: true,
                    before: false,
                });
                wanted.push((0.0, 0.0));
                self.contacts.len() - 1
            });
        let contact = &mut self.contacts[known];
        (contact.feet, contact.held) = (feet, true);
        contact.body = walker.body;
        contact.rider = walker.rider.map(|(feet, body)| (16.0 * feet, body));
        contact.follow(at, moved, time);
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

    /// Cómo abre `contact`, él solo, una fila de `width` bloques.
    fn parting(contact: &Contact, width: f64) -> Parting {
        partings(std::slice::from_ref(contact), &row(width)).pop().expect("la toca")
    }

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
            (0.0, [0.0, 16.0], [0.0, 80.0]),
            (16.0, [14.0, 0.0], [16.0, 0.0]),
        ] {
            let gap = Gap::new([split; 2], shifts, ends, REACH);
            let (low, high) = (split - ends[0], split + ends[1]);
            let points = |left: bool| {
                let (from, to) = if left { (split, high) } else { (low, split) };
                (0..=200).map(|n| gap.part(from + (to - from) * n as f32 / 200.0, left)).collect::<Vec<f32>>()
            };
            let all = [points(false), points(true)].concat();
            assert!(all.windows(2).all(|pair| pair[1] >= pair[0]), "{gap:?}");
            assert!((all[0] - low).abs() < 0.01 && (all[all.len() - 1] - high).abs() < 0.01, "{gap:?}");
        }
    }

    /// Las tiras de una fila de 80 píxeles que se abre `shift` a cada lado de `split`.
    fn strips(split: f32, shift: f32) -> Vec<[f32; 2]> {
        let gap = Gap::new([split; 2], [shift; 2], [split, 80.0 - split], REACH);
        (0..40).map(|n| 2.0 * n as f32).map(|x| gap.strip([x, x + 2.0], split - x - 1.0)).collect()
    }

    #[test]
    fn the_strips_change_sides_without_being_seen() {
        for shift in [0.0, 0.1, 0.4, 0.6, 1.0, 5.0, 9.0, 14.0] {
            let mut before = strips(30.0, shift);
            for n in 1..=200 {
                let split = 30.0 + n as f32 / 20.0;
                let strips = strips(split, shift);
                assert!(strips.iter().all(|strip| strip[0] <= strip[1] + 0.0001), "{split} {shift}: {strips:?}");
                // Van una tras otra, y solo hay un hueco: donde se abre, y tan ancho como tiene que ser.
                let gaps: Vec<f32> = strips.windows(2).map(|pair| pair[1][0] - pair[0][1]).collect();
                assert!(gaps.iter().all(|gap| *gap > -0.0001), "{split} {shift}: {gaps:?}");
                assert!(gaps.iter().filter(|gap| **gap > 0.0001).count() <= 1, "{split} {shift}: {gaps:?}");
                let gap = gaps.iter().copied().fold(0.0, f32::max);
                let wanted = 2.0 * shift;
                assert!(gap < wanted + 2.6 && (shift < 1.0 || gap > wanted - 0.1), "{split} {shift}: {gap}");
                if wanted <= 0.5 {
                    // Apenas abierta, ni eso.
                    assert!(gap <= wanted + 0.001, "{split} {shift}: {gap}");
                }
                if shift >= 1.0 {
                    let [low, high] = [split - shift, split + shift];
                    let clear = strips.iter().all(|strip| strip[1] < low + 0.001 || strip[0] > high - 0.001);
                    assert!(clear, "{split} {shift}: {strips:?}");
                }
                // Poco a poco, salvo la que cruza, que entonces no tiene ancho.
                for (old, new) in before.iter().zip(&strips) {
                    let thin = old[1] - old[0] < 0.2 && new[1] - new[0] < 0.2;
                    let moved = (new[0] - old[0]).abs().max((new[1] - old[1]).abs());
                    assert!(moved < 0.3 || thin || shift < 1.0 && moved < 3.0, "{split} {shift}: {old:?} {new:?}");
                }
                before = strips;
            }
        }
    }

    /// Pasa `seconds` segundos a `rate` fotogramas por segundo, con alguien que a cada hora está en `feet`
    /// y delante de las filas que da `rows`. Mira cada fotograma con `look`.
    fn watch(
        (rate, seconds): (i32, f64),
        body: Body,
        feet: impl Fn(f64) -> [f64; 3],
        rows: impl Fn(&Walker) -> Vec<Row>,
        mut look: impl FnMut(f64, &Touch),
    ) -> Touch {
        let mut touch = Touch::default();
        for n in 0..=(seconds * f64::from(rate)) as i32 {
            let time = f64::from(n) / f64::from(rate);
            touch.advance(&[Walker { id: 7, feet: feet(time), body, rider: None }], 1.0 / rate as f32, &rows);
            look(time, &touch);
        }
        touch
    }

    #[test]
    fn the_gap_goes_with_who_walks_along_it() {
        let arrow = Body { size: [0.5, 0.5], upright: false };
        for (rate, body, speed) in [
            (20, PERSON, 4.3),
            (60, PERSON, 4.3),
            (240, PERSON, 5.6),
            (60, CHICKEN, 1.5),
            (60, HORSE, 12.0),
            (60, arrow, 60.0),
        ] {
            // De un extremo al otro, rozándola.
            let feet = |time: f64| [speed * time - 1.0, 0.0, 0.6];
            let mut held = 0;
            let mut touch = watch((rate, 7.0 / speed), body, feet, |_| vec![row(5.0)], |time, touch| {
                assert!(touch.contacts().len() <= 1, "{body:?} a {time}: {:?}", touch.contacts());
                let Some(contact) = touch.contacts().first().filter(|contact| contact.held) else {
                    return;
                };
                held += 1;
                let at = 16.0 * feet(time)[0];
                assert!((contact.at - at).abs() < 0.001, "{body:?} a {time}: {at} {contact:?}");
                let most = f64::from(DRAG * body.widest()) + 0.01;
                assert!((contact.split - at).abs() <= most, "{body:?} a {time}: {at} {contact:?}");
                // Y cabe: por delante y por detrás hay sitio, o no queda tela. Y la que queda da para tanto.
                let Parting { split, .. } = parting(contact, 5.0);
                let [back, front] = parting(contact, 5.0).shifts(4.0).map(f64::from);
                let half = f64::from(contact.open.at * body.half());
                assert!(split <= 0.0 || split - back <= at - half, "{body:?} a {time}: {at} {contact:?}");
                assert!(split >= 80.0 || split + front >= at + half, "{body:?} a {time}: {at} {contact:?}");
                let squeezed = [split, 80.0 - split].map(|cloth| f64::from(SQUEEZE) * cloth + 0.01);
                assert!(split <= 0.0 || back <= squeezed[0], "{body:?} a {time}: {at} {split} {back}");
                assert!(split >= 80.0 || front <= squeezed[1], "{body:?} a {time}: {at} {split} {front}");
            });
            assert!(f64::from(held) > 0.9 * 80.0 / 16.0 / speed * f64::from(rate), "{body:?}: {held}");
            // Al irse, se cierra.
            (0..600).for_each(|_| touch.advance(&[], 1.0 / 60.0, |_| Vec::new()));
            assert!(touch.contacts().is_empty(), "{body:?}");
        }
    }

    #[test]
    fn there_is_only_one_gap_for_who_comes_and_goes() {
        // De un lado para otro sin salir de la tela, y entrando y saliendo de ella mientras avanza.
        let there_and_back = |time: f64| [2.5 + 1.2 * (2.0 * time).sin(), 0.0, 0.6];
        let in_and_out = |time: f64| [2.5 + 2.0 * (1.5 * time).sin(), 0.0, 0.5 + 0.95 * (7.0 * time).sin()];
        for (n, feet) in [&there_and_back as &dyn Fn(f64) -> [f64; 3], &in_and_out].into_iter().enumerate() {
            let mut left = 0;
            watch((60, 12.0), PERSON, feet, |_| vec![row(5.0)], |time, touch| {
                let open: Vec<&Contact> = touch.contacts().iter().filter(|contact| contact.open.at > SEEN).collect();
                assert!(open.len() <= 1, "{n} a {time}: {open:?}");
                left += i32::from(touch.contacts().iter().all(|contact| !contact.held));
                // Y cuando está abierta del todo, cabe.
                if let Some(contact) = open.first().filter(|contact| contact.held && contact.open.at > 0.9) {
                    let (at, parting) = (16.0 * feet(time)[0], parting(contact, 5.0));
                    let [back, front] = parting.shifts(16.0).map(f64::from);
                    let fits = parting.split - back < at - 5.5 && parting.split + front > at + 5.5;
                    assert!(fits, "{n} a {time}: {at} {contact:?}");
                }
            });
            assert_eq!(left > 0, n == 1);
        }
    }

    #[test]
    fn each_curtain_opens_while_they_touch_it() {
        // Dos cortinas seguidas en el mismo plano: con un bloque entre las dos, o pegadas.
        for curtains in [[[0.0, 32.0], [48.0, 80.0]], [[0.0, 32.0], [32.0, 80.0]]] {
            let border = (curtains[0][1] + curtains[1][0]) / 2.0;
            let rows = |walker: &Walker| {
                vec![Row { ends: curtains[usize::from(16.0 * walker.feet[0] > border)], ..row(5.0) }]
            };
            let mut seen = [0, 0];
            watch((60, 2.0), PERSON, |time| [4.3 * time - 1.0, 0.0, 0.5], rows, |time, touch| {
                let at = 16.0 * (4.3 * time - 1.0);
                for (ends, seen) in curtains.into_iter().zip(&mut seen) {
                    let opens = |one: &Parting| {
                        let cloth = [one.split - ends[0], ends[1] - one.split];
                        one.shifts(16.0).into_iter().zip(cloth).any(|(shift, cloth)| shift > 1.5 && cloth > 0.0)
                    };
                    let partings = partings(touch.contacts(), &Row { ends, ..row(5.0) });
                    let open: Vec<_> = partings.into_iter().filter(opens).collect();
                    let touches = at > ends[0] - 9.0 && at < ends[1] + 9.0;
                    assert!(open.len() <= usize::from(touches), "{curtains:?} a {time}: {at} {open:?}");
                    // La abre por su tela, y hasta donde llega el cuerpo.
                    for one in open {
                        assert!((ends[0]..=ends[1]).contains(&one.split), "{curtains:?} a {time}: {at} {one:?}");
                        *seen += 1;
                    }
                }
            });
            assert!(seen.into_iter().all(|frames| frames > 30), "{seen:?}");
        }
    }

    #[test]
    fn it_goes_aside_whole_for_who_hugs_an_end() {
        for (width, body) in [(1.0, PERSON), (2.0, PERSON), (5.0, PERSON), (1.0, CHICKEN), (3.0, HORSE)] {
            let whole = 16.0 * width;
            // De fuera a fuera, por delante de toda la tela y pasando por cada sitio como si la cruzara ahí.
            let splits: Vec<f64> = (-90..=10 * whole as i32 + 90)
                .map(|n| f64::from(n) / 10.0)
                .filter_map(|at| {
                    let mut touch = Touch::default();
                    let feet = [at / 16.0, 0.0, 0.5];
                    touch.advance(&[Walker { id: 7, feet, body, rider: None }], 0.05, |_| vec![row(width)]);
                    let split = partings(touch.contacts(), &row(width)).first()?.split;
                    // Pegado a un extremo, toda la tela está al otro lado.
                    assert!(at > f64::from(body.half()) + 0.5 || split == 0.0, "{width} {body:?}: {at} {split}");
                    assert!(at < whole - f64::from(body.half()) - 0.5 || split == whole, "{width} {body:?}: {at} {split}");
                    Some(split)
                })
                .collect();
            assert!(splits.len() > 10 * whole as usize, "{width} {body:?}: {}", splits.len());
            // Poco a poco: nunca pasa de golpe de un lado al otro.
            assert!(splits.windows(2).all(|pair| (-0.001..2.4).contains(&(pair[1] - pair[0]))), "{width} {body:?}: {splits:?}");
        }
    }

    #[test]
    fn two_who_go_together_share_the_gap() {
        let two = |apart: f64, time: f64| {
            [(7, 0.0), (8, apart)].map(|(id, by)| Walker { id, ..walker(2.5 + by / 16.0, 4.3, time) })
        };
        for (apart, together) in [(0.0, true), (8.0, true), (17.0, true), (30.0, false), (-12.0, true), (-30.0, false)] {
            let mut touch = Touch::default();
            for n in 0..=60 {
                touch.advance(&two(apart, f64::from(n - 60) / 60.0), 1.0 / 60.0, |_| vec![row(7.0)]);
            }
            let [first, second] = touch.contacts() else { panic!("{apart}: {:?}", touch.contacts()) };
            assert_eq!((first.split - second.split).abs() < 0.001, together, "{apart}: {first:?} {second:?}");
            // El hueco es para los dos.
            for (parting, at) in partings(touch.contacts(), &row(7.0)).iter().zip([40.0, 40.0 + apart]) {
                let [back, front] = parting.shifts(16.0).map(f64::from);
                assert!(parting.split - back < at - 6.0 && parting.split + front > at + 6.0, "{apart}: {parting:?}");
            }
        }
    }

    #[test]
    fn who_is_taken_elsewhere_leaves_the_gap_behind() {
        let feet = |time: f64| [if time < 1.0 { 1.0 } else { 4.0 }, 0.0, 0.5];
        let mut splits = Vec::new();
        watch((60, 1.2), PERSON, feet, |_| vec![row(5.0)], |_, touch| {
            splits.push(touch.contacts().iter().map(|contact| (contact.split, contact.held)).collect::<Vec<_>>());
        });
        assert_eq!(splits[30], [(16.0, true)]);
        assert_eq!(splits[62], [(16.0, false), (64.0, true)]);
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
        for feet in [[2.5, 0.0, 1.3], [2.5, 0.0, -0.3], [5.6, 0.0, 0.5], [-0.6, 0.0, 0.5]] {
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
        heights.into_iter().map(|y| parting(contact, 9.0).shifts(y).iter().sum()).collect()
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
            let partings = partings(touch.contacts(), &row(5.0));
            assert!(partings.iter().all(|parting| parting.shifts(0.0)[0] < 1.0));
            open.push(partings.iter().map(|parting| parting.shifts(23.0).iter().sum()).fold(0.0, f32::max));
        }
        let most = open.iter().copied().fold(0.0, f32::max);
        assert!(open[..30].iter().all(|open| *open == 0.0) && most > 7.0 && most < 14.0, "{:?}", &open[28..40]);
        assert!(open[70] < 0.2 * most && touch.contacts().is_empty(), "{:?}", &open[30..70]);
    }
}
