//! La forma de la tela: de qué trozos está hecha y cómo se coloca cada uno, sin el juego detrás.
//!
//! Una pieza se dibuja como si mirara al norte, en píxeles: quien la ve de frente está en z < 0, su
//! izquierda es x = 16 y la barra va a la altura [`ROD`]. Son tiras de dos píxeles de ancho que
//! cuelgan una junto a otra y se turnan delante y detrás. Solo se dibujan las caras que se ven desde
//! el lado en el que está la cámara.

use crate::curtain::{Facing, Hang, Pos};

/// Las tiras de tela de una pieza, y los bordes entre ellas.
pub const STRIPS: usize = 8;
pub const EDGES: usize = STRIPS + 1;

/// La altura del centro de la barra.
pub const ROD: f32 = 14.0;

/// Lo que ocupa la tela recogida: menos si comparte la pieza con la del otro lado.
pub const NARROW: f32 = 3.0;
pub const WIDE: f32 = 5.0;

/// Lo que las tiras de detrás se meten bajo las de delante, para que no se vea la junta.
const TUCK: f32 = 0.4;
/// Lo que sigue cada trozo por detrás del que cuelga debajo, y lo que se aparta para no asomar. Dos
/// trozos que se inclinan distinto no casan del todo, y al sol se vería la rendija.
const LAP: f32 = 0.5;
const UNDER: f32 = 0.06;

/// Una cara: sus esquinas (arriba a la izquierda, abajo a la izquierda, abajo a la derecha y arriba a
/// la derecha, vista de frente), lo que toma de la textura, de 0 a 1, y hacia dónde mira.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Face {
    pub corners: [[f32; 3]; 4],
    pub uv: [[f32; 2]; 4],
    pub normal: [f32; 3],
}

/// Un trozo de tela que se mueve entero. Sus caras se miden desde `origin`.
#[derive(Clone, Debug, PartialEq)]
pub struct Patch {
    pub origin: [f32; 3],
    pub faces: Vec<Face>,
    /// Si además de girar se inclina, para lo que hacen falta dos giros: va en dos partes, una
    /// dentro de otra.
    pub leans: bool,
}

/// Dónde queda una parte del modelo: su número, su sitio, sus giros alrededor de x, de y y de z (en
/// radianes, y en ese orden) y su escala.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pose {
    pub part: usize,
    pub at: [f32; 3],
    pub turn: [f32; 3],
    pub scale: [f32; 3],
}

/// Una matriz que lleva puntos de un sitio a otro.
pub type Matrix = [[f32; 4]; 3];

impl Pose {
    /// La matriz con la que el juego coloca una parte.
    pub fn matrix(self) -> Matrix {
        let ([ax, ay, az], [sx, sy, sz]) = (self.turn, self.scale);
        let ((s1, c1), (s2, c2), (s3, c3)) = (ax.sin_cos(), ay.sin_cos(), az.sin_cos());
        let turn = [
            [c3 * c2, c3 * s2 * s1 - s3 * c1, c3 * s2 * c1 + s3 * s1],
            [s3 * c2, s3 * s2 * s1 + c3 * c1, s3 * s2 * c1 - c3 * s1],
            [-s2, c2 * s1, c2 * c1],
        ];
        [0, 1, 2].map(|n| [turn[n][0] * sx, turn[n][1] * sy, turn[n][2] * sz, self.at[n]])
    }
}

pub fn apply(m: &Matrix, v: [f32; 3]) -> [f32; 3] {
    [0, 1, 2].map(|n| m[n][0] * v[0] + m[n][1] * v[1] + m[n][2] * v[2] + m[n][3])
}

/// Primero `inner` y después `outer`.
pub fn join(outer: Matrix, inner: Matrix) -> Matrix {
    let column = |k: usize| [0, 1, 2].map(|n| (0..3).map(|i| outer[n][i] * inner[i][k]).sum::<f32>());
    let ([a, b, c], end) = ([0, 1, 2].map(column), apply(&outer, inner.map(|row| row[3])));
    [0, 1, 2].map(|n| [a[n], b[n], c[n], end[n]])
}

/// Un trozo de tela en el que se ve un dibujo: un rectángulo de frente y, si sobresale, sus cantos.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Slab {
    /// El trozo del modelo al que pertenece, y su origen.
    pub patch: usize,
    pub origin: [f32; 3],
    /// Lo que ocupa en la pieza en reposo, y a qué hondura queda.
    pub x: [f32; 2],
    pub y: [f32; 2],
    pub z: f32,
    /// Hasta dónde llega la tela a los lados, que se mete un poco bajo la de al lado, y si sigue por debajo.
    pub wide: [f32; 2],
    pub goes_on: bool,
    /// Hasta dónde llega a lo hondo el canto de `x[0]` y el de `x[1]`.
    pub edges: [Option<f32>; 2],
    /// Si se ve por delante.
    pub front: bool,
}

#[derive(Clone, Copy, PartialEq)]
enum Side {
    North,
    South,
    West,
    East,
    Up,
    Down,
}
use Side::{Down, East, North, South, Up, West};

/// La columna más oscura de la tela, para los cantos y lo que queda en sombra.
const SHADE: [f32; 4] = [0.0, 0.0, 1.0, 16.0];

/// Una cara de la caja que va de `a` a `b`, con el recorte `uv` o el que usa el juego por defecto.
fn face(side: Side, a: [f32; 3], b: [f32; 3], uv: Option<[f32; 4]>) -> Face {
    let ([x0, y0, z0], [x1, y1, z1]) = (a, b);
    let (corners, normal, rect) = match side {
        North => (
            [[x1, y1, z0], [x1, y0, z0], [x0, y0, z0], [x0, y1, z0]],
            [0.0, 0.0, -1.0],
            [16.0 - x1, 16.0 - y1, 16.0 - x0, 16.0 - y0],
        ),
        South => (
            [[x0, y1, z1], [x0, y0, z1], [x1, y0, z1], [x1, y1, z1]],
            [0.0, 0.0, 1.0],
            [x0, 16.0 - y1, x1, 16.0 - y0],
        ),
        West => (
            [[x0, y1, z0], [x0, y0, z0], [x0, y0, z1], [x0, y1, z1]],
            [-1.0, 0.0, 0.0],
            [z0, 16.0 - y1, z1, 16.0 - y0],
        ),
        East => (
            [[x1, y1, z1], [x1, y0, z1], [x1, y0, z0], [x1, y1, z0]],
            [1.0, 0.0, 0.0],
            [16.0 - z1, 16.0 - y1, 16.0 - z0, 16.0 - y0],
        ),
        Up => ([[x0, y1, z0], [x0, y1, z1], [x1, y1, z1], [x1, y1, z0]], [0.0, 1.0, 0.0], [x0, z0, x1, z1]),
        Down => (
            [[x0, y0, z1], [x0, y0, z0], [x1, y0, z0], [x1, y0, z1]],
            [0.0, -1.0, 0.0],
            [x0, 16.0 - z1, x1, 16.0 - z0],
        ),
    };
    let [u0, v0, u1, v1] = uv.unwrap_or(rect).map(|n| n.clamp(0.0, 16.0) / 16.0);
    Face { corners, uv: [[u0, v0], [u0, v1], [u1, v1], [u1, v0]], normal }
}

impl Patch {
    fn new(origin: [f32; 3], leans: bool) -> Self {
        Self { origin, faces: Vec::new(), leans }
    }

    fn add(&mut self, sides: &[Side], a: [f32; 3], b: [f32; 3], uv: Option<[f32; 4]>) {
        for side in sides {
            let mut face = face(*side, a, b, uv);
            for corner in &mut face.corners {
                for n in 0..3 {
                    corner[n] -= self.origin[n];
                }
            }
            self.faces.push(face);
        }
    }

    /// Los cantos, con la columna oscura.
    fn add_edges(&mut self, sides: &[Side], a: [f32; 3], b: [f32; 3]) {
        self.add(sides, a, b, Some([0.0, 16.0 - b[1], 1.0, 16.0 - a[1]]));
    }

    /// Alarga hacia abajo las caras que hay, por detrás de lo que siga. Cada esquina se retira de todas
    /// las que toca, para que sigan pegadas unas a otras.
    fn lap(&mut self) {
        let away = |normal: [f32; 3], point: [f32; 3]| normal[0] * point[0] + normal[2] * point[2];
        let upright = |face: &Face| face.normal[1] == 0.0;
        let planes: Vec<([f32; 3], f32)> = self
            .faces
            .iter()
            .filter(|face| upright(face))
            .map(|face| (face.normal, away(face.normal, face.corners[0])))
            .collect();
        for Face { corners, uv, .. } in self.faces.iter_mut().filter(|face| upright(face)) {
            let low = corners.iter().map(|corner| corner[1]).fold(f32::MAX, f32::min);
            for (corner, uv) in corners.iter_mut().zip(uv).filter(|(corner, _)| corner[1] == low) {
                let at = *corner;
                for (normal, _) in planes.iter().filter(|(normal, distance)| away(*normal, at) == *distance) {
                    corner[0] -= UNDER * normal[0];
                    corner[2] -= UNDER * normal[2];
                }
                corner[1] = low - LAP;
                uv[1] = (uv[1] + LAP / 16.0).min(1.0);
            }
        }
    }

    /// Una presilla que abraza la barra.
    fn add_tab(&mut self, x: [f32; 2], axis: f32, front: bool) {
        let (a, b) = ([x[0], 13.0, axis - 1.5], [x[1], 15.5, axis + 1.5]);
        self.add(&[if front { North } else { South }], a, b, None);
        self.add(&[Up], a, b, Some([16.0 - x[1], 0.0, 16.0 - x[0], 3.0]));
        self.add(&[West, East], a, b, Some([0.0, 0.0, 3.0, 2.5]));
    }
}

/// El centro de la barra, a lo hondo.
pub fn axis(hang: Hang) -> f32 {
    match hang {
        Hang::Wall => 14.0,
        Hang::Center => 8.0,
    }
}

/// Un modelo de la tela extendida.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Sheet {
    pub hang: Hang,
    /// Si cuelga de la barra, y si acaba en el dobladillo.
    pub bar: bool,
    pub hem: bool,
    /// Si se ve por delante.
    pub front: bool,
    /// Si cada tira va en dos trozos que además se inclinan, para la tela que aparta un jugador.
    pub fine: bool,
    /// Si es la de un visillo: sin forro ni nada escondido detrás, que se vería por los huecos.
    pub sheer: bool,
}

const HANGS: [Hang; 2] = [Hang::Wall, Hang::Center];

impl Sheet {
    pub const COUNT: usize = 48;

    /// Los trozos de un visillo son iguales cuelgue donde cuelgue, y el juego no guarda más de 256 modelos: los de
    /// pared y los de en medio comparten el suyo.
    pub fn index(self) -> usize {
        let hang = if self.sheer { 2 } else { usize::from(self.hang == Hang::Center) };
        [self.fine, self.front, self.hem, self.bar].into_iter().fold(hang, |n, on| 2 * n + usize::from(on))
    }

    /// Todos, en el orden de [`index`](Self::index).
    pub fn all() -> impl Iterator<Item = Self> {
        (0..Self::COUNT).map(|n| Self {
            hang: HANGS[(n >> 4) % 2],
            sheer: n >> 4 == 2,
            fine: n & 8 != 0,
            front: n & 4 != 0,
            hem: n & 2 != 0,
            bar: n & 1 != 0,
        })
    }

    /// Lo que hay que mover su modelo para que quede en su sitio cuando mira hacia `facing`: los de los visillos
    /// están hechos para colgar de una pared.
    pub fn shift(self, facing: Facing) -> [f32; 3] {
        let ahead = if self.sheer { axis(Hang::Wall) - axis(self.hang) } else { 0.0 };
        facing.normal().map(|n| ahead * n as f32)
    }

    /// Las alturas en las que se decide dónde está la tela, de arriba abajo. Entre una y la
    /// siguiente, cada tira es recta.
    pub fn levels(self) -> &'static [f32] {
        match (self.bar, self.fine) {
            (true, false) => &[ROD, 0.0],
            (true, true) => &[ROD, 8.0, 0.0],
            (false, false) => &[16.0, 0.0],
            (false, true) => &[16.0, 8.0, 0.0],
        }
    }

    /// En cuántos trozos va lo que hay por encima de la barra: aparte, porque no se balancea. Si la aparta
    /// alguien, uno por tira. Por detrás de una de pared ya lo tapan las tiras.
    fn headers(self) -> usize {
        match self.bar && !self.sheer && (self.front || self.hang == Hang::Center) {
            true if self.fine => STRIPS,
            true => 2,
            false => 0,
        }
    }

    /// La cara de una tira que da a la cámara, a lo hondo.
    fn plane(self, strip: usize) -> f32 {
        let (axis, ahead) = (axis(self.hang), strip % 2 == 0);
        match (self.front, self.hang) {
            (true, _) => axis - if ahead { 1.0 } else { 0.0 },
            (false, _) if self.sheer => axis + if ahead { 0.0 } else { 1.0 },
            (false, Hang::Wall) => 16.0,
            (false, Hang::Center) => axis + if ahead { 0.5 } else { 1.0 },
        }
    }

    /// Sus trozos: las tiras de x = 0 a x = 16, primero las de más arriba, y luego lo que va sobre la
    /// barra.
    pub fn patches(self) -> Vec<Patch> {
        let mut patches = Vec::new();
        for span in self.levels().windows(2) {
            patches.extend((0..STRIPS).map(|strip| self.strip(strip, span[0], span[1])));
        }
        patches.extend((0..self.headers()).map(|n| self.header(n)));
        patches
    }

    /// Dónde se ve un dibujo: en las tiras, sin lo que se meten debajo de las de al lado, y en los cantos de
    /// las que sobresalen.
    pub fn slabs(self) -> Vec<Slab> {
        let mut slabs = Vec::new();
        for span in self.levels().windows(2) {
            for strip in 0..STRIPS {
                let (x, z) = (2.0 * strip as f32, self.depth(strip));
                let next = self.plane(strip + 1);
                let edge = (if self.front { next > z } else { next < z }).then_some(next);
                slabs.push(Slab {
                    patch: slabs.len(),
                    origin: [x + 1.0, span[0], self.plane(strip)],
                    x: [x, x + 2.0],
                    y: [
                        if self.hem && span[1] == 0.0 { 1.0 } else { span[1] },
                        if self.bar && span[0] == ROD { 13.0 } else { span[0] },
                    ],
                    z,
                    wide: self.wide(strip),
                    goes_on: !(self.sheer || self.hem && span[1] == 0.0),
                    edges: [edge; 2],
                    front: self.front,
                });
            }
        }
        slabs
    }

    /// Lo que lleva los puntos de cada tira a la pieza, con las poses de [`poses`](Self::poses).
    pub fn places(self, poses: &[Pose]) -> Vec<Matrix> {
        let strips = STRIPS * (self.levels().len() - 1);
        if self.fine {
            poses.chunks_exact(2).take(strips).map(|pair| join(pair[0].matrix(), pair[1].matrix())).collect()
        } else {
            poses.iter().take(strips).map(|pose| pose.matrix()).collect()
        }
    }

    /// Si una tira es de las que asoman más hacia la cámara: esas llevan cantos y las otras se meten debajo.
    fn near(self, strip: usize) -> bool {
        (strip % 2 == 0) == self.front
    }

    /// Hasta dónde llega una tira a los lados. En los bordes del bloque, siempre un poco más allá.
    fn wide(self, strip: usize) -> [f32; 2] {
        let x = 2.0 * strip as f32;
        if self.sheer {
            // Lo que se metiera bajo la de al lado se vería a través de ella.
            return [x, x + 2.0];
        }
        let tuck = if self.near(strip) { 0.0 } else { TUCK };
        let tuck = |border: bool| if border { tuck.max(0.1) } else { tuck };
        [x - tuck(strip == 0), x + 2.0 + tuck(strip == STRIPS - 1)]
    }

    /// A qué hondura se ve una tira. En el forro, que es liso, las que se meten debajo se apartan un poco.
    fn depth(self, strip: usize) -> f32 {
        let lining = !self.sheer && !self.front && self.hang == Hang::Wall;
        self.plane(strip) - if lining && !self.near(strip) { UNDER } else { 0.0 }
    }

    /// El trozo de una tira que cuelga desde la altura `from` hasta la altura `to`.
    fn strip(self, strip: usize, from: f32, to: f32) -> Patch {
        let axis = axis(self.hang);
        let (x, plane) = (2.0 * strip as f32, self.plane(strip));
        let ahead = strip % 2 == 0;
        let (first, last) = (strip == 0, strip == STRIPS - 1);
        let (hangs, ends) = (self.bar && from == ROD, self.hem && to == 0.0);
        let top = if hangs { 13.0 } else { from };
        let bottom = if ends { 1.0 } else { to };

        let mut patch = Patch::new([x + 1.0, from, plane], self.fine);
        let (near, wide) = (self.near(strip), self.wide(strip));

        if self.sheer {
            // Como en el bloque: una caja de un píxel de grueso, sin nada más detrás.
            let (side, z) = if self.front { (North, [plane, plane + 1.0]) } else { (South, [plane - 1.0, plane]) };
            let (a, b) = ([x, bottom, z[0]], [x + 2.0, top, z[1]]);
            patch.add(&[side], a, b, None);
            patch.add_edges(&[West, East], a, b);
            if ends {
                patch.add(&[Down], a, b, Some([x, 15.0, x + 2.0, 16.0]));
            }
            if hangs && ahead {
                patch.add_tab([x, x + 2.0], axis, self.front);
            }
            return patch;
        }
        if self.front {
            // Los cantos se meten bastante detrás de las de al lado, que pueden quedar más hondas.
            let back = if self.hang == Hang::Wall { 16.0 } else { axis + 2.0 };
            patch.add(&[North], [wide[0], bottom, plane], [wide[1], top, back], None);
            let (a, b) = ([x, bottom, plane], [x + 2.0, top, back]);
            if near || first {
                patch.add_edges(&[West], a, b);
            }
            if near || last {
                patch.add_edges(&[East], a, b);
            }
            if !ends {
                patch.lap();
            } else {
                let z = if self.hang == Hang::Wall { 15.0 } else { 8.0 };
                patch.add(&[Down], a, [b[0], b[1], z + 1.0], None);
                patch.add(&[North], [x - TUCK, 0.0, z], [x + 2.0 + TUCK, 1.0, z + 1.0], Some(SHADE));
            }
            if hangs && ahead {
                patch.add_tab([x, x + 2.0], axis, true);
            }
        } else if self.hang == Hang::Wall {
            // El forro, que llega a los bordes del bloque.
            let top = if hangs { 16.0 } else { top };
            patch.add(&[South], [wide[0], to, 15.0], [wide[1], top, self.depth(strip)], None);
            if to > 0.0 || !self.hem {
                patch.lap();
            }
        } else {
            patch.add(&[South], [wide[0], bottom, axis - 2.0], [wide[1], top, plane], None);
            let (a, b) = ([x, bottom, axis - 2.0], [x + 2.0, top, plane]);
            if near || first {
                patch.add_edges(&[West], a, b);
            }
            if near || last {
                patch.add_edges(&[East], a, b);
            }
            if !ends {
                patch.lap();
            } else {
                patch.add(&[Down], [a[0], a[1], axis - 1.0], b, None);
                patch.add(&[South], [x - TUCK, 0.0, 7.0], [x + 2.0 + TUCK, 1.0, plane], None);
            }
            if hangs && ahead {
                patch.add_tab([x, x + 2.0], axis, false);
            }
        }
        let inner = [x - if first { 0.1 } else { TUCK }, x + 2.0 + if last { 0.1 } else { TUCK }];
        self.add_inner(&mut patch, inner, [if ends { 0.0 } else { to - LAP }, from]);
        patch
    }

    /// Otra hoja por detrás de las caras que se ven. Los shaders no ven la sombra de lo que está casi
    /// pegado, y con una sola hoja el sol se cuela por los cantos.
    fn add_inner(self, patch: &mut Patch, x: [f32; 2], y: [f32; 2]) {
        let (side, z) = match (self.front, self.hang) {
            (true, Hang::Wall) => (North, 15.9),
            (true, Hang::Center) => (North, 9.1),
            (false, Hang::Wall) => (South, 14.5),
            (false, Hang::Center) => (South, 6.9),
        };
        patch.add(&[side], [x[0], y[0], z], [x[1], y[1], z], None);
    }

    /// El trozo `n` de lo que hay entre la barra y el techo.
    fn header(self, n: usize) -> Patch {
        let wide = 16.0 / self.headers() as f32;
        let x = [wide * n as f32, wide * (n + 1) as f32];
        let mut patch = Patch::new([(x[0] + x[1]) / 2.0, 0.0, 0.0], false);
        let z = if self.hang == Hang::Wall { 15.0 } else { 8.5 };
        let (a, b) = ([x[0], 13.0, z], [x[1], 16.0, z]);
        if self.front {
            patch.add(&[North], a, b, Some(SHADE));
        } else {
            patch.add(&[South], a, b, None);
        }
        // Dentro de la pieza, la hoja de detrás se mete bajo las de al lado.
        let tuck = |x: f32, by: f32| if self.fine && x > 0.0 && x < 16.0 { x + by } else { x };
        self.add_inner(&mut patch, [tuck(x[0], -TUCK), tuck(x[1], TUCK)], [13.0, 16.0]);
        patch.lap();
        patch
    }

    /// Coloca cada trozo donde dice `cloth`.
    pub fn poses(self, cloth: &impl Drape, out: &mut Vec<Pose>) {
        let levels = self.levels();
        let (axis, thin) = (axis(self.hang), cloth.thin());
        // Lo que se aparta de su plano cada borde de cada tira.
        let mut depths = [[0.0; EDGES]; 3];
        for (level, row) in depths.iter_mut().enumerate().take(levels.len()) {
            *row = cloth.depths(level);
        }
        let mut part = 1;
        for (level, span) in levels.windows(2).enumerate() {
            for strip in 0..STRIPS {
                let (top, bottom) = (cloth.across(strip, level), cloth.across(strip, level + 1));
                let deep = |level: usize| [depths[level][strip], depths[level][strip + 1]];
                let (up, down) = (deep(level), deep(level + 1));
                let plane = axis + thin * (self.plane(strip) - axis);
                let from = [(top[0] + top[1]) / 2.0, span[0], plane + (up[0] + up[1]) / 2.0];
                let to = [(bottom[0] + bottom[1]) / 2.0, span[1], plane + (down[0] + down[1]) / 2.0];
                // Una tira tiene el mismo ancho arriba que abajo: el mayor, para que no quede una
                // rendija entre dos vecinas. Aunque no le quede ninguno, tiene que poder girar.
                let wide = (top[1] - top[0]).max(bottom[1] - bottom[0]).max(0.02);
                // Apretada no se gira más que extendida, que si no asoma de canto.
                let deep = (up[1] - up[0] + down[1] - down[0]) / 2.0 * (wide / 2.0).min(1.0);
                let width = [wide, deep];
                let hung = Hung { from, to, width, length: span[0] - span[1], thin };
                if self.fine {
                    out.extend(hung.lean(part));
                    part += 2;
                } else {
                    out.push(hung.pose(part));
                    part += 1;
                }
            }
        }
        for n in 0..self.headers() {
            // Va de la primera a la última de las tiras que tiene debajo.
            let strips = STRIPS / self.headers();
            let (a, b) = (cloth.across(strips * n, 0)[0], cloth.across(strips * (n + 1) - 1, 0)[1]);
            let scale = [((b - a) / (2 * strips) as f32).max(0.01), 1.0, 1.0];
            out.push(Pose { part, at: [(a + b) / 2.0, 0.0, 0.0], turn: [0.0; 3], scale });
            part += 1;
        }
    }
}

/// Cómo cae la tela de una pieza en un instante. `level` es el número de una de las alturas de
/// [`Sheet::levels`].
pub trait Drape {
    /// Dónde quedan, a lo ancho, los dos bordes de una tira.
    fn across(&self, strip: usize, level: usize) -> [f32; 2];
    /// Lo que se apartan hacia atrás los bordes de las tiras.
    fn depths(&self, level: usize) -> [f32; EDGES];
    /// Lo que queda de su grosor.
    fn thin(&self) -> f32;
}

/// Una tira que cuelga desde el punto `from` hasta el punto `to`.
#[derive(Clone, Copy, Debug)]
struct Hung {
    from: [f32; 3],
    to: [f32; 3],
    /// De un borde al otro, a lo ancho y a lo hondo.
    width: [f32; 2],
    /// Lo que mide de alto en reposo.
    length: f32,
    thin: f32,
}

impl Hung {
    /// La pose que lleva el eje de la tira de `from` a `to`, girada para que dé el ancho a sus
    /// vecinas.
    fn pose(self, part: usize) -> Pose {
        let d = [0, 1, 2].map(|n| self.to[n] - self.from[n]);
        let length = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt();
        let wide = self.width[0].hypot(self.width[1]);
        // Los giros se hacen alrededor de x, luego de y y luego de z.
        let (cos, sin) = (self.width[0] / wide, -self.width[1] / wide);
        let lift = (-d[2] / (length * cos)).clamp(-1.0, 1.0);
        let fall = (1.0 - lift * lift).sqrt();
        // Hacia dónde cae la tira después de los dos primeros, y lo que falta para `d`.
        let (a, b) = (-lift * sin, -fall);
        let roll = (a * d[1] - b * d[0]).atan2(a * d[0] + b * d[1]);
        Pose {
            part,
            at: self.from,
            turn: [lift.asin(), sin.atan2(cos), roll],
            scale: [wide / 2.0, length / self.length, self.thin],
        }
    }

    /// Lo mismo sin que el ancho deje de estar horizontal: así las tiras inclinadas siguen unidas a
    /// las de arriba y a las de abajo. Un giro, una escala y otro giro dan cualquier inclinación.
    fn lean(self, part: usize) -> [Pose; 2] {
        // El plano de la tira: `right` a lo ancho y `up` hacia arriba, perpendiculares.
        let wide = self.width[0].hypot(self.width[1]);
        let right = [self.width[0] / wide, 0.0, self.width[1] / wide];
        let rise = [0, 1, 2].map(|n| (self.from[n] - self.to[n]) / self.length);
        let shear = rise[0] * right[0] + rise[2] * right[2];
        let up = [0, 1, 2].map(|n| rise[n] - shear * right[n]);
        let tall = (up[0] * up[0] + up[1] * up[1] + up[2] * up[2]).sqrt();
        let up = up.map(|n| n / tall);
        let back = [right[1] * up[2] - right[2] * up[1], right[2] * up[0] - right[0] * up[2], right[0] * up[1] - right[1] * up[0]];
        // La matriz [[w, shear], [0, tall]] es giro(outer) * escala * giro(inner).
        let w = wide / 2.0;
        let (e, f, g, h) = ((w + tall) / 2.0, (w - tall) / 2.0, shear / 2.0, -shear / 2.0);
        let (q, r) = (e.hypot(h), f.hypot(g));
        let (sum, turn) = (g.atan2(f), h.atan2(e));
        let (inner, outer) = ((turn - sum) / 2.0, (turn + sum) / 2.0);
        // El primer giro, dentro del plano, y luego el plano.
        let (sin, cos) = outer.sin_cos();
        let x = [0, 1, 2].map(|n| right[n] * cos + up[n] * sin);
        let y = [0, 1, 2].map(|n| up[n] * cos - right[n] * sin);
        let turn = [y[2].atan2(back[2]), (-x[2]).clamp(-1.0, 1.0).asin(), x[1].atan2(x[0])];
        [
            Pose { part, at: self.from, turn, scale: [q + r, q - r, self.thin] },
            Pose { part: part + 1, at: [0.0; 3], turn: [0.0, 0.0, inner], scale: [1.0; 3] },
        ]
    }
}

/// Un modelo de la tela recogida en un extremo.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Fold {
    pub hang: Hang,
    pub bar: bool,
    pub hem: bool,
    pub front: bool,
    /// Si es la mitad de una cortina de varias piezas de ancho.
    pub wide: bool,
}

impl Fold {
    pub const COUNT: usize = 32;

    pub fn index(self) -> usize {
        let hang = usize::from(self.hang == Hang::Center);
        [self.wide, self.front, self.hem, self.bar].into_iter().fold(hang, |n, on| 2 * n + usize::from(on))
    }

    /// Todos, en el orden de [`index`](Self::index).
    pub fn all() -> impl Iterator<Item = Self> {
        (0..Self::COUNT).map(|n| Self {
            hang: HANGS[n >> 4],
            wide: n & 8 != 0,
            front: n & 4 != 0,
            hem: n & 2 != 0,
            bar: n & 1 != 0,
        })
    }

    pub fn width(self) -> f32 {
        if self.wide { WIDE } else { NARROW }
    }

    /// La tela recogida contra x = 0, como la del bloque pero sin el cordón.
    pub fn patch(self) -> Patch {
        let (axis, width) = (axis(self.hang), self.width());
        let (bottom, top) = (if self.hem { 1.0 } else { 0.0 }, if self.bar { 13.0 } else { 16.0 });
        let mut patch = Patch::new([0.0; 3], false);
        let mut ends = Vec::new();
        if self.bar {
            ends.push(Up);
        }
        if self.hem {
            ends.push(Down);
        }
        let (a, b) = ([0.0, bottom, axis - 1.0], [width, top, axis + 1.0]);
        patch.add(&[if self.front { North } else { South }, West, East], a, b, None);
        patch.add(&ends, a, b, None);
        if self.front {
            // Los pliegues que sobresalen.
            for k in (1..width as usize).step_by(2) {
                let (a, b) = ([k as f32, bottom, axis - 2.0], [k as f32 + 1.0, top, axis - 1.0]);
                patch.add(&[North], a, b, None);
                patch.add(&ends, a, b, None);
                patch.add_edges(&[West, East], a, b);
            }
        }
        if self.bar {
            patch.add_tab([0.0, width], axis, self.front);
        }
        patch
    }

    /// Dónde se ve un dibujo: un trozo por cada píxel de ancho.
    pub fn slabs(self) -> Vec<Slab> {
        let axis = axis(self.hang);
        let y = [if self.hem { 1.0 } else { 0.0 }, if self.bar { 13.0 } else { 16.0 }];
        (0..self.width() as usize)
            .map(|k| {
                let ridge = self.front && k % 2 == 1;
                let z = axis + if !self.front { 1.0 } else if ridge { -2.0 } else { -1.0 };
                let x = [k as f32, k as f32 + 1.0];
                let edges = [ridge.then_some(axis - 1.0); 2];
                let (wide, goes_on) = (x, !self.hem);
                Slab { patch: 0, origin: [0.0; 3], x, y, z, wide, goes_on, edges, front: self.front }
            })
            .collect()
    }

    /// Dónde queda la de un extremo de la fila, abierta en `open`, de 0 a 1.
    pub fn pose(self, at_left: bool, open: f32) -> Pose {
        let x = if at_left { 16.0 - self.width() * open } else { 0.0 };
        Pose { part: 1, at: [x, 0.0, 0.0], turn: [0.0; 3], scale: [open, 1.0, 1.0] }
    }
}

/// El giro y el sitio de un bloque dibujado mirando al norte para que mire hacia `facing`: el ángulo
/// en radianes alrededor de y, y lo que se desplaza después, en píxeles.
pub fn turn(facing: Facing) -> (f32, [f32; 3]) {
    use std::f32::consts::{FRAC_PI_2, PI};
    match facing {
        Facing::North => (0.0, [0.0; 3]),
        Facing::East => (-FRAC_PI_2, [16.0, 0.0, 0.0]),
        Facing::South => (PI, [16.0, 0.0, 16.0]),
        Facing::West => (FRAC_PI_2, [0.0, 0.0, 16.0]),
    }
}

/// Lo que hay desde el origen del mundo hasta un punto, a lo ancho de una cortina que mira hacia
/// `facing`, a lo hondo y a lo alto. En píxeles: crece hacia la izquierda de quien la mira de frente,
/// hacia atrás y hacia arriba, y todas las piezas de una cortina comparten la medida.
pub fn along(facing: Facing, point: [f64; 3]) -> [f64; 3] {
    let measure = |normal: Pos| (0..3).map(|n| 16.0 * f64::from(normal[n]) * point[n]).sum();
    [measure(facing.turned(1).normal()), measure(facing.opposite().normal()), 16.0 * point[1]]
}

/// Dónde está, con esa medida, la esquina (0, 0, 0) de la pieza de `pos`.
pub fn corner(facing: Facing, pos: Pos) -> [f64; 3] {
    let block = pos.map(f64::from);
    let far = |normal: Pos| if normal.iter().sum::<i32>() < 0 { 16.0 } else { 0.0 };
    let [across, depth, height] = along(facing, block);
    [across - far(facing.turned(1).normal()), depth - far(facing.opposite().normal()), height]
}

#[cfg(test)]
pub mod tests {
    use super::*;

    fn near(a: [f32; 3], b: [f32; 3], by: f32) -> bool {
        (0..3).all(|n| (a[n] - b[n]).abs() < by)
    }

    /// Los trozos de `sheet` colocados: por cada uno, la función que lleva sus puntos a la pieza.
    pub fn placed(sheet: Sheet, cloth: &impl Drape) -> Vec<(Patch, impl Fn([f32; 3]) -> [f32; 3])> {
        let mut poses = Vec::new();
        sheet.poses(cloth, &mut poses);
        let parts: usize = sheet.patches().iter().map(|patch| 1 + usize::from(patch.leans)).sum();
        assert_eq!(poses.iter().map(|pose| pose.part).collect::<Vec<_>>(), (1..=parts).collect::<Vec<_>>());
        let mut poses = poses.into_iter();
        sheet
            .patches()
            .into_iter()
            .map(|patch| {
                let outer = poses.next().unwrap().matrix();
                let place = if patch.leans { join(outer, poses.next().unwrap().matrix()) } else { outer };
                (patch, move |v| apply(&place, v))
            })
            .collect()
    }

    /// Una tela que se puede calcular a mano: se corre y se aparta según una fórmula suave.
    struct Test(f32);
    impl Test {
        fn x(&self, x: f32, height: f32) -> f32 {
            x + self.0 * (1.5 * (x / 9.0).sin() * (1.0 - height / 20.0) + height / 12.0)
        }
        fn z(&self, x: f32, height: f32) -> f32 {
            self.0 * (16.0 - height) * (0.3 + 0.2 * (x / 5.0).cos())
        }
    }
    struct Drawn<'a>(&'a Test, Sheet);
    impl Drape for Drawn<'_> {
        fn across(&self, strip: usize, level: usize) -> [f32; 2] {
            [strip, strip + 1].map(|n| self.0.x(2.0 * n as f32, self.1.levels()[level]))
        }
        fn depths(&self, level: usize) -> [f32; EDGES] {
            std::array::from_fn(|n| self.0.z(2.0 * n as f32, self.1.levels()[level]))
        }
        fn thin(&self) -> f32 {
            1.0
        }
    }

    #[test]
    fn models_are_numbered_in_order() {
        assert!(Sheet::all().enumerate().all(|(n, sheet)| sheet.index() == n));
        assert!(Fold::all().enumerate().all(|(n, fold)| fold.index() == n));
    }

    #[test]
    fn the_game_can_keep_all_the_models() {
        // Tres juegos, uno por cada manera de oscurecer las caras.
        assert!(3 * (Sheet::COUNT + Fold::COUNT) <= 256);
        // Y para que quepan, los visillos comparten el suyo.
        for sheet in Sheet::all().filter(|sheet| sheet.sheer) {
            let center = Sheet { hang: Hang::Center, ..sheet };
            assert_eq!(center.index(), sheet.index());
            let faces = |sheet: Sheet| sheet.patches().into_iter().map(|patch| patch.faces).collect::<Vec<_>>();
            assert_eq!(faces(center), faces(sheet), "{sheet:?}");
        }
    }

    #[test]
    fn at_rest_nothing_moves() {
        let centers = Sheet::all().filter(|sheet| sheet.sheer).map(|sheet| Sheet { hang: Hang::Center, ..sheet });
        for sheet in Sheet::all().chain(centers) {
            // Su modelo puede ser el de los que cuelgan de otra manera.
            let (model, shift) = (Sheet::all().nth(sheet.index()).unwrap(), sheet.shift(Facing::North));
            for ((_, place), patch) in placed(sheet, &Drawn(&Test(0.0), sheet)).into_iter().zip(model.patches()) {
                for corner in patch.faces.iter().flat_map(|face| face.corners) {
                    let still = [0, 1, 2].map(|n| corner[n] + patch.origin[n] + shift[n]);
                    assert!(near(place(corner), still, 0.001), "{sheet:?}: {:?} {still:?}", place(corner));
                }
            }
        }
    }

    #[test]
    fn faces_look_at_the_camera_and_fill_the_block() {
        for sheet in Sheet::all() {
            let patches = sheet.patches();
            let seen = if sheet.front { -1.0 } else { 1.0 };
            let faces: Vec<_> = patches.iter().flat_map(|patch| patch.faces.iter().map(move |face| (patch, face))).collect();
            assert!(faces.iter().all(|(_, face)| face.normal[2] * seen >= 0.0), "{sheet:?}");
            let (low, high) = (if sheet.hem { 1.0 } else { 0.0 }, if sheet.bar { 13.0 } else { 16.0 });
            // Desde la cámara no se ve nada a través, ni siquiera en los bordes. Un visillo es una sola hoja: otra
            // detrás le taparía los huecos.
            for (x, y) in (0..160).step_by(3).flat_map(|x| (0..160).step_by(7).map(move |y| (x, y))) {
                let (x, y) = (x as f32 / 10.0 + 0.05, y as f32 / 10.0 + 0.05);
                let covers = |(patch, face): &&(&Patch, &Face)| {
                    let at = |axis: usize| face.corners.map(|corner| corner[axis] + patch.origin[axis]);
                    let inside = |values: [f32; 4], n: f32| {
                        values.into_iter().fold(f32::MAX, f32::min) <= n && n <= values.into_iter().fold(f32::MIN, f32::max)
                    };
                    face.normal[2] != 0.0 && inside(at(0), x) && inside(at(1), y)
                };
                let layers = faces.iter().filter(covers).count();
                if !sheet.sheer {
                    assert!(layers > 0, "{sheet:?} en {x}, {y}");
                } else if y < high {
                    assert_eq!(layers, usize::from(y > low), "{sheet:?} en {x}, {y}");
                }
            }
        }
    }

    #[test]
    fn strips_follow_the_cloth() {
        let test = Test(1.0);
        for sheet in Sheet::all() {
            let drawn = Drawn(&test, sheet);
            let spans: Vec<_> = sheet.levels().windows(2).flat_map(|span| (0..STRIPS).map(move |n| (n, span[0], span[1]))).collect();
            for ((strip, from, to), (_, place)) in spans.into_iter().zip(placed(sheet, &drawn)) {
                let x = 2.0 * strip as f32;
                let plane = sheet.plane(strip);
                let point = |edge: f32, height: f32| [test.x(edge, height), height, plane + test.z(edge, height)];
                let middle = |height: f32| {
                    let (a, b) = (point(x, height), point(x + 2.0, height));
                    [0, 1, 2].map(|n| (a[n] + b[n]) / 2.0)
                };
                // El eje de la tira va de donde dice la tela arriba a donde dice abajo.
                assert!(near(place([0.0; 3]), middle(from), 0.001), "{sheet:?} {strip}");
                assert!(near(place([0.0, to - from, 0.0]), middle(to), 0.001), "{sheet:?} {strip}");
                // Y sus bordes quedan donde los de sus vecinas.
                for (side, edge) in [(-1.0, x), (1.0, x + 2.0)] {
                    for (y, height) in [(0.0, from), (to - from, to)] {
                        let (got, wanted) = (place([side, y, 0.0]), point(edge, height));
                        assert!((got[0] - wanted[0]).abs() < 0.2, "{sheet:?} {strip}: {got:?} {wanted:?}");
                        if sheet.fine {
                            assert!((got[1] - wanted[1]).abs() < 0.001, "{sheet:?} {strip}: {got:?} {wanted:?}");
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn a_leaning_strip_has_no_steps() {
        // Muy apartada y muy inclinada, el borde de abajo de un trozo es el de arriba del siguiente.
        let (from, joint, to) = ([5.0, 16.0, 7.0], [8.5, 8.0, 4.0], [7.0, 0.0, 9.0]);
        let width = [0.9, 0.6];
        let upper = Hung { from, to: joint, width, length: 8.0, thin: 1.0 };
        let lower = Hung { from: joint, to, width, length: 8.0, thin: 1.0 };
        let place = |hung: Hung| {
            let [outer, inner] = hung.lean(1).map(Pose::matrix);
            move |v| apply(&outer, apply(&inner, v))
        };
        let (upper, lower) = (place(upper), place(lower));
        for side in [-1.0, 0.0, 1.0] {
            let edge = [joint[0] + side * width[0] / 2.0, joint[1], joint[2] + side * width[1] / 2.0];
            assert!(near(upper([side, -8.0, 0.0]), edge, 0.001), "{:?} {edge:?}", upper([side, -8.0, 0.0]));
            assert!(near(lower([side, 0.0, 0.0]), edge, 0.001), "{:?} {edge:?}", lower([side, 0.0, 0.0]));
        }
        // El grosor sigue siendo perpendicular a la tira.
        let thick = {
            let (a, b) = (upper([0.0; 3]), upper([0.0, 0.0, 1.0]));
            [0, 1, 2].map(|n| b[n] - a[n])
        };
        let down = [0, 1, 2].map(|n| joint[n] - from[n]);
        assert!((0..3).map(|n| thick[n] * down[n]).sum::<f32>().abs() < 0.001);
        assert!((thick.iter().map(|n| n * n).sum::<f32>() - 1.0).abs() < 0.001 && thick[2] > 0.0, "{thick:?}");
    }

    #[test]
    fn folds_grow_from_the_ends_of_the_row() {
        for fold in Fold::all() {
            let (patch, width) = (fold.patch(), fold.width());
            for (at_left, wall) in [(true, 16.0), (false, 0.0)] {
                for open in [0.1, 0.5, 1.0] {
                    let place = fold.pose(at_left, open).matrix();
                    let xs: Vec<f32> = patch.faces.iter().flat_map(|face| face.corners).map(|v| apply(&place, v)[0]).collect();
                    let (low, high) = (xs.iter().copied().fold(f32::MAX, f32::min), xs.iter().copied().fold(f32::MIN, f32::max));
                    let (start, end) = if at_left { (wall - width * open, wall) } else { (wall, wall + width * open) };
                    assert!((low - start).abs() < 0.001 && (high - end).abs() < 0.001, "{fold:?}");
                }
            }
        }
    }

    #[test]
    fn it_turns_like_the_block_does() {
        // Un punto cualquiera de la pieza, girado como lo gira el juego, está donde dicen las medidas.
        let (x, y, z) = (3.0, 5.0, 11.0);
        for facing in Facing::ALL {
            for pos in [[0, 0, 0], [7, -3, -12]] {
                let (angle, by) = turn(facing);
                let (sin, cos) = angle.sin_cos();
                let world = [x * cos + z * sin + by[0], y + by[1], z * cos - x * sin + by[2]];
                let world = [0, 1, 2].map(|n| f64::from(pos[n]) + f64::from(world[n]) / 16.0);
                let (at, start) = (along(facing, world), corner(facing, pos));
                for (n, wanted) in [x, z, y].into_iter().enumerate() {
                    assert!((at[n] - start[n] - f64::from(wanted)).abs() < 0.001, "{facing:?}: {at:?} {start:?}");
                }
            }
        }
    }
}
