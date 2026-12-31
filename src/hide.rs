//! Detrás de una cortina cerrada no te ven los monstruos.
//!
//! Para el juego la tela no tapa la vista, porque se puede cruzar. Aquí se mira si alguna pieza cerrada corta
//! la línea que va de los ojos del monstruo a los del jugador. Si la corta, no puede ir a por él; y si ya lo
//! perseguía, aún recuerda un momento dónde estaba, como cuando lo pierde de vista detrás de una pared.

use crate::cloth;
use crate::curtain::{Curtain, Pos};
use crate::lock;
use mod_api::{EntityRef, EntityTypeKey, Host, LivingRef, MobRef, ServerHost};
use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

/// Los ticks que un monstruo recuerda a quien ha dejado de ver: los mismos que detrás de una pared.
const MEMORY: u64 = 60;

/// Los que recuerda a quien le ha pegado, aunque no lo vea.
const GRUDGE: u64 = 300;

/// Los bloques que se siguen de una mirada. Ningún monstruo ve tan lejos.
const FAR: usize = 256;

/// Los jugadores, con las cortinas cerradas de su nivel.
pub type Players = Vec<(EntityRef, Arc<Sheets>)>;

/// Las piezas cerradas que hay cerca de los jugadores de un nivel: hacia qué eje da la tela de cada una, y
/// en qué punto de él cuelga.
#[derive(Debug, Default)]
pub struct Sheets(BTreeMap<Pos, (usize, f64)>);

impl Sheets {
    pub fn new(closed: impl Iterator<Item = (Pos, Curtain)>) -> Self {
        let sheet = |(pos, piece): (Pos, Curtain)| {
            let normal = piece.facing.normal();
            let axis = if normal[0] == 0 { 2 } else { 0 };
            // La profundidad se mide desde el frente de la pieza.
            let deep = f64::from(cloth::axis(piece.hang)) / 16.0;
            let at = if normal[axis] > 0 { 1.0 - deep } else { deep };
            (pos, (axis, f64::from(pos[axis]) + at))
        };
        Self(closed.map(sheet).collect())
    }

    /// Si alguna corta el camino de `from` a `to`.
    fn cut(&self, from: [f64; 3], to: [f64; 3]) -> bool {
        if self.0.is_empty() {
            return false;
        }
        let way: [f64; 3] = std::array::from_fn(|n| to[n] - from[n]);
        let mut cell = from.map(|n| n.floor() as i32);
        // En qué parte del camino se pasa al bloque siguiente, por cada eje.
        let mut next: [f64; 3] = std::array::from_fn(|n| {
            let edge = f64::from(cell[n]) + if way[n] > 0.0 { 1.0 } else { 0.0 };
            if way[n] == 0.0 { f64::INFINITY } else { (edge - from[n]) / way[n] }
        });
        for _ in 0..FAR {
            if let Some(&(axis, at)) = self.0.get(&cell) {
                let part = (at - from[axis]) / way[axis];
                let falls = |n: usize| n == axis || (from[n] + way[n] * part).floor() as i32 == cell[n];
                if (0.0..=1.0).contains(&part) && (0..3).all(falls) {
                    return true;
                }
            }
            let n = (0..3).min_by(|a, b| next[*a].total_cmp(&next[*b])).unwrap_or(0);
            if next[n].is_nan() || next[n] > 1.0 {
                break;
            }
            cell[n] += way[n].signum() as i32;
            next[n] += way[n].abs().recip();
        }
        false
    }
}

/// Qué monstruos van a por qué jugadores.
#[derive(Debug, Default)]
pub struct Hide {
    tick: u64,
    players: Players,
    /// Los que van a por alguno o acaban de verlo, por su número.
    hunts: BTreeMap<u32, Hunt>,
}

#[derive(Clone, Copy, Debug)]
struct Hunt {
    /// El monstruo, y si elige a por quién va con el cerebro. No se sabe hasta que va a por alguien.
    mob: Option<(MobRef, bool)>,
    /// El número del jugador.
    prey: u32,
    /// El tick en el que lo olvida, si no lo vuelve a ver.
    until: u64,
}

impl Hide {
    /// Las cortinas que hay cerca de `prey`; `None` si no es un jugador.
    fn sheets(&self, prey: u32) -> Option<Arc<Sheets>> {
        self.players.iter().find(|(player, _)| player.id() == prey).map(|(_, sheets)| sheets.clone())
    }

    /// El monstruo `mob` sabe dónde está `prey`, y lo recuerda durante `ticks`.
    fn notice(&mut self, mob: u32, prey: u32, ticks: u64) {
        let until = self.tick + ticks;
        let hunt = self.hunts.entry(mob).or_insert(Hunt { mob: None, prey, until });
        hunt.until = if hunt.prey == prey { hunt.until.max(until) } else { until };
        hunt.prey = prey;
    }

    /// Si el monstruo `mob` aún recuerda dónde está `prey`.
    fn recalls(&self, mob: u32, prey: u32) -> bool {
        self.hunts.get(&mob).is_some_and(|hunt| hunt.prey == prey && self.tick < hunt.until)
    }

    /// `prey` le ha hecho daño a `mob`: aunque esté detrás de una cortina, ya sabe por dónde le vino.
    pub fn hit(&mut self, mob: u32, prey: u32) {
        if self.sheets(prey).is_some() {
            self.notice(mob, prey, GRUDGE);
        }
    }
}

/// Si una cortina cerrada le tapa `prey` a `mob`. A `blind`, que no ve, no lo engaña ninguna.
fn is_hidden(host: &dyn Host, sheets: &Sheets, mob: EntityRef, prey: EntityRef, blind: Option<EntityTypeKey>) -> bool {
    !sheets.0.is_empty()
        && mob.eye_position(host).zip(prey.eye_position(host)).is_some_and(|(from, to)| sheets.cut(from, to))
        && (blind.is_none() || mob.kind(host) != blind)
}

/// Si el monstruo `mob` puede ir a por `prey`: porque lo ve, o porque aún recuerda dónde estaba.
pub fn allows(
    hide: &Mutex<Hide>,
    host: &dyn Host,
    (mob, brain): (MobRef, bool),
    prey: LivingRef,
    blind: Option<EntityTypeKey>,
) -> bool {
    let (id, prey) = (mob.entity().id(), prey.entity());
    let Some(sheets) = lock(hide).sheets(prey.id()) else {
        return true;
    };
    let hidden = is_hidden(host, &sheets, mob.entity(), prey, blind);
    let mut hide = lock(hide);
    if !hidden {
        hide.notice(id, prey.id(), MEMORY);
    }
    let recalls = hide.recalls(id, prey.id());
    if let Some(hunt) = hide.hunts.get_mut(&id).filter(|_| recalls) {
        hunt.mob = Some((mob, brain));
    }
    recalls
}

/// Pasa un tick. Cuando se acaba de mirar dónde está cada uno, `players`, se comprueba también a quién ven
/// los monstruos que ya van a por alguien: no todos vuelven a preguntarlo.
pub fn follow(hide: &Mutex<Hide>, host: &mut dyn ServerHost, players: Option<Players>, blind: Option<EntityTypeKey>) {
    let (tick, players, hunts) = {
        let mut hide = lock(hide);
        hide.tick += 1;
        let Some(players) = players else {
            return;
        };
        hide.players = players;
        // Quitarle el objetivo a un monstruo vuelve a llamar al mod: mientras tanto no puede estar cerrado.
        (hide.tick, hide.players.clone(), hide.hunts.clone())
    };
    for (id, hunt) in hunts {
        let prey = players.iter().find(|(player, _)| player.id() == hunt.prey);
        let chase = hunt.mob.zip(prey).filter(|((mob, _), (prey, _))| {
            mob.target(host).is_some_and(|target| target.entity().id() == prey.id())
        });
        if let Some(((mob, _), (prey, sheets))) = chase
            && !is_hidden(host, sheets, mob.entity(), *prey, blind)
        {
            lock(hide).notice(id, hunt.prey, MEMORY);
        } else if tick >= hunt.until || prey.is_none() {
            lock(hide).hunts.remove(&id);
            // Si no se puede es que el monstruo ya no está.
            match chase {
                Some(((mob, true), _)) => _ = mob.set_brain_target(host, None),
                Some(((mob, false), _)) => _ = mob.set_target(host, None),
                None => {}
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::curtain::{Facing, Hang};

    fn piece(facing: Facing, hang: Hang) -> Curtain {
        Curtain { facing, hang, open: false, moving: false, powered: false, links: [false; 4] }
    }

    fn sheets(facing: Facing, hang: Hang) -> Sheets {
        // Una cortina de dos bloques de ancho y dos de alto.
        let across = if facing.normal()[0] == 0 { [1, 0, 0] } else { [0, 0, 1] };
        let cells = [0, 1].map(|n| [0, 1].map(|y| [across[0] * n, 64 + y, across[2] * n]));
        Sheets::new(cells.into_iter().flatten().map(|pos| (pos, piece(facing, hang))))
    }

    #[test]
    fn a_closed_curtain_is_in_the_way() {
        for facing in Facing::ALL {
            for hang in [Hang::Center, Hang::Wall] {
                let sheets = sheets(facing, hang);
                let normal = facing.normal().map(f64::from);
                let at = |far: f64, side: f64, y: f64| {
                    let [x, _, z] = normal;
                    [0.5 + x * far + z.abs() * side, y, 0.5 + z * far + x.abs() * side]
                };
                assert!(sheets.cut(at(9.0, 0.5, 65.6), at(-3.0, 0.5, 65.6)), "{facing:?} {hang:?} de frente");
                assert!(sheets.cut(at(-3.0, 0.0, 64.4), at(9.0, 0.9, 65.9)), "{facing:?} {hang:?} por detrás");
                assert!(!sheets.cut(at(9.0, 0.5, 65.6), at(1.0, 0.5, 65.6)), "{facing:?} {hang:?} del mismo lado");
                assert!(!sheets.cut(at(9.0, 2.5, 65.6), at(-3.0, 2.5, 65.6)), "{facing:?} {hang:?} por un lado");
                assert!(!sheets.cut(at(9.0, 0.5, 66.2), at(-3.0, 0.5, 66.2)), "{facing:?} {hang:?} por encima");
                assert!(!sheets.cut(at(9.0, 8.0, 65.6), at(-3.0, -8.0, 71.6)), "{facing:?} {hang:?} de través");
            }
        }
    }

    #[test]
    fn the_cloth_hides_and_not_its_block() {
        // Dentro del bloque de la cortina, pero aún sin cruzar la tela, que cuelga en medio.
        let sheets = sheets(Facing::North, Hang::Center);
        assert!(!sheets.cut([0.5, 65.6, -6.0], [0.5, 65.6, 0.4]));
        assert!(sheets.cut([0.5, 65.6, -6.0], [0.5, 65.6, 0.6]));
        // Contra la pared está más atrás.
        let sheets = self::sheets(Facing::North, Hang::Wall);
        assert!(!sheets.cut([0.5, 65.6, -6.0], [0.5, 65.6, 0.6]));
        assert!(sheets.cut([0.5, 65.6, -6.0], [0.5, 65.6, 0.95]));
    }

    #[test]
    fn a_line_along_the_cloth_or_without_a_place_ends() {
        let sheets = sheets(Facing::North, Hang::Center);
        assert!(!sheets.cut([-3.0, 65.0, 0.5], [6.0, 65.0, 0.5]));
        assert!(!sheets.cut([0.5, 65.0, 0.2], [0.5, 65.0, 0.2]));
        assert!(!sheets.cut([f64::NAN; 3], [0.5, 65.0, 0.2]));
        assert!(!Sheets::default().cut([0.5, 65.0, -9.0], [0.5, 65.0, 9.0]));
    }

    #[test]
    fn it_forgets_who_it_stops_seeing() {
        let mut hide = Hide { tick: 100, ..Hide::default() };
        assert!(!hide.recalls(7, 1), "nunca lo ha visto");
        hide.notice(7, 1, MEMORY);
        hide.tick += MEMORY - 1;
        assert!(hide.recalls(7, 1));
        assert!(!hide.recalls(7, 2), "a otro no lo ha visto");
        hide.tick += 1;
        assert!(!hide.recalls(7, 1));
    }

    #[test]
    fn it_remembers_longer_who_hits_it() {
        let player = EntityRef::new(mod_api::WorldEpoch::new(1), 1);
        let mut hide = Hide { players: vec![(player, Arc::default())], ..Hide::default() };
        hide.hit(7, 1);
        // Verlo después no se lo acorta.
        hide.notice(7, 1, MEMORY);
        hide.tick += GRUDGE - 1;
        assert!(hide.recalls(7, 1));
        // Al que no es un jugador no se le esconde nadie, así que no hay nada que recordar.
        hide.hit(8, 5);
        assert!(!hide.hunts.contains_key(&8));
        // Si pasa a ir a por otro, empieza de nuevo.
        hide.notice(7, 2, MEMORY);
        assert!(hide.recalls(7, 2) && !hide.recalls(7, 1));
    }
}
