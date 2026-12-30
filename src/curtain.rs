//! Qué es una cortina y cómo se comporta, sin el juego detrás.
//!
//! Cada bloque es una pieza. Las piezas vecinas del mismo color que miran al mismo sitio y
//! cuelgan igual forman una sola cortina. Izquierda y derecha son las de quien la mira de frente.

use std::collections::BTreeSet;

pub type Pos = [i32; 3];

/// Piezas que mueve como mucho un clic o un cambio de redstone (32 x 16 bloques).
pub const MAX_PIECES: usize = 512;

/// Bloques que baja como mucho al alargarla con otra cortina en la mano.
const MAX_DROP: usize = 32;

/// Hacia dónde da el frente de la tela.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Facing {
    North,
    East,
    South,
    West,
}

impl Facing {
    pub const ALL: [Self; 4] = [Self::North, Self::East, Self::South, Self::West];

    pub fn name(self) -> &'static str {
        match self {
            Self::North => "north",
            Self::East => "east",
            Self::South => "south",
            Self::West => "west",
        }
    }

    pub fn parse(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|facing| facing.name() == name)
    }

    /// El que mira un jugador con ese giro de cabeza (0 es el sur, 90 el oeste).
    pub fn from_yaw(yaw: f32) -> Self {
        match (yaw / 90.0 + 0.5).floor() as i64 & 3 {
            0 => Self::South,
            1 => Self::West,
            2 => Self::North,
            _ => Self::East,
        }
    }

    /// `quarters` cuartos de vuelta en sentido horario, vistos desde arriba.
    pub fn turned(self, quarters: u8) -> Self {
        (0..quarters % 4).fold(self, |facing, _| match facing {
            Self::North => Self::East,
            Self::East => Self::South,
            Self::South => Self::West,
            Self::West => Self::North,
        })
    }

    pub fn opposite(self) -> Self {
        self.turned(2)
    }

    pub fn normal(self) -> Pos {
        match self {
            Self::North => [0, 0, -1],
            Self::East => [1, 0, 0],
            Self::South => [0, 0, 1],
            Self::West => [-1, 0, 0],
        }
    }

    pub fn step(self, pos: Pos) -> Pos {
        add(pos, self.normal())
    }

    /// Si `normal` sale de la tela por delante o por detrás, y no por un canto.
    pub fn is_front_or_back(self, normal: Pos) -> bool {
        normal == self.normal() || normal == self.opposite().normal()
    }
}

fn add(a: Pos, b: Pos) -> Pos {
    [a[0].wrapping_add(b[0]), a[1].wrapping_add(b[1]), a[2].wrapping_add(b[2])]
}

/// Los cuatro cantos por los que se une una pieza a otra.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Edge {
    Up,
    Down,
    Left,
    Right,
}

impl Edge {
    pub const ALL: [Self; 4] = [Self::Up, Self::Down, Self::Left, Self::Right];

    pub fn normal(self, facing: Facing) -> Pos {
        match self {
            Self::Up => [0, 1, 0],
            Self::Down => [0, -1, 0],
            Self::Left => facing.turned(1).normal(),
            Self::Right => facing.turned(3).normal(),
        }
    }

    pub fn step(self, facing: Facing, pos: Pos) -> Pos {
        add(pos, self.normal(facing))
    }
}

/// Pegada a lo que tiene detrás (una pared, una ventana) o en medio del hueco.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hang {
    Wall,
    Center,
}

impl Hang {
    pub fn name(self) -> &'static str {
        match self {
            Self::Wall => "wall",
            Self::Center => "center",
        }
    }

    pub fn parse(name: &str) -> Option<Self> {
        [Self::Wall, Self::Center].into_iter().find(|hang| hang.name() == name)
    }
}

/// Una pieza de cortina.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Curtain {
    pub facing: Facing,
    pub hang: Hang,
    pub open: bool,
    /// Si la tela aún se está deslizando hacia como dice `open`.
    pub moving: bool,
    pub powered: bool,
    /// Si sigue por cada canto, en el orden de [`Edge::ALL`].
    pub links: [bool; 4],
}

impl Curtain {
    /// Las propiedades del estado del bloque, con el nombre que tienen en su JSON.
    pub fn properties(self) -> [(&'static str, &'static str); 7] {
        [
            ("facing", self.facing.name()),
            ("hang", self.hang.name()),
            ("open", flag(self.open)),
            ("moving", flag(self.moving)),
            ("powered", flag(self.powered)),
            ("row", self.row()),
            ("side", self.side()),
        ]
    }

    /// En qué parte de su columna está.
    pub fn row(self) -> &'static str {
        match (self.links[0], self.links[1]) {
            (false, false) => "single",
            (false, true) => "top",
            (true, true) => "middle",
            (true, false) => "bottom",
        }
    }

    fn side(self) -> &'static str {
        match (self.links[2], self.links[3]) {
            (false, false) => "single",
            (false, true) => "left",
            (true, true) => "middle",
            (true, false) => "right",
        }
    }

    /// Lee las propiedades de un estado; `None` si falta alguna o no se entiende.
    pub fn read(visit: impl FnOnce(&mut dyn FnMut(&str, &str))) -> Option<Self> {
        let (mut facing, mut hang, mut row, mut side) = (None, None, None, None);
        let (mut open, mut moving, mut powered) = (None, None, None);
        visit(&mut |name, value| match name {
            "facing" => facing = Facing::parse(value),
            "hang" => hang = Hang::parse(value),
            "open" => open = parse_flag(value),
            "moving" => moving = parse_flag(value),
            "powered" => powered = parse_flag(value),
            "row" => {
                row = match value {
                    "single" => Some((false, false)),
                    "top" => Some((false, true)),
                    "middle" => Some((true, true)),
                    "bottom" => Some((true, false)),
                    _ => None,
                }
            }
            "side" => {
                side = match value {
                    "single" => Some((false, false)),
                    "left" => Some((false, true)),
                    "middle" => Some((true, true)),
                    "right" => Some((true, false)),
                    _ => None,
                }
            }
            _ => {}
        });
        let ((up, down), (left, right)) = (row?, side?);
        Some(Self {
            facing: facing?,
            hang: hang?,
            open: open?,
            moving: moving?,
            powered: powered?,
            links: [up, down, left, right],
        })
    }

    /// Si dos piezas vecinas del mismo color son la misma cortina.
    pub fn joins(self, other: Self) -> bool {
        self.facing == other.facing && self.hang == other.hang
    }

    pub fn linked(mut self, edge: Edge, joined: bool) -> Self {
        self.links[edge as usize] = joined;
        self
    }

    /// Cómo queda al cambiar lo que tiene en `edge`. `None` si se cae: colgaba de la pieza de
    /// arriba, que ya no está.
    pub fn after(self, edge: Edge, joined: bool) -> Option<Self> {
        let hung = self.links[Edge::Up as usize];
        (edge != Edge::Up || joined || !hung).then(|| self.linked(edge, joined))
    }

    /// El canto que da hacia `normal`; `None` por delante y por detrás.
    pub fn edge(self, normal: Pos) -> Option<Edge> {
        Edge::ALL.into_iter().find(|edge| edge.normal(self.facing) == normal)
    }

    /// Vista en un espejo: cambia de mano y, si el espejo está enfrente, de cara.
    pub fn mirrored(mut self, swaps_north_south: bool) -> Self {
        let faces_north_south = matches!(self.facing, Facing::North | Facing::South);
        if faces_north_south == swaps_north_south {
            self.facing = self.facing.opposite();
        }
        self.links.swap(2, 3);
        self
    }
}

fn flag(on: bool) -> &'static str {
    if on { "true" } else { "false" }
}

fn parse_flag(value: &str) -> Option<bool> {
    match value {
        "true" => Some(true),
        "false" => Some(false),
        _ => None,
    }
}

/// Lo que hace falta saber del mundo para decidir.
pub trait World {
    /// La cortina que hay en `pos` y si es del color del que se trata.
    fn curtain(&self, pos: Pos) -> Option<(Curtain, bool)>;
    /// Si en `pos` cabe un bloque nuevo: aire, hierba, agua...
    fn free(&self, pos: Pos) -> bool;
}

/// Un intento de colocar una cortina.
#[derive(Clone, Copy, Debug)]
pub struct Placement {
    /// Donde va a quedar.
    pub pos: Pos,
    /// El bloque en el que se hizo clic.
    pub clicked: Pos,
    /// La cara en la que se hizo clic; `None` para el suelo y el techo.
    pub face: Option<Facing>,
    /// Hacia dónde mira quien la coloca.
    pub look: Facing,
}

/// Cómo queda una cortina recién colocada.
pub fn place(world: &impl World, at: Placement) -> Curtain {
    let facing = placed_facing(world, at);
    let neighbour = |same: bool| {
        Edge::ALL
            .into_iter()
            .filter_map(|edge| world.curtain(edge.step(facing, at.pos)))
            .find(|(curtain, own)| curtain.facing == facing && (*own || !same))
            .map(|(curtain, _)| curtain)
    };
    let own = neighbour(true);
    let hang = match own.or_else(|| neighbour(false)) {
        Some(curtain) => curtain.hang,
        None if world.free(facing.opposite().step(at.pos)) => Hang::Center,
        None => Hang::Wall,
    };
    let new = Curtain {
        facing,
        hang,
        open: own.is_some_and(|curtain| curtain.open),
        moving: false,
        powered: false,
        links: [false; 4],
    };
    join(world, at.pos, new)
}

/// `curtain` unida a las piezas que ya tiene alrededor de `pos`.
pub fn join(world: &impl World, pos: Pos, curtain: Curtain) -> Curtain {
    Edge::ALL.into_iter().fold(curtain, |piece, edge| {
        let beside = world.curtain(edge.step(curtain.facing, pos));
        piece.linked(edge, beside.is_some_and(|(other, own)| own && curtain.joins(other)))
    })
}

fn placed_facing(world: &impl World, at: Placement) -> Facing {
    let toward_player = at.look.opposite();
    // Contra otra cortina: sigue la suya.
    if let Some((curtain, _)) = world.curtain(at.clicked)
        && at.clicked != at.pos
    {
        return curtain.facing;
    }
    // De frente a una pared o a una ventana.
    if let Some(face) = at.face
        && (face == at.look || face == toward_player)
    {
        return face;
    }
    // Junto a otra cortina, en su mismo plano.
    let above_or_below = [[0, 1, 0], [0, -1, 0]].into_iter().find_map(|step| world.curtain(add(at.pos, step)));
    let beside = || {
        Facing::ALL.into_iter().find_map(|side| {
            world
                .curtain(side.step(at.pos))
                .filter(|(curtain, _)| !curtain.facing.is_front_or_back(side.normal()))
        })
    };
    if let Some((curtain, _)) = above_or_below.or_else(beside) {
        return curtain.facing;
    }
    match at.face {
        // Una pared vista de lado, salvo que sea el marco de una puerta o de un hueco: ahí
        // la cortina cruza el paso.
        Some(face) => {
            let doorway = world.free(at.look.step(at.clicked)) && world.free(toward_player.step(at.clicked));
            if doorway { toward_player } else { face }
        }
        None => toward_player,
    }
}

/// Todas las piezas de la cortina a la que pertenece `start`.
pub fn pieces(world: &impl World, start: Pos, first: Curtain) -> Vec<(Pos, Curtain)> {
    let mut seen = BTreeSet::from([start]);
    let mut found = vec![(start, first)];
    let mut next = 0;
    while let Some(&(pos, curtain)) = found.get(next) {
        next += 1;
        for piece in beside(world, pos, curtain) {
            if found.len() >= MAX_PIECES {
                return found;
            }
            if seen.insert(piece.0) {
                found.push(piece);
            }
        }
    }
    found
}

/// Las piezas a las que está unida la de `pos`: la de encima, la de debajo y las de los lados.
pub fn beside(world: &impl World, pos: Pos, curtain: Curtain) -> impl Iterator<Item = (Pos, Curtain)> {
    Edge::ALL.into_iter().filter_map(move |edge| {
        let pos = edge.step(curtain.facing, pos);
        world.curtain(pos).filter(|(other, same)| *same && curtain.joins(*other)).map(|(other, _)| (pos, other))
    })
}

/// El primer hueco bajo la columna de `start`, si la cortina puede alargarse hasta él.
pub fn below(world: &impl World, start: Pos, curtain: Curtain) -> Option<Pos> {
    let mut pos = start;
    for _ in 0..MAX_DROP {
        pos = add(pos, [0, -1, 0]);
        match world.curtain(pos) {
            Some((other, true)) if curtain.joins(other) => {}
            Some(_) => return None,
            None => return world.free(pos).then_some(pos),
        }
    }
    None
}

/// Cómo debe quedar la cortina entera cuando la señal que llega a `pos` pasa a ser `signal`:
/// abierta con la primera pieza que recibe corriente, cerrada con la última que la pierde y
/// `None` si no cambia nada para el conjunto.
pub fn power(pieces: &[(Pos, Curtain)], pos: Pos, signal: bool) -> Option<bool> {
    let others = pieces.iter().any(|(at, piece)| *at != pos && piece.powered);
    let before = pieces.iter().any(|(at, piece)| *at == pos && piece.powered);
    (!others && before != signal).then_some(signal)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::{HashMap, HashSet};

    #[derive(Default)]
    struct Room {
        solid: HashSet<Pos>,
        curtains: HashMap<Pos, (Curtain, bool)>,
    }

    impl World for Room {
        fn curtain(&self, pos: Pos) -> Option<(Curtain, bool)> {
            self.curtains.get(&pos).copied()
        }
        fn free(&self, pos: Pos) -> bool {
            !self.solid.contains(&pos) && !self.curtains.contains_key(&pos)
        }
    }

    impl Room {
        fn solid(blocks: impl IntoIterator<Item = Pos>) -> Self {
            Self { solid: blocks.into_iter().collect(), ..Self::default() }
        }
        /// Coloca una cortina y une a sus vecinas, como hace el juego.
        fn hang(&mut self, at: Placement) -> Curtain {
            let new = place(self, at);
            self.curtains.insert(at.pos, (new, true));
            for edge in Edge::ALL {
                let beside = edge.step(new.facing, at.pos);
                if let Some((other, true)) = self.curtain(beside) {
                    let joined = join(self, beside, other);
                    self.curtains.insert(beside, (joined, true));
                }
            }
            new
        }
        fn properties(&self, pos: Pos) -> HashMap<&'static str, &'static str> {
            self.curtains[&pos].0.properties().into_iter().collect()
        }
    }

    fn piece(facing: Facing, hang: Hang) -> Curtain {
        Curtain { facing, hang, open: false, moving: false, powered: false, links: [false; 4] }
    }

    fn on_wall(pos: Pos, look: Facing) -> Placement {
        Placement { pos, clicked: look.step(pos), face: Some(look.opposite()), look }
    }

    /// Una pared al norte, en z = -1, de `width` x `height`.
    fn wall(width: i32, height: i32) -> Room {
        Room::solid((0..width).flat_map(|x| (0..height).map(move |y| [x, y, -1])))
    }

    #[test]
    fn yaw_is_read_as_the_game_does() {
        for (yaw, look) in [
            (0.0, Facing::South),
            (44.9, Facing::South),
            (45.0, Facing::West),
            (90.0, Facing::West),
            (180.0, Facing::North),
            (-180.0, Facing::North),
            (-90.0, Facing::East),
            (270.0, Facing::East),
            (359.0, Facing::South),
            (-45.1, Facing::East),
        ] {
            assert_eq!(Facing::from_yaw(yaw), look, "{yaw}");
        }
        assert_eq!(Facing::from_yaw(f32::NAN), Facing::South);
    }

    #[test]
    fn left_and_right_are_those_of_who_looks_at_the_front() {
        // Quien mira una cortina que da al norte mira al sur: el este queda a su izquierda.
        assert_eq!(Edge::Left.normal(Facing::North), [1, 0, 0]);
        assert_eq!(Edge::Right.normal(Facing::North), [-1, 0, 0]);
        assert_eq!(Edge::Left.normal(Facing::East), [0, 0, 1]);
        for facing in Facing::ALL {
            for edge in Edge::ALL {
                assert_eq!(piece(facing, Hang::Wall).edge(edge.normal(facing)), Some(edge));
            }
            assert_eq!(piece(facing, Hang::Wall).edge(facing.normal()), None);
        }
    }

    #[test]
    fn every_state_is_read_back() {
        for facing in Facing::ALL {
            for hang in [Hang::Wall, Hang::Center] {
                for bits in 0..128u32 {
                    let bit = |n: u32| bits >> n & 1 == 1;
                    let curtain = Curtain {
                        facing,
                        hang,
                        open: bit(0),
                        powered: bit(1),
                        links: [bit(2), bit(3), bit(4), bit(5)],
                        moving: bit(6),
                    };
                    let read = Curtain::read(|visit| {
                        for (name, value) in curtain.properties() {
                            visit(name, value);
                        }
                    });
                    assert_eq!(read, Some(curtain));
                }
            }
        }
        assert_eq!(Curtain::read(|visit| visit("facing", "north")), None);
        assert_eq!(Curtain::read(|_| {}), None);
    }

    #[test]
    fn a_window_curtain_hangs_against_the_wall_and_joins() {
        let mut room = wall(3, 2);
        for x in 0..3 {
            for y in [1, 0] {
                let new = room.hang(on_wall([x, y, 0], Facing::North));
                assert_eq!((new.facing, new.hang, new.open), (Facing::South, Hang::Wall, false));
            }
        }
        // Mira al sur: su izquierda es el oeste, x = 0.
        for (pos, row, side) in [
            ([0, 1, 0], "top", "left"),
            ([1, 1, 0], "top", "middle"),
            ([2, 1, 0], "top", "right"),
            ([0, 0, 0], "bottom", "left"),
            ([1, 0, 0], "bottom", "middle"),
            ([2, 0, 0], "bottom", "right"),
        ] {
            let properties = room.properties(pos);
            assert_eq!((properties["row"], properties["side"]), (row, side), "{pos:?}");
        }
    }

    #[test]
    fn a_doorway_curtain_crosses_the_doorway() {
        // Pared en z = 0 con un hueco en x = 0, de dos de alto, y suelo.
        let mut room = Room::solid([[-1, 0, 0], [-1, 1, 0], [1, 0, 0], [1, 1, 0], [0, 2, 0], [0, -1, 0]]);
        // Clic en el marco (cara este del bloque de la izquierda) mirando al norte.
        let jamb = Placement { pos: [0, 1, 0], clicked: [-1, 1, 0], face: Some(Facing::East), look: Facing::North };
        let new = place(&room, jamb);
        assert_eq!((new.facing, new.hang), (Facing::South, Hang::Center));
        // Y bajo el dintel, igual.
        let lintel = Placement { pos: [0, 1, 0], clicked: [0, 2, 0], face: None, look: Facing::North };
        assert_eq!(room.hang(lintel), new);
        // La de abajo, desde el otro lado y en el suelo, sigue a la de arriba.
        let floor = Placement { pos: [0, 0, 0], clicked: [0, -1, 0], face: None, look: Facing::South };
        let lower = room.hang(floor);
        assert_eq!((lower.facing, lower.hang), (Facing::South, Hang::Center));
        assert_eq!(room.properties([0, 1, 0])["row"], "top");
        assert_eq!(room.properties([0, 0, 0])["row"], "bottom");
    }

    #[test]
    fn a_long_wall_seen_sideways_is_still_a_wall() {
        // Pared en x = -1 que sigue hacia el norte y el sur; el jugador mira casi de lado.
        let room = Room::solid((-3..=3).map(|z| [-1, 0, z]));
        let at = Placement { pos: [0, 0, 0], clicked: [-1, 0, 0], face: Some(Facing::East), look: Facing::North };
        let new = place(&room, at);
        assert_eq!((new.facing, new.hang), (Facing::East, Hang::Wall));
    }

    #[test]
    fn a_new_piece_copies_the_curtain_it_extends() {
        let mut room = wall(3, 1);
        // Aunque la otra aún se esté abriendo, la nueva nace ya quieta.
        let old = Curtain { open: true, moving: true, ..piece(Facing::South, Hang::Center) };
        room.curtains.insert([0, 0, 0], (old, true));
        let new = place(&room, on_wall([1, 0, 0], Facing::North));
        assert_eq!((new.hang, new.open, new.moving), (Hang::Center, true, false));
        assert_eq!(new.links, [false, false, true, false]);
        // De otro color solo copia cómo cuelga, y no se une.
        room.curtains.insert([0, 0, 0], (old, false));
        let new = place(&room, on_wall([1, 0, 0], Facing::North));
        assert_eq!((new.hang, new.open, new.links), (Hang::Center, false, [false; 4]));
    }

    #[test]
    fn what_hangs_from_a_missing_piece_falls() {
        let top = piece(Facing::South, Hang::Wall).linked(Edge::Down, true);
        let middle = top.linked(Edge::Up, true);
        // La de arriba tiene la barra: nada la tira, y al quedarse sola pasa a ser suelta.
        assert_eq!(top.after(Edge::Up, false), Some(top));
        assert_eq!(top.after(Edge::Down, false), Some(piece(Facing::South, Hang::Wall)));
        // Las que cuelgan de otra se caen sin ella, pero no por lo que pase abajo o a los lados.
        assert_eq!(middle.after(Edge::Up, false), None);
        assert_eq!(middle.after(Edge::Up, true), Some(middle));
        assert_eq!(middle.after(Edge::Down, false), Some(middle.linked(Edge::Down, false)));
        assert_eq!(middle.after(Edge::Left, true), Some(middle.linked(Edge::Left, true)));
        // Y una suelta a la que le ponen otra encima se une a ella.
        assert_eq!(top.after(Edge::Up, true), Some(middle));
    }

    #[test]
    fn a_click_moves_the_whole_curtain_and_only_it() {
        let mut room = wall(6, 3);
        for x in [0, 1, 2, 4] {
            for y in 0..3 {
                room.hang(on_wall([x, y, 0], Facing::North));
            }
        }
        let first = room.curtains[&[1, 1, 0]].0;
        let found: HashSet<Pos> = pieces(&room, [1, 1, 0], first).into_iter().map(|(pos, _)| pos).collect();
        let expected: HashSet<Pos> = (0..3).flat_map(|x| (0..3).map(move |y| [x, y, 0])).collect();
        assert_eq!(found, expected);
        // Otro color en medio también la corta.
        room.curtains.get_mut(&[1, 0, 0]).unwrap().1 = false;
        assert_eq!(pieces(&room, [1, 1, 0], first).len(), 8);
    }

    #[test]
    fn a_huge_curtain_stops_at_the_limit() {
        let mut room = Room::default();
        let curtain = piece(Facing::South, Hang::Wall);
        for x in 0..40 {
            for y in 0..40 {
                room.curtains.insert([x, y, 0], (curtain, true));
            }
        }
        assert_eq!(pieces(&room, [20, 20, 0], curtain).len(), MAX_PIECES);
    }

    #[test]
    fn it_unrolls_down_to_the_first_free_block() {
        let curtain = piece(Facing::South, Hang::Wall);
        let mut room = Room::solid([[0, 0, 0]]);
        room.curtains.insert([0, 4, 0], (curtain, true));
        room.curtains.insert([0, 3, 0], (curtain, true));
        assert_eq!(below(&room, [0, 4, 0], curtain), Some([0, 2, 0]));
        assert_eq!(below(&room, [0, 3, 0], curtain), Some([0, 2, 0]));
        room.curtains.insert([0, 2, 0], (curtain, true));
        room.curtains.insert([0, 1, 0], (curtain, true));
        // Ya llega al suelo.
        assert_eq!(below(&room, [0, 4, 0], curtain), None);
        // Otra cortina debajo la frena.
        room.curtains.insert([0, 1, 0], (curtain, false));
        assert_eq!(below(&room, [0, 4, 0], curtain), None);
    }

    #[test]
    fn redstone_opens_with_the_first_signal_and_closes_with_the_last() {
        let (a, b) = ([0, 0, 0], [1, 0, 0]);
        let off = piece(Facing::South, Hang::Wall);
        let on = Curtain { powered: true, ..off };
        assert_eq!(power(&[(a, off), (b, off)], a, true), Some(true));
        assert_eq!(power(&[(a, on), (b, off)], b, true), None);
        assert_eq!(power(&[(a, on), (b, on)], a, false), None);
        assert_eq!(power(&[(a, off), (b, on)], b, false), Some(false));
        assert_eq!(power(&[(a, off), (b, off)], a, false), None);
    }

    #[test]
    fn a_structure_turns_and_mirrors_it() {
        assert_eq!(Facing::North.turned(1), Facing::East);
        assert_eq!(Facing::West.turned(1), Facing::North);
        assert_eq!(Facing::East.turned(3), Facing::North);
        // Un espejo que cambia el norte por el sur da la vuelta a la que mira al norte...
        let north = piece(Facing::North, Hang::Wall).linked(Edge::Left, true);
        let seen = north.mirrored(true);
        assert_eq!((seen.facing, seen.links), (Facing::South, [false, false, false, true]));
        // ...y su vecina del este sigue al este.
        assert_eq!(Edge::Left.normal(north.facing), Edge::Right.normal(seen.facing));
        // El que cambia el este por el oeste no la gira, pero la vecina pasa al otro lado.
        let seen = north.mirrored(false);
        assert_eq!((seen.facing, seen.links), (Facing::North, [false, false, false, true]));
        let east = piece(Facing::East, Hang::Wall);
        assert_eq!(east.mirrored(false).facing, Facing::West);
        assert_eq!(east.mirrored(true).facing, Facing::East);
    }
}
