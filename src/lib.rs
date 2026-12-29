//! Cortinas para ventanas y puertas. Aquí solo se habla con el juego: qué piezas forman una
//! cortina, cómo se coloca y qué mueve un clic se decide en `curtain.rs`.
//!
//! La tela que se mueve la dibuja `draw.rs`, con la forma que dan `motion.rs` (cómo se corre),
//! `touch.rs` (cómo se aparta al paso de quien la cruza) y `wind.rs` a los trozos de `cloth.rs`. Qué
//! cortinas la tienen suelta lo decide el servidor, en `wake.rs`, y cuánto se mueve según el ordenador,
//! `quality.rs`.
//!
//! Los bloques se declaran en `data/cortinas/horizon/block/`, que escribe
//! `tools/generar_recursos.py`.
mod cloth;
mod curtain;
mod draw;
mod motion;
mod quality;
mod touch;
mod wake;
mod wind;

use curtain::{Curtain, Facing, Placement, Pos, World};
use draw::{ClothPart, DARTS, GHOSTS, Kinds, View};
use mod_api::{
    self, BlockClick, BlockFace, BlockKey, BlockMetadata, BlockPart, BlockPos, BlockState, BlockStates,
    BlockUpdateFlags, CanBeConnectedToEvent, ClientBlockChangedEvent, ClientHost, ClientLevelUnloadEvent,
    ClientTickPostEvent, Direction, EntityTypeKey, FireOddsEvent, Flow, Hooks, Host, HostBlockStates, HostSide,
    InteractionResult, IsPathfindableEvent, LevelHost, LevelRef, LevelTicksHost, LevelWriteHost, LightLayer,
    MirrorEvent, NeighborChangedV2Event, OnPlaceEvent, PathComputationType, PlacementSource, Registrar,
    RegistrationContext, RotateEvent, ServerHost, ServerStoppedEvent, ServerTickEvent, ServerTickPhase,
    SetPlacedByEvent, SettingSpec, SoundSource, StateForPlacementEvent, StructureMirror, StructureRotation,
    TickBlockEvent, UpdateShapeEvent, UseItemOnBlockEvent, UsePhase, WorldgenHost,
};
use quality::Level;
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError};
use wake::Wake;

const COLORS: [&str; 16] = [
    "white", "orange", "magenta", "light_blue", "yellow", "lime", "pink", "gray", "light_gray", "cyan", "purple",
    "blue", "brown", "green", "red", "black",
];

#[derive(Default)]
struct Mod {
    /// El bloque de cada color.
    blocks: OnceLock<[BlockKey; 16]>,
    /// Las cortinas en la pantalla de este jugador.
    view: Arc<Mutex<View>>,
    /// Las que tienen la tela suelta, en el servidor.
    wake: Arc<Mutex<Wake>>,
    /// Lo que se mueve la tela para quien juega aquí. Si además lleva la partida, el servidor lo sabe.
    own: Mutex<Level>,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

#[mod_api::horizon_mod]
impl Hooks for Mod {
    fn register(&self, registrar: &mut dyn Registrar, _: &RegistrationContext) {
        let air = registrar.block_key("minecraft:air");
        let mut kinds = |names: &[&str]| -> Vec<EntityTypeKey> {
            names.iter().map(|name| registrar.entity_type_key(&format!("minecraft:{name}"))).collect()
        };
        let (ghosts, darts) = (kinds(&GHOSTS), kinds(&DARTS));
        let kinds = Kinds { player: registrar.entity_type_key("minecraft:player"), ghosts, darts };
        let names = COLORS.map(|color| format!("{color}_curtain"));
        let blocks = names.each_ref().map(|name| registrar.block_key(&format!("cortinas:{name}")));
        for block in blocks {
            registrar.block_part(block, CurtainPart { air, wake: self.wake.clone() });
        }
        let cloth = registrar.block_entity_type("cloth").blocks(&names.each_ref().map(String::as_str)).build();
        let part = ClothPart { view: self.view.clone(), kinds };
        registrar.block_entity_part(&cloth, part).expect("el tipo es de este mod");
        let _ = self.blocks.set(blocks);

        let text = |name: &str| format!("cortinas.options.{}{name}", quality::SETTING);
        let options = quality::OPTIONS.map(|option| text(&format!(".{option}")));
        let movement = SettingSpec::choice(quality::SETTING, text(""), options, 0).tooltip(text(".tooltip"));
        // Un servidor no tiene ajustes que enseñar.
        let _ = registrar.register_setting(movement);
    }

    fn client_tick_post(&self, host: &mut dyn ClientHost, _: &mut ClientTickPostEvent) {
        let mut view = lock(&self.view);
        view.keep_models(host);
        if let Some(level) = view.tune(host) {
            *lock(&self.own) = level;
        }
    }

    fn client_block_changed(&self, host: &dyn ClientHost, event: &mut ClientBlockChangedEvent<'_>) {
        let facts = host.block_states();
        let (old, new) = (read(&facts, event.old), read(&facts, event.new));
        if (old, new) != (None, None) {
            let clock = host.clock().map_or(0.0, |clock| clock.game_time as f64);
            lock(&self.view).stage.change(cell(event.pos), clock, old, new);
        }
    }

    fn client_level_unload(&self, _: &mut dyn ClientHost, _: &mut ClientLevelUnloadEvent<'_>) {
        lock(&self.view).leave();
        *lock(&self.own) = Level::default();
    }

    fn server_tick(&self, host: &mut dyn ServerHost, event: &mut ServerTickEvent<'_>) {
        if let (ServerTickPhase::ServerTickEnd { .. }, Some(blocks)) = (&event.phase, self.blocks.get()) {
            let own = *lock(&self.own);
            wake::look(&self.wake, host, blocks, own);
        }
    }

    fn server_stopped(&self, _: &mut dyn ServerHost, _: &mut ServerStoppedEvent) {
        *lock(&self.wake) = Wake::default();
    }

    /// Un clic en cualquier bloque, en el cliente y en el servidor. Se atiende aquí y no en la
    /// Part, que solo oye al servidor: así el cliente no adelanta el bloque que se lleva en la mano.
    fn use_item_on_block(&self, host: HostSide<'_>, event: &mut UseItemOnBlockEvent<'_>) -> Flow {
        if event.phase != UsePhase::Block {
            return Flow::Continue;
        }
        let taken = match host {
            HostSide::Server(host) => server_click(host, event.click),
            HostSide::Client(host) => clicked(host, event.click).is_some(),
        };
        if !taken {
            return Flow::Continue;
        }
        *event.cancellation_result = InteractionResult::Success;
        Flow::Cancel
    }
}

/// Lo que cada bloque de cortina responde al juego.
struct CurtainPart {
    air: BlockKey,
    wake: Arc<Mutex<Wake>>,
}

#[mod_api::horizon_part]
impl BlockPart for CurtainPart {
    fn state_for_placement(
        &self,
        level: &dyn LevelHost,
        event: &mut StateForPlacementEvent<'_>,
    ) -> Option<Option<BlockState>> {
        let context = event.context;
        let look = match context.placer() {
            PlacementSource::Directional { direction } => facing_of(direction).unwrap_or(Facing::North),
            _ => Facing::from_yaw(context.yaw),
        };
        let at = Placement {
            pos: cell(context.pos),
            clicked: cell(context.hit_pos),
            face: facing_of(context.face),
            look,
        };
        let room = Room { level: &Seen(level), block: event.state.block() };
        let new = curtain::place(&room, at);
        write(&level.block_states(), event.state, new).map(Some)
    }

    /// Al colocarla puede que ya le llegue corriente.
    fn set_placed_by(&self, host: &mut dyn ServerHost, event: &mut SetPlacedByEvent<'_>) {
        let signal = event.level.has_neighbor_signal(host, event.pos);
        power(&mut Served { host, level: event.level }, event.pos, signal);
    }

    fn update_shape(&self, level: &mut dyn LevelTicksHost, event: &mut UpdateShapeEvent) -> Option<BlockState> {
        let facts = level.block_states();
        let piece = read(&facts, event.state)?;
        let edge = piece.edge(event.direction.normal())?;
        let joined = event.neighbour.block() == event.state.block()
            && read(&facts, event.neighbour).is_some_and(|other| piece.joins(other));
        match piece.after(edge, joined) {
            Some(piece) => write(&facts, event.state, piece),
            // El juego la rompe, suelta su objeto y avisa a la siguiente.
            None => BlockState::of(&facts, self.air, &[]).ok(),
        }
    }

    /// Una pieza que empieza a abrirse o a cerrarse, por un clic, por la redstone o por un comando. Si
    /// solo se le suelta la tela a una cerrada, no hay nada que acabar.
    fn on_place(&self, level: &mut dyn LevelWriteHost, event: &mut OnPlaceEvent) -> Flow {
        let starts = {
            let facts = level.block_states();
            let old = read(&facts, event.old);
            read(&facts, event.state).is_some_and(|new| new.moving && old.is_none_or(|old| old.open != new.open))
        };
        if starts {
            level.schedule_block_tick(cell(event.pos), event.state.block(), motion::TICKS);
        }
        Flow::Continue
    }

    /// La tela ya ha llegado. Aquí sí se avisa a los bloques de alrededor: los observadores la oyen
    /// y los paneles que se pegaron a ella con una versión anterior del mod se sueltan.
    fn tick_block(&self, level: &mut dyn LevelWriteHost, event: &mut TickBlockEvent) -> Flow {
        let pos = cell(event.pos);
        let still = {
            let facts = level.block_states();
            let piece = read(&facts, event.state).filter(|piece| piece.moving);
            piece.and_then(|piece| write(&facts, event.state, Curtain { moving: false, ..piece }))
        };
        let Some(state) = still else {
            return Flow::Cancel;
        };
        level.set_block(pos, state, BlockUpdateFlags::CLIENTS);
        // Si se ha cerrado cerca de alguien, la tela se queda suelta: los jugadores no notan nada.
        if lock(&self.wake).is_near(event.dimension.key().id(), pos) {
            let mut level = Written(level);
            if let Some(piece) = level.piece(pos).filter(|piece| !piece.open) {
                level.change(pos, Curtain { moving: true, ..piece });
            }
        }
        Flow::Cancel
    }

    /// Los paneles, las rejas, las vallas y los muros no se pegan a la tela.
    fn can_be_connected_to(&self, _: &dyn LevelHost, _: &mut CanBeConnectedToEvent) -> Option<bool> {
        Some(false)
    }

    fn neighbor_changed_v2(&self, level: &mut dyn LevelWriteHost, event: &mut NeighborChangedV2Event) {
        let pos = cell(event.pos);
        let signal = level.has_neighbor_signal(pos);
        power(&mut Written(level), pos, signal);
    }

    /// Arde como la lana de la que está hecha.
    fn fire_odds(&self, _: &dyn LevelHost, _: &mut FireOddsEvent) -> Option<(i32, i32)> {
        Some((30, 60))
    }

    /// Los animales y los aldeanos la cruzan como los jugadores.
    fn is_pathfindable(&self, _: &dyn Host, event: &mut IsPathfindableEvent) {
        if event.kind != PathComputationType::Water {
            event.pathfindable = true;
        }
    }

    fn rotate(&self, context: &dyn WorldgenHost, event: &mut RotateEvent<'_>) {
        let quarters = match event.rotation {
            StructureRotation::Clockwise90 => 1,
            StructureRotation::Clockwise180 => 2,
            StructureRotation::Counterclockwise90 => 3,
            _ => return,
        };
        let turned = read_template(context, event.state).and_then(|piece| {
            let facing = piece.facing.turned(quarters);
            context.state_with_property(event.state, "facing", facing.name())
        });
        if let Some(state) = turned {
            *event.rotated = state;
        }
    }

    fn mirror(&self, context: &dyn WorldgenHost, event: &mut MirrorEvent<'_>) {
        let swaps_north_south = match event.mirror {
            StructureMirror::LeftRight => true,
            StructureMirror::FrontBack => false,
            _ => return,
        };
        let seen = read_template(context, event.state).and_then(|piece| {
            piece
                .mirrored(swaps_north_south)
                .properties()
                .into_iter()
                .try_fold(event.state, |state, (name, value)| context.state_with_property(state, name, value))
        });
        if let Some(state) = seen {
            *event.mirrored = state;
        }
    }
}

// ------------------------------------------------------------------------------- estados

/// Si `block` es una cortina de cualquier color.
fn is_curtain(facts: &BlockStates<'_>, block: BlockKey) -> bool {
    let name = facts.name(block).unwrap_or_default();
    name.strip_prefix("cortinas:").is_some_and(|path| path.ends_with("_curtain"))
}

fn read(facts: &BlockStates<'_>, state: BlockState) -> Option<Curtain> {
    if !is_curtain(facts, state.block()) {
        return None;
    }
    Curtain::read(|visit| {
        // Si falla, faltan propiedades y la lectura entera da `None`.
        let _ = state.visit_properties(facts, |name, value| visit(name, value));
    })
}

/// `state` con las propiedades de `piece`; `None` si el juego no tiene ese estado.
fn write(facts: &BlockStates<'_>, state: BlockState, piece: Curtain) -> Option<BlockState> {
    let old = read(facts, state)?;
    let changed = old.properties().into_iter().zip(piece.properties()).filter(|(old, new)| old != new);
    changed.map(|(_, new)| new).try_fold(state, |state, (name, value)| state.with(facts, name, value).ok())
}

/// Lo mismo que [`read`] donde solo hay plantillas de estructuras, sin mundo.
fn read_template(context: &dyn WorldgenHost, state: BlockState) -> Option<Curtain> {
    Curtain::read(|visit| {
        for name in ["facing", "hang", "open", "moving", "powered", "row", "side"] {
            if let Some(value) = context.state_property(state, name) {
                visit(name, &value);
            }
        }
    })
}

fn facing_of(direction: Direction) -> Option<Facing> {
    Facing::ALL.into_iter().find(|facing| facing.normal() == direction.normal())
}

fn cell(pos: BlockPos) -> Pos {
    [pos.x, pos.y, pos.z]
}

// -------------------------------------------------------------------------------- niveles

/// Un nivel del que se leen bloques.
trait Look {
    fn facts(&self) -> BlockStates<'_>;
    fn state(&self, pos: Pos) -> Option<BlockState>;

    fn piece(&self, pos: Pos) -> Option<Curtain> {
        read(&self.facts(), self.state(pos)?)
    }
}

/// Un nivel del servidor, donde además se escribe y se oye.
trait Act: Look {
    fn set(&mut self, pos: Pos, state: BlockState);
    fn sound(&mut self, name: &str, pos: Pos);

    /// Cambia una pieza. Sus vecinas no dependen de cómo esté la tela, así que solo se avisa a los
    /// jugadores.
    fn change(&mut self, pos: Pos, piece: Curtain) {
        let state = self.state(pos).and_then(|state| write(&self.facts(), state, piece));
        if let Some(state) = state {
            self.set(pos, state);
        }
    }
}

fn quiet() -> BlockUpdateFlags {
    BlockUpdateFlags::CLIENTS | BlockUpdateFlags::KNOWN_SHAPE
}

fn middle(pos: Pos) -> [f64; 3] {
    pos.map(|n| f64::from(n) + 0.5)
}

/// El nivel durante una colocación, de solo lectura.
struct Seen<'a>(&'a dyn LevelHost);

impl Look for Seen<'_> {
    fn facts(&self) -> BlockStates<'_> {
        self.0.block_states()
    }
    fn state(&self, pos: Pos) -> Option<BlockState> {
        self.0.block_state(pos)
    }
}

/// El nivel durante un aviso de redstone.
struct Written<'a>(&'a mut dyn LevelWriteHost);

impl Look for Written<'_> {
    fn facts(&self) -> BlockStates<'_> {
        self.0.block_states()
    }
    fn state(&self, pos: Pos) -> Option<BlockState> {
        self.0.block_state(pos)
    }
}

impl Act for Written<'_> {
    fn set(&mut self, pos: Pos, state: BlockState) {
        self.0.set_block(pos, state, quiet());
    }
    fn sound(&mut self, name: &str, pos: Pos) {
        self.0.play_sound(name, middle(pos), SoundSource::Blocks.index(), 1.0, 1.0);
    }
}

/// El nivel de un jugador que hace clic, en cualquiera de los dos lados.
struct Shown<'a> {
    host: &'a dyn Host,
    level: LevelRef,
}

impl Look for Shown<'_> {
    fn facts(&self) -> BlockStates<'_> {
        self.host.block_states()
    }
    fn state(&self, pos: Pos) -> Option<BlockState> {
        self.level.block_state(self.host, pos)
    }
}

impl Shown<'_> {
    /// La luz del bloque de `pos`, de 0 a 15.
    fn light(&self, layer: LightLayer, pos: Pos) -> u32 {
        self.level.brightness(self.host, layer, pos).and_then(|light| u32::try_from(light).ok()).unwrap_or(0)
    }
}

/// Lo mismo en el servidor.
struct Served<'a> {
    host: &'a mut dyn ServerHost,
    level: LevelRef,
}

impl Look for Served<'_> {
    fn facts(&self) -> BlockStates<'_> {
        self.host.block_states()
    }
    fn state(&self, pos: Pos) -> Option<BlockState> {
        self.level.block_state(self.host, pos)
    }
}

impl Act for Served<'_> {
    fn set(&mut self, pos: Pos, state: BlockState) {
        // Un error solo puede ser un nivel que ya se cerró.
        let _ = self.level.set_block(self.host, pos, state, quiet());
    }
    fn sound(&mut self, name: &str, pos: Pos) {
        self.level.play_sound(self.host, name, middle(pos), SoundSource::Blocks, 1.0, 1.0);
    }
}

/// Un nivel visto desde las cortinas del color de `block`.
struct Room<'a, L: Look> {
    level: &'a L,
    block: BlockKey,
}

impl<L: Look> World for Room<'_, L> {
    fn curtain(&self, pos: Pos) -> Option<(Curtain, bool)> {
        let state = self.level.state(pos)?;
        Some((read(&self.level.facts(), state)?, state.block() == self.block))
    }
    fn free(&self, pos: Pos) -> bool {
        self.level.state(pos).and_then(|state| self.level.facts().replaceable(state)) == Some(true)
    }
}

// ------------------------------------------------------------------------- abrir y cerrar

/// Un clic que es para una cortina.
struct Clicked {
    level: LevelRef,
    state: BlockState,
    piece: Curtain,
    /// Si en la mano hay otra cortina igual.
    same_in_hand: bool,
}

/// La cortina en la que se hace clic. `None` si no lo es, o si lleva una cortina en la mano y toca
/// un canto: entonces el juego coloca la nueva al lado, como cualquier bloque.
fn clicked(host: &dyn Host, click: &BlockClick<'_>) -> Option<Clicked> {
    let level = host.level(click.dimension.key().id())?;
    let state = level.block_state(host, click.pos)?;
    let facts = host.block_states();
    let piece = read(&facts, state)?;
    let held = click.stack.and_then(|stack| host.item_block(stack.item()));
    let holds_curtain = held.is_some_and(|block| is_curtain(&facts, block));
    if holds_curtain && !piece.facing.is_front_or_back(click.hit.face) {
        return None;
    }
    Some(Clicked { level, state, piece, same_in_hand: held == Some(state.block()) })
}

fn server_click(host: &mut dyn ServerHost, click: &BlockClick<'_>) -> bool {
    let Some(target) = clicked(host, click) else {
        return false;
    };
    if target.same_in_hand && unroll(host, click, &target).is_some() {
        return true;
    }
    let mut level = Served { host, level: target.level };
    let room = Room { level: &level, block: target.state.block() };
    let pieces = curtain::pieces(&room, click.pos, target.piece);
    draw(&mut level, &pieces, click.pos, !target.piece.open);
    true
}

/// Empieza a abrir o a cerrar todas las piezas, con un solo sonido en `pos`.
fn draw(level: &mut impl Act, pieces: &[(Pos, Curtain)], pos: Pos, open: bool) {
    for &(at, piece) in pieces {
        if piece.open != open {
            level.change(at, Curtain { open, moving: true, ..piece });
        }
    }
    level.sound(if open { "cortinas:block.curtain.open" } else { "cortinas:block.curtain.close" }, pos);
}

/// Alarga la cortina hacia abajo con la que el jugador lleva en la mano. `None` si no cabe o no puede.
fn unroll(host: &mut dyn ServerHost, click: &BlockClick<'_>, target: &Clicked) -> Option<()> {
    let block = target.state.block();
    let shown = Shown { host, level: target.level };
    let room = Room { level: &shown, block };
    let pos = curtain::below(&room, click.pos, target.piece)?;
    let new = curtain::join(&room, pos, Curtain { moving: false, powered: false, ..target.piece });
    let state = write(&shown.facts(), target.state, new)?;

    let player = host.player(click.player)?;
    let stack = click.stack?;
    let allowed = player.may_interact(host, pos)?
        && player.may_use_item_at(host, pos, BlockFace::Down, stack)?
        && !player.place_canceled(host, pos, BlockFace::Down, state)?;
    if !allowed {
        return None;
    }
    player.place_block(host, target.level, pos, state, true).ok()?;
    target.level.play_sound(host, "minecraft:block.wool.place", middle(pos), SoundSource::Blocks, 1.0, 0.8);
    if player.has_infinite_materials(host) != Some(true)
        && let Some(living) = host.living(player.entity())
    {
        // Si no se pudiera quitar de la mano, la cortina ya está puesta igualmente.
        let _ = living.set_hand_item(host, click.hand, stack.clone().shrink(1));
    }
    Some(())
}

/// La señal que llega a la pieza de `pos` es ahora `signal`.
fn power(level: &mut impl Act, pos: Pos, signal: bool) {
    let Some(state) = level.state(pos) else {
        return;
    };
    let Some(piece) = level.piece(pos).filter(|piece| piece.powered != signal) else {
        return;
    };
    let room = Room { level: &*level, block: state.block() };
    let pieces = curtain::pieces(&room, pos, piece);
    let open = curtain::power(&pieces, pos, signal);
    level.change(pos, Curtain { powered: signal, ..piece });
    if let Some(open) = open
        && pieces.iter().any(|(_, piece)| piece.open != open)
    {
        let pieces: Vec<_> = pieces
            .into_iter()
            .map(|(at, piece)| (at, if at == pos { Curtain { powered: signal, ..piece } } else { piece }))
            .collect();
        draw(level, &pieces, pos, open);
    }
}

#[cfg(test)]
mod tests {
    use super::COLORS;

    /// Los colores del código y los del guion que escribe los bloques son los mismos.
    #[test]
    fn every_color_has_its_block() {
        let blocks = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("data/cortinas/horizon/block");
        for color in COLORS {
            assert!(blocks.join(format!("{color}_curtain.json")).is_file(), "{color}");
        }
        assert_eq!(std::fs::read_dir(blocks).unwrap().count(), COLORS.len());
    }
}
