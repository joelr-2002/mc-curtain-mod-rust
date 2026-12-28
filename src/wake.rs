//! Qué cortinas cerradas tienen la tela suelta: las que hay cerca de algún jugador.
//!
//! La tela de una cortina quieta es parte de su bloque, y así no cuesta nada dibujarla. La que se
//! mueve con el viento o con quien la cruza hay que dibujarla en cada fotograma, así que el servidor
//! solo la suelta (con la propiedad `moving`) donde alguien la puede ver.

use crate::curtain::{Curtain, Pos};
use crate::{Act, Look, Served, lock};
use mod_api::{BlockKey, ServerHost};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Mutex;

/// Cada cuánto se mira, en ticks.
const EVERY: u32 = 10;

/// A cuántos bloques de un jugador se suelta la tela, y cuántos más se tiene que alejar para que se
/// recoja.
const NEAR: i32 = 32;
const SLACK: i32 = 8;

/// Las piezas sueltas que puede haber en un nivel: las más cercanas.
const MOST: usize = 400;

/// El tipo de la entidad de bloque de las cortinas.
const KIND: &str = "cortinas:cloth";

/// Los niveles en los que hay jugadores.
#[derive(Debug, Default)]
pub struct Wake {
    tick: u32,
    levels: BTreeMap<String, Around>,
}

/// Lo que se sabe de un nivel.
#[derive(Debug, Default)]
struct Around {
    /// Dónde están los jugadores.
    players: Vec<Pos>,
    /// Las piezas con la tela suelta.
    loose: BTreeSet<Pos>,
    /// Los trozos de terreno en los que todas las cortinas tienen ya su entidad de bloque.
    renewed: BTreeSet<[i32; 2]>,
}

impl Wake {
    /// Si hay algún jugador cerca de `pos`.
    pub fn is_near(&self, dimension: &str, pos: Pos) -> bool {
        self.levels.get(dimension).is_some_and(|level| level.away(pos) <= NEAR)
    }
}

impl Around {
    /// Los bloques que hay desde `pos` hasta el jugador más cercano, en la dirección en la que más hay.
    fn away(&self, pos: Pos) -> i32 {
        let to = |player: &Pos| (0..3).map(|n| (player[n] - pos[n]).abs()).max().unwrap_or(0);
        self.players.iter().map(to).min().unwrap_or(i32::MAX)
    }

    /// De las piezas cerradas `closed`, las que tienen que estar sueltas.
    fn chosen(&self, closed: impl Iterator<Item = Pos>) -> BTreeSet<Pos> {
        // Las que ya lo están llevan ventaja: así no se sueltan y se recogen a cada paso.
        let mut near: Vec<(i32, Pos)> = closed
            .map(|pos| (self.away(pos).saturating_sub(if self.loose.contains(&pos) { SLACK } else { 0 }), pos))
            .filter(|(away, _)| *away <= NEAR)
            .collect();
        if near.len() > MOST {
            near.select_nth_unstable(MOST);
            near.truncate(MOST);
        }
        near.into_iter().map(|(_, pos)| pos).collect()
    }
}

/// Suelta la tela de las cortinas que tienen a alguien cerca y recoge la de las demás. `blocks` son los
/// de las cortinas.
pub fn look(wake: &Mutex<Wake>, host: &mut dyn ServerHost, blocks: &[BlockKey]) {
    let mut levels = {
        let mut wake = lock(wake);
        wake.tick = wake.tick.wrapping_add(1);
        if !wake.tick.is_multiple_of(EVERY) {
            return;
        }
        // Cambiar un bloque vuelve a llamar al mod: mientras tanto no puede estar cerrado.
        std::mem::take(&mut wake.levels)
    };
    levels.values_mut().for_each(|level| level.players.clear());
    for player in host.players().server_players() {
        if let (Some(dimension), Some(at)) = (player.dimension(host), player.entity().position(host)) {
            levels.entry(dimension.to_string()).or_default().players.push(at.map(|n| n.floor() as i32));
        }
    }
    levels.retain(|dimension, around| {
        let Some(level) = host.level(dimension) else {
            return false;
        };
        let mut level = Served { host, level };
        renew(&mut level, around, blocks);
        settle(&mut level, around);
        !around.players.is_empty()
    });
    lock(wake).levels = levels;
}

/// Suelta y recoge lo que haga falta en un nivel.
fn settle(level: &mut Served<'_>, around: &mut Around) {
    let mut cells = around.loose.clone();
    for player in &around.players {
        let (low, high) = (player.map(|n| n - NEAR), player.map(|n| n + NEAR + 1));
        let found = level.level.block_entities(level.host, low, high).unwrap_or_default();
        cells.extend(found.into_iter().filter(|found| found.id == KIND).map(|found| found.pos));
    }
    // Las abiertas no se mueven, y las que no se encuentran ya no están o no están cargadas.
    let pieces = cells.into_iter().filter_map(|pos| Some((pos, level.piece(pos)?)));
    let closed: BTreeMap<Pos, Curtain> = pieces.filter(|(_, piece)| !piece.open).collect();
    let chosen = around.chosen(closed.keys().copied());
    for (pos, piece) in closed {
        let moving = chosen.contains(&pos);
        if piece.moving != moving {
            level.change(pos, Curtain { moving, ..piece });
        }
    }
    around.loose = chosen;
}

/// Las cortinas que se colocaron con una versión anterior del mod no tienen entidad de bloque, y la
/// consiguen con el primer cambio.
fn renew(level: &mut Served<'_>, around: &mut Around, blocks: &[BlockKey]) {
    let chunks = |player: &Pos| {
        let [x, z] = [player[0], player[2]].map(|n| (n - NEAR) >> 4..=(n + NEAR) >> 4);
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
        Around { players: players.to_vec(), loose: loose.iter().copied().collect(), ..Around::default() }
    }

    #[test]
    fn it_is_loose_near_a_player_and_a_bit_further_once_it_is() {
        let level = around(&[[0, 64, 0], [500, 64, 0]], &[[36, 64, 0], [0, 64, -41]]);
        let closed = [[32, 64, 0], [33, 64, 0], [36, 64, 0], [0, 64, -41], [468, 70, 9], [250, 64, 0]];
        let chosen: Vec<Pos> = level.chosen(closed.into_iter()).into_iter().collect();
        assert_eq!(chosen, [[32, 64, 0], [36, 64, 0], [468, 70, 9]]);
        assert!(around(&[], &[[0, 0, 0]]).chosen([[0, 0, 0]].into_iter()).is_empty());
    }

    #[test]
    fn only_the_nearest_ones_are_loose() {
        let level = around(&[[0, 0, 0]], &[]);
        let closed = (0..30).flat_map(|x| (0..30).map(move |y| [x, y, 3]));
        let chosen = level.chosen(closed);
        assert_eq!(chosen.len(), MOST);
        assert!(chosen.iter().all(|pos| level.away(*pos) <= 20));
    }
}
