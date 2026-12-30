//! La tela en la pantalla de un jugador. La dibuja la entidad de bloque de cada pieza en cada
//! fotograma, y no el mod por su cuenta, porque así también da sombra con los shaders. Cómo queda lo
//! decide `motion.rs`.

use crate::cloth::{self, Face, Fold, Matrix, Patch, Pose, Sheet};
use crate::curtain::{Curtain, Facing, Hang, Pos, World};
use crate::design::{self, Decal, Design, Mask, Print, Spread, Toward, Window};
use crate::motion::{Moment, Shape, Stage};
use crate::quality::{self, Graphics, Level, Tuner};
use crate::touch::{Body, Walker};
use crate::wind::Around;
use crate::{COLORS, Look, Room, Shown, lock, read};
use mod_api::{
    self, BlockEntityCollectComponentsEvent, BlockEntityEvent, BlockEntityOnLoadEvent, BlockEntityPart,
    BlockEntityRenderBoundingBoxEvent, BlockEntitySubmitEvent, BlockEntityUpdateTagEvent,
    BlockEntityViewDistanceEvent, BlockMetadata, BlockPart, BlockSprites, BlockState, ClientHost, Compound,
    Direction, EntityRef, EntityTypeKey, GameMode, Heightmap, Host, HostBlockStates, HostSide, Identifier, KeptModel,
    KeptModelError, LevelRef, LevelSide, LightLayer, ModelPart, ModelPolygon, ModelVertex, PackType, PartOverride,
    PartPose, StateCollision, StatefulBlockEntityEvent,
};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};

/// Hasta dónde se ve la tela, en bloques: más de lo que el juego llega a enseñar.
const SIGHT: f64 = 1024.0;

/// Cada cuánto se busca a quien pueda apartar la tela, en ticks.
const SEEK: f64 = 3.0;

/// Cada cuánto se mira si el juego va bien, en ticks.
const SECOND: u32 = 20;

/// A partir de cuántas veces más alto que ancho va alguien de pie.
const UPRIGHT: f32 = 2.4;

/// Los que no mueven la tela aunque estén en ella: no tienen cuerpo o cuelgan de un bloque.
pub const GHOSTS: [&str; 16] = [
    "area_effect_cloud", "block_display", "end_crystal", "ender_dragon", "evoker_fangs", "experience_orb",
    "glow_item_frame", "interaction", "item_display", "item_frame", "leash_knot", "lightning_bolt", "marker",
    "ominous_item_spawner", "painting", "text_display",
];

/// Los que solo la mueven al pasar: una flecha clavada en la pared no la deja abierta.
pub const DARTS: [&str; 3] = ["arrow", "spectral_arrow", "trident"];

/// Los tipos de entidad que hay que distinguir.
pub struct Kinds {
    pub player: EntityTypeKey,
    pub ghosts: Vec<EntityTypeKey>,
    pub darts: Vec<EntityTypeKey>,
}

/// Alguien que puede apartar la tela.
#[derive(Clone, Copy)]
struct Passer {
    entity: EntityRef,
    player: bool,
    /// Lo que mide, si no cambia de un fotograma a otro.
    size: Option<[f32; 2]>,
    rider: Option<EntityRef>,
}

/// Las piezas de las que se recuerda la luz, como mucho.
const REMEMBERED: usize = 16384;
/// Cuántos dibujos de piezas se guardan preparados.
const PAINTINGS: usize = 4096;

/// Lo que la luz de una pieza puede apartarse de la que le toca, en dieciseisavos de nivel.
const BLEND: u32 = 32;

/// Lo que se hunde en su bloque una cara de la pared dibujada por la cortina, para que la del terreno,
/// mientras estén las dos, quede por delante, y lo que sobresale para tapar la rendija que eso deja en
/// los bordes. En bloques.
const SUNK: f32 = 0.0005;
const OVERLAP: f32 = 0.002;

/// Las caras que lleva cada juego de modelos: todas o, para oscurecerlas aparte, las que miran hacia
/// delante o hacia atrás y las que miran hacia los lados.
const SETS: [fn(&Face) -> bool; 3] = [|_| true, |face| face.normal[0] == 0.0, |face| face.normal[0] != 0.0];

/// Un juego de modelos, en el orden de [`Sheet::index`] y de [`Fold::index`].
struct Models {
    sheets: Vec<KeptModel>,
    folds: Vec<KeptModel>,
}

/// Lo que hace falta para dibujar las cortinas.
#[derive(Default)]
pub struct View {
    pub stage: Stage,
    /// Cuánto se mueve la tela y cómo se elige.
    level: Level,
    tuner: Tuner,
    ticks: u32,
    /// Desde dónde se miraba la última vez que se eligió.
    looked: Option<([f64; 3], [f32; 2])>,
    /// Las piezas sueltas que van en este fotograma, y las que ha llegado a haber en uno.
    loose: usize,
    most: usize,
    /// Los modelos, en el orden de [`SETS`].
    models: Vec<Models>,
    /// Quienes pueden apartar la tela, y cuándo se buscaron.
    passers: Vec<Passer>,
    sought: Option<f64>,
    /// La luz de cada pieza, vista por delante o por detrás, y hasta cuándo vale.
    lights: HashMap<(Pos, bool), (u32, f64)>,
    /// La pieza y el color de cada estado.
    known: HashMap<BlockState, Option<(Curtain, usize)>>,
    /// Lo que enseña cada estado por cada lado, y con qué recursos del juego se preguntó.
    painted: HashMap<BlockState, Option<BlockSprites>>,
    resources: u64,
    /// Los dibujos de las piezas, y dónde pinta cada patrón.
    paintings: HashMap<Pos, Painting>,
    masks: HashMap<String, Option<Mask>>,
}

/// El dibujo de una pieza, ya preparado.
struct Painting {
    /// De dónde sale: los datos de su entidad de bloque y el color de la cortina.
    data: Compound,
    color: usize,
    print: Option<(Window, Print)>,
    /// Lo que se ve de él en la tela extendida y en la recogida, en el extremo izquierdo o en el derecho.
    decals: HashMap<(Option<bool>, usize), Vec<Decal>>,
}

impl View {
    /// Prepara el dibujo de una pieza de color `color` con esos datos. Devuelve si tiene alguno.
    fn prepare(&mut self, host: &dyn ClientHost, pos: Pos, data: &Compound, color: usize) -> bool {
        if design::is_plain(data) {
            return false;
        }
        if let Some(known) = self.paintings.get(&pos)
            && known.color == color
            && known.data == *data
        {
            return known.print.is_some();
        }
        let print = Design::read(data).map(|(design, cell)| (Window::new(cell), self.print(host, &design, color)));
        let is_painted = print.is_some();
        if self.paintings.len() >= PAINTINGS {
            self.paintings.clear();
        }
        self.paintings.insert(pos, Painting { data: data.clone(), color, print, decals: HashMap::new() });
        is_painted
    }

    /// Pinta un dibujo con los patrones que tenga ahora el juego.
    fn print(&mut self, host: &dyn ClientHost, design: &Design, color: usize) -> Print {
        let layers: Vec<(String, usize)> = design.layers().collect();
        if self.masks.len() >= PAINTINGS {
            self.masks.clear();
        }
        for (file, _) in &layers {
            if !self.masks.contains_key(file) {
                let id = Identifier::parse(file).ok();
                let found = id.and_then(|id| host.resource(PackType::ClientResources, &id));
                self.masks.insert(file.clone(), found.and_then(|found| Mask::read(&found)));
            }
        }
        let layers: Vec<(&Mask, usize)> =
            layers.iter().filter_map(|(file, color)| Some((self.masks.get(file)?.as_ref()?, *color))).collect();
        Print::new(color, design.base, &layers)
    }

    /// Pone el dibujo sobre una cara de la pieza. `tints` es lo oscuros que van las caras y los cantos, y
    /// `eye`, desde dónde se mira, para no poner lo que no se ve.
    fn paint(
        &mut self,
        event: &mut BlockEntitySubmitEvent<'_>,
        shape: &Shape,
        (facing, front): (Facing, bool),
        tints: [u32; 2],
        eye: Option<[f32; 3]>,
    ) {
        let Some(Painting { print: Some((window, print)), decals, .. }) = self.paintings.get_mut(&event.pos) else {
            return;
        };
        let (angle, at) = cloth::turn(facing);
        let whole = Pose { part: 0, at, turn: [0.0, angle, 0.0], scale: [1.0; 3] }.matrix();
        let sheet = shape.sheet(front);
        let hem = if sheet.hem { "_hem" } else { "" };
        let mut stick = |sprite: &str, decals: &[Decal], places: &[Matrix]| {
            for decal in decals {
                let corners = decal.corners.map(|corner| cloth::apply(&places[decal.patch], corner).map(|n| n / 16.0));
                if eye.is_none_or(|eye| faces(corners, eye)) {
                    let tint = tints[usize::from(decal.toward != Toward::Viewer)];
                    event.draw.quad(sprite, corners, decal.uv, multiply(decal.color, tint));
                }
            }
        };
        if shape.open() < 1.0 {
            let mut poses = Vec::new();
            sheet.poses(shape, &mut poses);
            let places: Vec<Matrix> = sheet.places(&poses).into_iter().map(|place| cloth::join(whole, place)).collect();
            let seen = decals
                .entry((None, sheet.index()))
                .or_insert_with(|| window.decals(print, &sheet.slabs(), Spread::Flat));
            stick(&format!("cortinas:block/white_curtain{hem}"), seen, &places);
        }
        for (fold, pose) in shape.folds(front) {
            let left = pose.at[0] > 0.0;
            let seen = decals.entry((Some(left), fold.index())).or_insert_with(|| {
                window.decals(print, &fold.slabs(), Spread::Gathered { left, width: fold.width() })
            });
            let place = cloth::join(whole, pose.matrix());
            stick(&format!("cortinas:block/white_curtain_gathered{hem}"), seen, &[place]);
        }
    }

    /// Prepara los modelos de la tela, que valen para todos los colores.
    pub fn keep_models(&mut self, host: &mut dyn ClientHost) {
        if !self.models.is_empty() {
            return;
        }
        let mut models = |set: usize| {
            let mut keep = |name: &str, index: usize, patches: &[Patch]| {
                keep(host, &format!("{name}_{set}_{index}"), patches, SETS[set])
            };
            let sheets = Sheet::all().map(|sheet| keep("sheet", sheet.index(), &sheet.patches())).collect::<Result<_, _>>()?;
            let folds = Fold::all().map(|fold| keep("fold", fold.index(), &[fold.patch()])).collect::<Result<_, _>>()?;
            Ok::<_, KeptModelError>(Models { sheets, folds })
        };
        match (0..SETS.len()).map(&mut models).collect() {
            Ok(models) => self.models = models,
            Err(error) => eprintln!("cortinas: no se puede dibujar la tela: {error:?}"),
        }
    }

    /// Una vez por segundo, elige cuánto se mueve la tela.
    pub fn tune(&mut self, host: &dyn ClientHost) -> Option<Level> {
        self.ticks = (self.ticks + 1) % SECOND;
        // Los ajustes solo se pueden leer dentro de un mundo.
        if self.ticks != 1 || host.client_session().client_level().is_none() {
            return None;
        }
        let options = host.graphics_options();
        let graphics = Graphics {
            particles: options.particles,
            smooth_lighting: options.smooth_lighting,
            entity_distance: options.entity_distance,
            // El tope es no tener límite.
            limit: (options.max_fps < 260).then_some(options.max_fps as f32),
        };
        let looks = host.camera().map(|camera| (camera.position, [camera.yaw, camera.pitch]));
        let pieces = std::mem::take(&mut self.most);
        // Con nadie a los mandos el juego baja el ritmo él solo: eso no es ir lento.
        if std::mem::replace(&mut self.looked, looks) != looks
            && let Some(stats) = host.client_session().client_frame_stats()
        {
            self.tuner.second(graphics, stats.fps, pieces);
        }
        let chosen = host.setting_choice(quality::SETTING).and_then(Level::chosen);
        self.level = chosen.unwrap_or_else(|| self.tuner.level(graphics));
        Some(self.level)
    }

    /// Olvida el nivel que se veía.
    pub fn leave(&mut self) {
        let (models, tuner) = (std::mem::take(&mut self.models), std::mem::take(&mut self.tuner));
        *self = Self { models, tuner, level: self.level, ..Self::default() };
    }

    fn piece(&mut self, host: &dyn Host, state: BlockState) -> Option<(Curtain, usize)> {
        *self.known.entry(state).or_insert_with(|| {
            let facts = host.block_states();
            let name = facts.name(state.block()).unwrap_or_default();
            let color = name.strip_prefix("cortinas:")?.strip_suffix("_curtain")?;
            Some((read(&facts, state)?, COLORS.iter().position(|own| *own == color)?))
        })
    }

    /// Quienes pueden apartar la tela cerca de la cámara, donde se ven en este fotograma.
    fn walkers(&mut self, host: &dyn ClientHost, level: LevelRef, kinds: &Kinds, at: Glance) -> Vec<Walker> {
        if self.level == Level::Minimal {
            self.passers.clear();
            self.sought = None;
            return Vec::new();
        }
        if self.sought.is_none_or(|sought| at.time < sought || at.time >= sought + SEEK) {
            self.sought = Some(at.time);
            self.passers = self.seek(host, level, kinds, at.camera);
        }
        let body = |passer: &Passer, entity: EntityRef, size: Option<[f32; 2]>| {
            let size = size.or_else(|| measure(host, entity))?;
            Some(Body { size, upright: passer.player || size[1] > UPRIGHT * size[0] })
        };
        let walker = |passer: &Passer| {
            let feet = passer.entity.position_at(host, at.partial)?;
            let rider = passer.rider.and_then(|rider| {
                Some((rider.position_at(host, at.partial)?[1], body(passer, rider, None)?))
            });
            Some(Walker { id: passer.entity.id(), feet, body: body(passer, passer.entity, passer.size)?, rider })
        };
        self.passers.iter().filter_map(walker).collect()
    }

    /// Busca a quienes pueden apartar la tela alrededor de `camera`.
    fn seek(&self, host: &dyn ClientHost, level: LevelRef, kinds: &Kinds, camera: [f64; 3]) -> Vec<Passer> {
        let near = f64::from(self.level.reach());
        let found = level.entities_in(host, camera.map(|n| n - near), camera.map(|n| n + near)).unwrap_or_default();
        // Quien mira la partida desde fuera atraviesa la tela sin tocarla. De los demás jugadores
        // solo se sabe si hay alguno así y a quién no se ve.
        let own = host.local_player();
        let listed = host.client_session().client_tab_list().map_or_else(Vec::new, |list| list.entries);
        let watched = listed.iter().any(|listed| listed.game_mode == GameMode::Spectator);
        let mut passers: Vec<(f64, Passer)> = Vec::new();
        for entity in found {
            let Some(at) = entity.position(host) else {
                continue;
            };
            // Lo que va deprisa, como una flecha, llega antes de que se vuelva a mirar.
            let ahead = |time: f64| {
                let speed = entity.velocity(host).unwrap_or_default();
                std::array::from_fn(|n| at[n] + time * speed[n])
            };
            if !self.stage.is_near(at) && ![4.0, 8.0].into_iter().any(|time| self.stage.is_near(ahead(time))) {
                continue;
            }
            let Some(kind) = entity.kind(host) else {
                continue;
            };
            let player = kind == kinds.player;
            let watches = player
                && match own.filter(|own| own.entity() == entity) {
                    Some(own) => own.is_spectator(host) == Some(true),
                    None => watched && entity.is_invisible(host) == Some(true),
                };
            let stuck = || {
                let before = entity.previous_position(host).unwrap_or(at);
                (0..3).all(|n| (at[n] - before[n]).abs() < 0.01)
            };
            if watches || kinds.ghosts.contains(&kind) || (kinds.darts.contains(&kind) && stuck()) {
                continue;
            }
            // Quien va montado pasa a la vez que su montura.
            if let Some(mount) = entity.vehicle(host)
                && let Some((_, mount)) = passers.iter_mut().find(|(_, other)| other.entity == mount)
            {
                mount.rider = Some(entity);
                continue;
            }
            let size = if player { None } else { measure(host, entity) };
            let away: f64 = (0..3).map(|n| (at[n] - camera[n]).powi(2)).sum();
            passers.push((if player { 0.0 } else { away }, Passer { entity, player, size, rider: None }));
        }
        passers.sort_by(|a, b| a.0.total_cmp(&b.0));
        let players = passers.iter().take_while(|(_, passer)| passer.player).count();
        passers.truncate(players + self.level.crowd());
        passers.into_iter().map(|(_, passer)| passer).collect()
    }

    /// La luz de la pieza de `pos`, vista por delante o por detrás. Una cara no puede ir de una luz a
    /// otra, y entre dos piezas se vería el corte: las de una misma columna llevan la de en medio.
    fn light(&mut self, level: &Shown<'_>, pos: Pos, piece: Curtain, front: bool, open: bool, time: f64) -> u32 {
        if let Some((light, until)) = self.lights.get(&(pos, front))
            && time < *until
            && !open
        {
            return *light;
        }
        let at = |pos| [LightLayer::Block, LightLayer::Sky].map(|layer| level.light(layer, pos));
        let side = if front { piece.facing } else { piece.facing.opposite() };
        let lit = |pos: Pos| match piece.hang {
            // Mientras se abre, la que le llega de los dos lados.
            Hang::Center if open => {
                let (own, beside) = (at(pos), at(side.step(pos)));
                [0, 1].map(|n| own[n].max(beside[n].saturating_sub(1)))
            }
            Hang::Wall if front => at(pos),
            // Dentro del bloque no hay luz: cada cara tiene la de su lado.
            _ => at(side.step(pos)),
        };
        let own = lit(pos);
        let column: Vec<(u32, [u32; 2])> =
            self.stage.column(pos).map(|other| (other[1].abs_diff(pos[1]), lit(other))).collect();
        let [block, sky] = [0, 1].map(|n| {
            // De un bloque al siguiente cambia un nivel como mucho: si es más, hay algo en medio.
            let alike = column.iter().filter(|(steps, light)| light[n].abs_diff(own[n]) <= *steps);
            let (sum, count) = alike.fold((0, 0), |(sum, count), (_, light)| (sum + 16 * light[n], count + 1));
            // Si la cortina no se ha medido, solo se sabe la suya.
            let middle = if count > 0 { sum / count } else { 16 * own[n] };
            middle.clamp((16 * own[n]).saturating_sub(BLEND), 16 * own[n] + BLEND)
        });
        let light = sky | (block << 8);
        if self.lights.len() > REMEMBERED {
            self.lights.clear();
        }
        // Que no se miren todas en el mismo fotograma.
        let spread = f64::from((pos[0] * 7 + pos[1] * 3 + pos[2] * 5).rem_euclid(8)) / 8.0;
        self.lights.insert((pos, front), (light, time + self.level.lit() * (0.6 + 0.4 * spread)));
        light
    }

    /// Dibuja la cara del bloque de al lado que da a la pieza de `pos`, la que mira hacia `toward`. El
    /// juego la quita del terreno porque una cortina cerrada, para cortar la luz, dice que la tapa
    /// entera: con la tela quieta no se nota, pero al levantarse se vería a través de la pared.
    fn wall(&mut self, host: &dyn ClientHost, level: &Shown<'_>, event: &mut BlockEntitySubmitEvent<'_>, side: Wall) {
        let pos = side.toward.opposite().step(event.pos);
        let Some(state) = level.state(pos) else {
            return;
        };
        let painted = self.painted.entry(state).or_insert_with(|| host.block_sprites(&[state]).pop().flatten());
        let Some(painted) = painted else {
            return;
        };
        let direction = match side.toward {
            Facing::North => Direction::North,
            Facing::East => Direction::East,
            Facing::South => Direction::South,
            Facing::West => Direction::West,
        };
        let normal = side.toward.normal();
        let across = if normal[0] == 0 { 0 } else { 2 };
        for face in &painted.sides[direction as usize] {
            // Las de dentro del bloque siguen en el terreno. Y los shaders pintan opaco lo que dibuja una
            // entidad de bloque: mejor que al vidrio de color le falte el tinte.
            if face.inset > 0.0 || (face.translucent && side.shaders) {
                continue;
            }
            let (mut from, mut to) = ([0.0, face.rect[1], 0.0], [1.0, face.rect[3], 1.0]);
            (from[across], to[across]) = (face.rect[0], face.rect[2]);
            let Some((corners, uv)) = face.quad_on(direction, from, to) else {
                continue;
            };
            let corners = corners.map(|mut corner| {
                for n in [across, 1] {
                    if face.translucent {
                        // Lo que sobresaliera se vería dos veces.
                    } else if corner[n] <= 0.0 {
                        corner[n] -= OVERLAP;
                    } else if corner[n] >= 1.0 {
                        corner[n] += OVERLAP;
                    }
                }
                // Del sitio de su bloque al de la cortina.
                std::array::from_fn(|n| corner[n] - normal[n] as f32 * (1.0 + SUNK))
            });
            let own = face.tint.as_ref().and_then(|_| host.block_tint_color(state, face.tint_index, pos));
            event.draw.quad(&face.texture, corners, uv, own.map_or(side.tint, |own| multiply(own, side.tint)));
        }
    }
}

/// El ancho y el alto de `entity`, en bloques.
fn measure(host: &dyn ClientHost, entity: EntityRef) -> Option<[f32; 2]> {
    let [low, high] = entity.bounding_box(host)?;
    Some([0, 1].map(|n| (high[n] - low[n]) as f32))
}

/// Un lado de una cortina que tapa entera la cara del bloque que toca.
#[derive(Clone, Copy)]
struct Wall {
    /// Hacia dónde mira esa cara.
    toward: Facing,
    /// El color por el que se multiplica, 0xRRGGBB, y si la pintan unos shaders.
    tint: u32,
    shaders: bool,
}

/// Si una cara se ve desde `eye`.
fn faces(corners: [[f32; 3]; 4], eye: [f32; 3]) -> bool {
    let to = |n: usize| [0, 1, 2].map(|k| corners[n][k] - corners[0][k]);
    let ([a, b, c], [d, e, f]) = (to(1), to(2));
    let normal = [b * f - c * e, c * d - a * f, a * e - b * d];
    (0..3).map(|k| normal[k] * (eye[k] - corners[0][k])).sum::<f32>() > 0.0
}

/// El producto de dos colores, 0xRRGGBB.
fn multiply(a: u32, b: u32) -> u32 {
    [16, 8, 0].iter().map(|n| (((a >> n) & 0xFF) * ((b >> n) & 0xFF) / 0xFF) << n).sum()
}

/// Desde dónde y cuándo se mira.
#[derive(Clone, Copy)]
struct Glance {
    camera: [f64; 3],
    time: f64,
    partial: f32,
}

/// Le da al juego el modelo `name`, con las caras de `patches` que cumplen `shown`.
fn keep(
    host: &mut dyn ClientHost,
    name: &str,
    patches: &[Patch],
    shown: fn(&Face) -> bool,
) -> Result<KeptModel, KeptModelError> {
    let mut children = Vec::new();
    for (n, patch) in patches.iter().enumerate() {
        let [x, y, z] = patch.origin;
        let polygons = patch.faces.iter().filter(|face| shown(face)).map(|face| {
            let vertex = |k: usize| ModelVertex::new(face.corners[k], face.uv[k][0], face.uv[k][1]);
            ModelPolygon::new([vertex(0), vertex(1), vertex(2), vertex(3)], face.normal)
        });
        let polygons = polygons.collect();
        let part = if patch.leans {
            let inner = ModelPart::new(polygons, Vec::new(), PartPose::ZERO);
            ModelPart::new(Vec::new(), vec![("inner".to_owned(), inner)], PartPose::offset(x, y, z))
        } else {
            ModelPart::new(polygons, Vec::new(), PartPose::offset(x, y, z))
        };
        children.push((n.to_string(), part));
    }
    let id = Identifier::parse(&format!("cortinas:{name}")).expect("es un nombre válido");
    host.keep_model(&id, &ModelPart::new(Vec::new(), children, PartPose::ZERO))
}

fn pose(pose: &Pose) -> PartOverride {
    let mut part = PartPose::offset(pose.at[0], pose.at[1], pose.at[2]);
    [part.x_rot, part.y_rot, part.z_rot] = pose.turn;
    [part.x_scale, part.y_scale, part.z_scale] = pose.scale;
    PartOverride::new(pose.part as u32, part, true)
}

/// Lo que hay alrededor de una cortina, visto por el cliente.
struct Outlook<'a> {
    host: &'a dyn ClientHost,
    room: Room<'a, Shown<'a>>,
}

impl World for Outlook<'_> {
    fn curtain(&self, pos: Pos) -> Option<(Curtain, bool)> {
        self.room.curtain(pos)
    }
    fn free(&self, pos: Pos) -> bool {
        self.room.free(pos)
    }
}

impl Around for Outlook<'_> {
    fn stops(&self, pos: Pos, facing: Facing) -> bool {
        let level = self.room.level;
        let Some(StateCollision::Fixed(boxes)) = level.state(pos).and_then(|state| level.facts().collision(state))
        else {
            return false;
        };
        // Lo que tapa de su lado, visto de frente.
        let across = if facing.normal()[0] == 0 { 0 } else { 2 };
        boxes.iter().map(|b| (b[across + 3] - b[across]) * (b[4] - b[1])).sum::<f64>() > 0.8
    }

    fn is_outside(&self, pos: Pos) -> bool {
        let heights = self.host.client_surface_heights(&[(pos[0], pos[2])], Heightmap::MotionBlockingNoLeaves);
        heights.is_ok_and(|heights| heights.first().copied().flatten().is_some_and(|height| height <= pos[1]))
    }
}

/// La entidad de bloque de las cortinas. No guarda nada: solo está para dibujarlas.
pub struct ClothPart {
    pub view: Arc<Mutex<View>>,
    pub kinds: Kinds,
}

#[mod_api::horizon_part]
impl BlockPart for ClothPart {}

#[mod_api::horizon_part]
impl BlockEntityPart for ClothPart {
    fn stateful_block_entity(&self, _: &dyn Host, event: &mut StatefulBlockEntityEvent<'_>) {
        event.stateful = true;
    }

    fn block_entity(&self, _: LevelSide, _: &mut BlockEntityEvent<'_>) -> Option<Compound> {
        Some(Compound::default())
    }

    /// El dibujo, para quien la ve. Va también cuando no hay, por si antes lo había.
    fn block_entity_update_tag(&self, event: &mut BlockEntityUpdateTagEvent<'_>) -> Option<Compound> {
        let design = Design::read(&event.entity.nbt);
        Some(Design::write(design.as_ref().map(|(design, cell)| (design, *cell))))
    }

    /// Y para el objeto que suelta al romperla o que se coge con el botón de en medio.
    fn block_entity_collect_components(&self, event: &mut BlockEntityCollectComponentsEvent<'_>) -> Option<Compound> {
        Some(Design::read(&event.entity.nbt)?.0.components())
    }

    /// Una pieza que aparece, sola o con todo su terreno: la cortina puede haber crecido.
    fn block_entity_on_load(&self, host: HostSide<'_>, event: &mut BlockEntityOnLoadEvent) {
        if let HostSide::Client(_) = host {
            lock(&self.view).stage.disturb(event.pos);
        }
    }

    fn block_entity_view_distance(&self, _: &dyn ClientHost, event: &mut BlockEntityViewDistanceEvent<'_>) {
        event.distance = SIGHT;
    }

    /// Con shaders, la tela que queda fuera de la pantalla sigue dando sombra en lo que se ve.
    fn block_entity_render_bounding_box(
        &self,
        host: &dyn ClientHost,
        event: &mut BlockEntityRenderBoundingBoxEvent<'_>,
    ) {
        let moves = lock(&self.view).piece(host, event.state).is_some_and(|(piece, _)| piece.moving);
        if moves && host.shader_pack_active() {
            let end = f32::INFINITY;
            *event.bounds = [-end, -end, -end, end, end, end];
        }
    }

    fn block_entity_submit(&self, host: &dyn ClientHost, event: &mut BlockEntitySubmitEvent<'_>) {
        let mut view = lock(&self.view);
        let view = &mut *view;
        let Some((piece, color)) = view.piece(host, event.state) else {
            return;
        };
        let (Some(camera), Some(level)) = (host.camera(), host.client_session().client_level()) else {
            return;
        };
        let glance = Glance { camera: camera.position, time: event.draw.animation_time(), partial: event.draw.partial() };
        if view.stage.is_new(glance.time) {
            let walkers = view.walkers(host, level, &self.kinds, glance);
            let (rain, thunder) = level.weather(host).unwrap_or_default();
            let now = event.draw.game_time() as f64 + f64::from(glance.partial);
            let (Glance { time, camera, .. }, sight) = (glance, view.level.sight());
            view.stage.advance(Moment { time, now, camera, sight, rain, thunder }, &walkers);
            view.most = view.most.max(std::mem::take(&mut view.loose));
            let resources = host.block_sprites_version();
            if view.resources != resources {
                view.resources = resources;
                view.painted.clear();
                view.paintings.clear();
                view.masks.clear();
            }
        }
        let pos = event.pos;
        let is_painted = view.prepare(host, pos, &event.entity.nbt, color);
        // Si no se mueve, la tela está en la malla del bloque: aquí solo va el dibujo.
        let loose = view.stage.draws(pos, piece);
        if !loose && !is_painted {
            // No hay que volver a preguntar hasta que cambie.
            event.draw.keep();
            return;
        }

        let level = Shown { host, level };
        let around = Outlook { host, room: Room { level: &level, block: event.state.block() } };
        let shape =
            if loose { view.stage.shape(pos, piece, &around) } else { view.stage.still(pos, piece, &around) };
        let Some(shape) = shape else {
            return;
        };
        // Si la tela no se mueve más que al abrirse, vale lo mismo hasta que cambie el bloque o su luz. La
        // de una que cuelga en medio no se la da su bloque, que está a oscuras.
        let is_calm = view.level == Level::Minimal && !piece.open && shape.open() <= 0.0 && shape.is_still();
        let kept = piece.hang == Hang::Wall && (!loose || is_calm);
        view.loose += usize::from(loose && !kept);
        // Se dibujan solo las caras que dan a la cámara.
        let depth = cloth::along(piece.facing, glance.camera)[1] - cloth::corner(piece.facing, pos)[1];
        let front = depth < f64::from(cloth::axis(piece.hang));
        let sides = if kept { vec![true, false] } else { vec![front] };
        // Los shaders oscurecen cada cara a su manera; sin ellos, como las del bloque.
        event.draw.set_shade(false);
        let shaders = host.shader_pack_active();
        let tints: &[(usize, u32)] = match piece.facing {
            _ if shaders => &[(0, 0xFF_FFFF)],
            Facing::North | Facing::South => &[(1, 0xCC_CCCC), (2, 0x66_6666)],
            Facing::East | Facing::West => &[(1, 0x99_9999), (2, 0x88_8888)],
        };

        // Tapa siempre el bloque de detrás y, si cuelga en medio del suyo, también el de delante. Cada cara
        // se ve solo desde el lado de la cortina, y lleva la luz de ese lado.
        let mut walls = Vec::new();
        if loose && (kept || depth < 16.0) {
            walls.push(piece.facing);
        }
        if loose && depth > 0.0 && piece.hang == Hang::Center {
            walls.push(piece.facing.opposite());
        }
        for toward in walls {
            let light = view.light(&level, pos, piece, toward == piece.facing, shape.open() > 0.0, glance.time);
            event.draw.set_light(light);
            view.wall(host, &level, event, Wall { toward, tint: tints[0].1, shaders });
        }

        let (angle, by) = cloth::turn(piece.facing);
        let mut whole = PartPose::offset(by[0], by[1], by[2]);
        whole.y_rot = angle;
        let eye = (!kept).then(|| [0, 1, 2].map(|n| (glance.camera[n] - f64::from(pos[n])) as f32));
        for front in sides {
            let light = view.light(&level, pos, piece, front, shape.open() > 0.0, glance.time);
            event.draw.set_light(light);
            if is_painted {
                let tints = [tints[0].1, tints[tints.len() - 1].1];
                view.paint(event, &shape, (piece.facing, front), tints, eye);
            }
            if !loose {
                continue;
            }
            let mut parts = vec![PartOverride::new(0, whole, true)];
            let sheet = shape.sheet(front);
            if !shape.is_still() {
                let mut poses = Vec::new();
                sheet.poses(&shape, &mut poses);
                parts.extend(poses.iter().map(pose));
            }
            let sprite = |kind: &str, hem: bool| {
                format!("cortinas:block/{}_curtain{kind}{}", COLORS[color], if hem { "_hem" } else { "" })
            };
            let (extended, gathered) = (sprite("", sheet.hem), sprite("_gathered", sheet.hem));
            let folds: Vec<_> = shape.folds(front).collect();
            for (set, tint) in tints {
                let Some(models) = view.models.get(*set) else {
                    return;
                };
                event.draw.kept_model(models.sheets[sheet.index()], &parts, &extended, *tint);
                for (fold, at) in &folds {
                    let parts = [PartOverride::new(0, whole, true), pose(at)];
                    event.draw.kept_model(models.folds[fold.index()], &parts, &gathered, *tint);
                }
            }
        }
        if kept {
            event.draw.keep();
        }
    }
}
