//! Qué cortinas cerradas tienen la tela suelta: las que hay cerca de algún jugador.
//!
//! La tela de una cortina quieta es parte de su bloque, y así no cuesta nada dibujarla. La que se
//! mueve con el viento o con quien la cruza hay que dibujarla en cada fotograma, así que el servidor
//! solo la suelta (con la propiedad `moving`) donde alguien la puede ver.

use crate::curtain::{Curtain, Pos};
use crate::hide::{Players, Sheets};
use crate::motion;
use crate::quality::Level;
use crate::{Act, Look, Served, is_sheer, lock};
use mod_api::{BlockKey, EntityRef, ServerHost};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, Mutex};

/// Cada cuánto se mira, en ticks.
const EVERY: u32 = 10;

/// Cuántos bloques más de los que hacen falta para que se suelte la tela se tiene que alejar un jugador
/// para que se recoja.
const SLACK: i32 = 8;

/// El tipo de la entidad de bloque de las cortinas.
const KIND: &str = "cortinas:cloth";

/// Los niveles en los que hay jugadores.
#[derive(Debug, Default)]
pub struct Wake {
    tick: u32,
    cloth: Level,
    levels: BTreeMap<String, Around>,
    /// Las piezas quietas a las que se les acaba de cambiar el dibujo. Se sueltan un momento, porque el juego
    /// solo rehace la malla del terreno, que es donde lo llevan, cuando cambia el bloque.
    pub fresh: BTreeSet<Pos>,
    /// Las que se están abriendo o cerrando, y desde qué tick. Hasta que acaben no se recogen.
    sliding: BTreeMap<Pos, u32>,
}

/// Lo que se sabe de un nivel.
#[derive(Debug, Default)]
struct Around {
    /// Lo que se mueve la tela.
    cloth: Level,
    /// Los jugadores, y dónde están.
    who: Vec<EntityRef>,
    players: Vec<Pos>,
    /// Las piezas con la tela suelta.
    loose: BTreeSet<Pos>,
    /// Los trozos de terreno en los que todas las cortinas tienen ya su entidad de bloque.
    renewed: BTreeSet<[i32; 2]>,
}

impl Wake {
    /// La pieza de `pos` empieza a abrirse o a cerrarse.
    pub fn slides(&mut self, pos: Pos) {
        self.sliding.insert(pos, self.tick);
    }

    /// Si hay algún jugador cerca de `pos`.
    pub fn is_near(&self, dimension: &str, pos: Pos) -> bool {
        self.cloth > Level::Minimal
            && self.levels.get(dimension).is_some_and(|level| level.away(pos) <= self.cloth.reach())
    }
}

impl Around {
    /// Los bloques que hay desde `pos` hasta el jugador más cercano, en la dirección en la que más hay.
    fn away(&self, pos: Pos) -> i32 {
        let to = |player: &Pos| (0..3).map(|n| (player[n] - pos[n]).abs()).max().unwrap_or(0);
        self.players.iter().map(to).min().unwrap_or(i32::MAX)
    }

    /// Lo lejos que está `pos` de la cabeza del jugador más cercano, al cuadrado.
    fn far(&self, [x, y, z]: Pos) -> i64 {
        let to = |player: &Pos| [player[0] - x, player[1] + 1 - y, player[2] - z].map(|n| i64::from(n).pow(2)).iter().sum();
        self.players.iter().map(to).min().unwrap_or(i64::MAX)
    }

    /// De las piezas cerradas `closed`, las que tienen que estar sueltas.
    fn chosen(&self, closed: impl Iterator<Item = Pos>) -> BTreeSet<Pos> {
        let (reach, most) = (self.cloth.reach(), self.cloth.most());
        if most == 0 {
            return BTreeSet::new();
        }
        // Las que ya lo están se recogen más lejos: así no se sueltan y se recogen a cada paso.
        let reaches = |pos: &Pos| self.away(*pos) <= reach + if self.loose.contains(pos) { SLACK } else { 0 };
        let mut near: Vec<(i64, Pos)> = closed.filter(reaches).map(|pos| (self.far(pos), pos)).collect();
        if near.len() > most {
            // Si no caben todas, las más cercanas, sin que quede ninguna quieta entre ellas.
            near.select_nth_unstable(most);
            near.truncate(most);
        }
        near.into_iter().map(|(_, pos)| pos).collect()
    }
}

/// Suelta la tela de las cortinas que tienen a alguien cerca y recoge la de las demás. `blocks` son los
/// de las cortinas, y `own` lo que se mueve la tela para quien tiene aquí mismo su partida. Da los jugadores con
/// las cortinas cerradas que hay alrededor, o nada en los ticks en los que no toca mirar.
pub fn look(wake: &Mutex<Wake>, host: &mut dyn ServerHost, blocks: &[BlockKey], own: Level) -> Option<Players> {
    let players = host.players().server_players();
    // Con más gente, cada uno ve la suya a su manera.
    let cloth = if players.len() > 1 { Level::Full } else { own };
    let (mut levels, sliding) = {
        let mut wake = lock(wake);
        wake.tick = wake.tick.wrapping_add(1);
        if !wake.tick.is_multiple_of(EVERY) {
            return None;
        }
        wake.cloth = cloth;
        // Cambiar un bloque vuelve a llamar al mod: mientras tanto no puede estar cerrado.
        let tick = wake.tick;
        wake.sliding.retain(|_, since| tick.wrapping_sub(*since) <= motion::TICKS as u32);
        (std::mem::take(&mut wake.levels), wake.sliding.clone())
    };
    for level in levels.values_mut() {
        level.who.clear();
        level.players.clear();
    }
    for player in players {
        if let (Some(dimension), Some(at)) = (player.dimension(host), player.entity().position(host)) {
            let level = levels.entry(dimension.to_string()).or_default();
            level.who.push(player.entity());
            level.players.push(at.map(|n| n.floor() as i32));
        }
    }
    levels.values_mut().for_each(|level| level.cloth = cloth);
    let mut hidden = Players::new();
    levels.retain(|dimension, around| {
        let Some(level) = host.level(dimension) else {
            return false;
        };
        let mut level = Served { host, level };
        renew(&mut level, around, blocks);
        let sheets = Arc::new(settle(&mut level, around, &sliding));
        hidden.extend(around.who.iter().map(|who| (*who, sheets.clone())));
        !around.players.is_empty()
    });
    lock(wake).levels = levels;
    Some(hidden)
}

/// Suelta y recoge lo que haga falta en un nivel, menos las que aún se están cerrando. Da todas las cerradas:
/// se buscan igual de lejos se mueva lo que se mueva la tela, porque también esconden.
fn settle(level: &mut Served<'_>, around: &mut Around, sliding: &BTreeMap<Pos, u32>) -> Sheets {
    let mut cells = around.loose.clone();
    for player in &around.players {
        let reach = Level::Full.reach();
        let (low, high) = (player.map(|n| n - reach), player.map(|n| n + reach + 1));
        let found = level.level.block_entities(level.host, low, high).unwrap_or_default();
        cells.extend(found.into_iter().filter(|found| found.id == KIND).map(|found| found.pos));
    }
    // Las abiertas no se mueven, y las que no se encuentran ya no están o no están cargadas.
    let pieces = cells.into_iter().filter_map(|pos| Some((pos, level.piece(pos)?)));
    let closed: BTreeMap<Pos, Curtain> = pieces.filter(|(_, piece)| !piece.open).collect();
    let chosen = around.chosen(closed.keys().copied());
    // Un visillo no esconde a nadie: se ve a través.
    let hides = |pos: Pos| level.state(pos).is_some_and(|state| !is_sheer(&level.facts(), state.block()));
    let sheets = Sheets::new(closed.iter().filter(|(pos, _)| hides(**pos)).map(|(pos, piece)| (*pos, *piece)));
    for (pos, piece) in closed {
        let moving = chosen.contains(&pos);
        if piece.moving != moving && !sliding.contains_key(&pos) {
            level.change(pos, Curtain { moving, ..piece });
        }
    }
    around.loose = chosen;
    sheets
}

/// Las cortinas que se colocaron con una versión anterior del mod no tienen entidad de bloque, y la
/// consiguen con el primer cambio.
fn renew(level: &mut Served<'_>, around: &mut Around, blocks: &[BlockKey]) {
    let reach = Level::Full.reach();
    let chunks = |player: &Pos| {
        let [x, z] = [player[0], player[2]].map(|n| (n - reach) >> 4..=(n + reach) >> 4);
        x.flat_map(move |x| z.clone().map(move |z| [x, z]))
    };
    let new: BTreeSet<[i32; 2]> =
        around.players.iter().flat_map(chunks).filter(|chunk| !around.renewed.contains(chunk)).collect();
    for chunk in new {
        let Some(old) = without_entity(level, chunk, blocks) else {
            // Todavía no está cargado.
            continue;
        };
        around.renewed.insert(chunk);
        for pos in old {
            if let Some(piece) = level.piece(pos).filter(|piece| !piece.open && !piece.moving) {
                level.change(pos, Curtain { moving: true, ..piece });
                around.loose.insert(pos);
            }
        }
    }
}

/// Las cortinas de un trozo de terreno que no tienen entidad de bloque. `None` si no está cargado.
fn without_entity(level: &Served<'_>, [x, z]: [i32; 2], blocks: &[BlockKey]) -> Option<Vec<Pos>> {
    let Served { host, level } = level;
    let host: &dyn ServerHost = &**host;
    let chunk = level.chunk_ref(host, [x, z])?;
    let holds = |block: &BlockKey| chunk.sections_with_block(host, *block).is_some_and(|found| !found.is_empty());
    if !blocks.iter().any(holds) {
        // Puede que se haya descargado entre medias; entonces no se sabe.
        return chunk.sections_with_block(host, blocks[0]).map(|_| Vec::new());
    }
    let (low, height) = level.height(host)?;
    let (from, to) = ([16 * x, low, 16 * z], [16 * x + 16, low + height, 16 * z + 16]);
    let with: BTreeSet<Pos> = level
        .block_entities(host, from, to)?
        .into_iter()
        .filter(|found| found.id == KIND)
        .map(|found| found.pos)
        .collect();
    let mut without = Vec::new();
    for section in chunk.sections(host)? {
        let is_curtain = |name: &String| name.starts_with("cortinas:") && name.contains("_curtain");
        let curtains: Vec<bool> = section.block_palette.iter().map(is_curtain).collect();
        for (n, block) in section.blocks.iter().enumerate() {
            if curtains.get(usize::from(*block)) == Some(&true) {
                let n = n as i32;
                let pos = [16 * x + (n & 15), 16 * section.y + (n >> 8), 16 * z + (n >> 4 & 15)];
                without.extend((!with.contains(&pos)).then_some(pos));
            }
        }
    }
    Some(without)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn around(players: &[Pos], loose: &[Pos]) -> Around {
        let loose = loose.iter().copied().collect();
        Around { players: players.to_vec(), loose, ..Around::default() }
    }

    #[test]
    fn it_is_loose_near_a_player_and_a_bit_further_once_it_is() {
        let level = around(&[[0, 64, 0], [500, 64, 0]], &[[36, 64, 0], [0, 64, -41]]);
        let closed = [[32, 64, 0], [33, 64, 0], [36, 64, 0], [0, 64, -41], [468, 70, 9], [250, 64, 0]];
        let chosen: Vec<Pos> = level.chosen(closed.into_iter()).into_iter().collect();
        assert_eq!(chosen, [[32, 64, 0], [36, 64, 0], [468, 70, 9]]);
        assert!(around(&[], &[[0, 0, 0]]).chosen([[0, 0, 0]].into_iter()).is_empty());

        let less = Around { cloth: Level::Reduced, ..around(&[[0, 64, 0]], &[[20, 64, 0], [30, 64, 0]]) };
        let chosen = less.chosen([[9, 64, 0], [18, 64, 0], [20, 64, 0], [30, 64, 0]].into_iter());
        assert_eq!(chosen.into_iter().collect::<Vec<Pos>>(), [[9, 64, 0], [20, 64, 0]]);
        let none = Around { cloth: Level::Minimal, ..around(&[[0, 64, 0]], &[[1, 64, 0]]) };
        assert!(none.chosen([[0, 64, 0], [1, 64, 0]].into_iter()).is_empty());
    }

    #[test]
    fn only_the_nearest_ones_are_loose() {
        let closed = || (0..30).flat_map(|x| (0..30).map(move |y| [x, y, 3]));
        for (cloth, away) in [(Level::Full, 23), (Level::Reduced, 13)] {
            let level = Around { cloth, ..around(&[[0, 0, 0]], &[]) };
            let chosen = level.chosen(closed());
            assert_eq!(chosen.len(), cloth.most());
            assert!(chosen.iter().all(|pos| level.away(*pos) <= away));
            // Las que se quedan quietas están todas más lejos.
            let last = chosen.iter().map(|pos| level.far(*pos)).max().unwrap();
            assert!(closed().filter(|pos| !chosen.contains(pos)).all(|pos| level.far(pos) >= last));
            // Y si se anda junto a la tela, las de antes no les quitan el sitio.
            let from = Around { loose: chosen, ..Around { cloth, ..around(&[[9, 0, 1]], &[]) } };
            let anew = Around { cloth, ..around(&[[9, 0, 1]], &[]) };
            assert_eq!(from.chosen(closed()), anew.chosen(closed()));
        }
    }
}
