//! Detrás de una cortina cerrada no te ven los monstruos.
//!
//! Para el juego la tela no tapa la vista, porque se puede cruzar. Aquí se mira si alguna pieza cerrada corta
//! la línea que va de los ojos del monstruo a los del jugador. Si la corta, no puede ir a por él, y va a por otro
//! que sí vea; y si ya lo perseguía, aún recuerda un momento dónde estaba, como cuando lo pierde de vista detrás
//! de una pared.

use crate::cloth;
use crate::curtain::{Curtain, Pos};
use crate::lock;
use mod_api::{EntityRef, EntityTypeKey, GameMode, Host, LivingRef, MobRef, ServerHost};
use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

/// Los ticks que un monstruo recuerda a quien ha dejado de ver: los mismos que detrás de una pared.
const MEMORY: u64 = 60;

/// Los que recuerda a quien le ha pegado, aunque no lo vea.
const GRUDGE: u64 = 300;

/// Los bloques que se siguen de una mirada. Ningún monstruo ve tan lejos.
const FAR: usize = 256;

/// Los que no ven: a ellos no los engaña ninguna cortina.
pub const BLIND: [&str; 1] = ["warden"];

/// Los que van a por cualquier jugador que vean. Los demás tienen sus motivos para ir a por uno, como que los haya
/// mirado o les haya pegado, y no se les puede mandar a por otro.
pub const HUNTERS: [&str; 26] = [
    "blaze", "bogged", "cave_spider", "creeper", "endermite", "evoker", "frostbite", "hoglin", "husk", "illusioner",
    "parched", "piglin_brute", "pillager", "ravager", "silverfish", "skeleton", "spider", "stray", "vex",
    "vindicator", "witch", "wither", "wither_skeleton", "zoglin", "zombie", "zombie_villager",
];

/// Los que también, pero solo lo buscan a su altura.
pub const LEVEL: [&str; 4] = ["ghast", "magma_cube", "shulker", "slime"];

/// Los bloques que buscan esos hacia arriba y hacia abajo.
const HEIGHT: f64 = 4.0;

/// Las especies de `BLIND`, `HUNTERS` y `LEVEL`.
#[derive(Debug, Default)]
pub struct Monsters {
    pub blind: Vec<EntityTypeKey>,
    pub hunters: Vec<EntityTypeKey>,
    pub level: Vec<EntityTypeKey>,
}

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

    /// Los demás jugadores del nivel de `prey`, que comparten sus cortinas `sheets`.
    fn beside(&self, prey: u32, sheets: &Arc<Sheets>) -> Vec<EntityRef> {
        let same = |(player, theirs): &&(EntityRef, Arc<Sheets>)| player.id() != prey && Arc::ptr_eq(theirs, sheets);
        self.players.iter().filter(same).map(|(player, _)| *player).collect()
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

/// Si una cortina cerrada le tapa `prey` a `mob`.
fn is_hidden(host: &dyn Host, sheets: &Sheets, mob: EntityRef, prey: EntityRef, monsters: &Monsters) -> bool {
    !sheets.0.is_empty()
        && mob.eye_position(host).zip(prey.eye_position(host)).is_some_and(|(from, to)| sheets.cut(from, to))
        && !mob.kind(host).is_some_and(|kind| monsters.blind.contains(&kind))
}

/// Lo lejos que está `to` de `from`, si no pasa de `range` ni queda a más de `height` hacia arriba o hacia abajo.
fn reach(from: [f64; 3], to: [f64; 3], range: f64, height: f64) -> Option<f64> {
    let way: [f64; 3] = std::array::from_fn(|n| to[n] - from[n]);
    let far = way.iter().map(|n| n * n).sum::<f64>().sqrt();
    (far <= range && way[1].abs() <= height).then_some(far)
}

/// El jugador más cercano de `players` que ve el monstruo `mob`, si es de los que van a por cualquiera y aún no va
/// a por nadie.
fn nearest(
    host: &dyn Host,
    sheets: &Sheets,
    mob: MobRef,
    players: &[EntityRef],
    monsters: &Monsters,
) -> Option<LivingRef> {
    if players.is_empty() || mob.target(host).is_some() {
        return None;
    }
    let kind = mob.entity().kind(host)?;
    let height = if monsters.level.contains(&kind) { HEIGHT } else { f64::INFINITY };
    if height.is_infinite() && !monsters.hunters.contains(&kind) {
        return None;
    }
    let (from, looks) = (mob.entity().position(host)?, host.living(mob.entity())?);
    let range = looks.attribute_value(host, "minecraft:follow_range")?;
    let mut near: Vec<(f64, LivingRef)> = players
        .iter()
        .filter_map(|player| {
            // Agachado se le ve de menos lejos.
            let sneaks = player.is_shift_key_down(host) == Some(true);
            let far = reach(from, player.position(host)?, if sneaks { range * 0.8 } else { range }, height)?;
            let living = host.living(*player)?;
            let mode = living.player(host)?.game_mode(host)?;
            let plays = matches!(mode, GameMode::Survival | GameMode::Adventure) && living.alive(host) == Some(true);
            (plays && player.is_invisible(host) == Some(false)).then_some((far, living))
        })
        .collect();
    near.sort_by(|a, b| a.0.total_cmp(&b.0));
    near.into_iter().map(|(_, living)| living).find(|living| {
        looks.has_line_of_sight(host, living.entity()) == Some(true)
            && !is_hidden(host, sheets, mob.entity(), living.entity(), monsters)
    })
}

/// A por quién va el monstruo `mob` cuando quiere ir a por `prey`: a por ese, si lo ve o aún recuerda dónde estaba;
/// y si se lo tapa una cortina, a por otro jugador que sí vea, o a por nadie.
pub fn aim(
    hide: &Mutex<Hide>,
    host: &dyn Host,
    (mob, brain): (MobRef, bool),
    prey: LivingRef,
    monsters: &Monsters,
) -> Option<LivingRef> {
    let (id, wanted) = (mob.entity().id(), prey.entity());
    let Some(sheets) = lock(hide).sheets(wanted.id()) else {
        return Some(prey);
    };
    let hidden = is_hidden(host, &sheets, mob.entity(), wanted, monsters);
    let recalls = hidden && lock(hide).recalls(id, wanted.id());
    let seen = if !hidden {
        Some(prey)
    } else if recalls {
        None
    } else {
        let others = lock(hide).beside(wanted.id(), &sheets);
        nearest(host, &sheets, mob, &others, monsters)
    };
    let mut hide = lock(hide);
    if let Some(seen) = seen {
        hide.notice(id, seen.entity().id(), MEMORY);
    }
    let target = seen.or(recalls.then_some(prey));
    if let Some(hunt) = hide.hunts.get_mut(&id).filter(|_| target.is_some()) {
        hunt.mob = Some((mob, brain));
    }
    target
}

/// Pasa un tick. Cuando se acaba de mirar dónde está cada uno, `players`, se comprueba también a quién ven
/// los monstruos que ya van a por alguien, porque no todos vuelven a preguntarlo.
pub fn follow(hide: &Mutex<Hide>, host: &mut dyn ServerHost, players: Option<Players>, monsters: &Monsters) {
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
            && !is_hidden(host, sheets, mob.entity(), *prey, monsters)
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
    fn it_looks_for_others_only_within_its_reach() {
        let from = [0.5, 64.0, 0.5];
        assert_eq!(reach(from, [3.5, 64.0, 4.5], 16.0, f64::INFINITY), Some(5.0));
        assert_eq!(reach(from, [3.5, 64.0, 4.5], 4.9, f64::INFINITY), None, "está demasiado lejos");
        assert_eq!(reach(from, [0.5, 58.0, 0.5], 16.0, f64::INFINITY), Some(6.0));
        assert_eq!(reach(from, [0.5, 58.0, 0.5], 16.0, HEIGHT), None, "está demasiado abajo");
        assert_eq!(reach(from, [f64::NAN; 3], 16.0, HEIGHT), None);
    }

    #[test]
    fn the_others_are_those_of_the_same_level() {
        let player = |id| EntityRef::new(mod_api::WorldEpoch::new(1), id);
        let (here, there) = (Arc::<Sheets>::default(), Arc::<Sheets>::default());
        let players = vec![(player(1), here.clone()), (player(2), there.clone()), (player(3), here.clone())];
        let hide = Hide { players, ..Hide::default() };
        assert_eq!(hide.beside(1, &here), [player(3)]);
        assert!(hide.beside(2, &there).is_empty(), "en su nivel está a solas");
    }

    #[test]
    fn every_monster_is_in_one_list() {
        let mut names = [&BLIND[..], &HUNTERS, &LEVEL].concat();
        let all = names.len();
        names.sort_unstable();
        names.dedup();
        assert_eq!(names.len(), all);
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
