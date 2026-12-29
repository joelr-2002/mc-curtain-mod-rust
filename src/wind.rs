//! El viento que balancea las cortinas que dan al aire libre, sin el juego detrás.

use crate::cloth::EDGES;
use crate::curtain::{Facing, Hang, Pos};
use std::f64::consts::{FRAC_PI_4, TAU};

/// Un grado, en lo que se aparta la tela por cada píxel que cuelga.
const DEGREE: f32 = std::f32::consts::PI / 180.0;

/// Lo largas que son las ondas que recorren la tela a lo ancho, en píxeles: la lenta, la rápida y la
/// que baja por ella.
const LONG: f64 = 90.0;
const SHORT: f64 = 38.0;
const FALLING: f64 = 56.0;

/// Lo más que se aparta la tela, en píxeles: al aire, y con un bloque justo al lado.
const LOOSE: f32 = 20.0;
const TIGHT: f32 = 6.5;

/// Hasta cuántos bloques de distancia se busca el aire libre desde una cortina, y cuánto viento
/// llega según lo lejos que esté.
const SHELTER: [f32; 4] = [1.0, 0.8, 0.6, 0.4];

/// Las piezas de una cortina en las que se mira, como mucho.
const SAMPLES: usize = 16;

/// El viento en un instante.
#[derive(Clone, Copy, Debug)]
pub struct Wind {
    /// La fuerza que tiene, 1 si hace buen tiempo.
    strength: f32,
    /// Las rachas, de 0.2 a 1.
    gust: f32,
    /// Hacia dónde sopla: x y z.
    blows: [f32; 2],
    /// Por dónde va cada onda.
    phases: [f64; 3],
}

/// Cómo le da el viento a una cortina.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Exposure {
    /// Cuánto le da, de 0 a 1.
    pub wind: f32,
    /// Si tiene un bloque justo delante y justo detrás.
    pub blocked: [bool; 2],
}

/// Lo que hay alrededor de una cortina.
pub trait Around {
    /// Si el bloque de `pos` no deja pasar el viento que va hacia `facing` o que viene de allí.
    fn stops(&self, pos: Pos, facing: Facing) -> bool;
    /// Si no hay nada encima del bloque de `pos`.
    fn is_outside(&self, pos: Pos) -> bool;
}

impl Exposure {
    /// La de una cortina hecha de las piezas `pieces`, que mira hacia `facing`.
    pub fn of(pieces: &[Pos], facing: Facing, hang: Hang, around: &impl Around) -> Self {
        let mut found = Self::default();
        let step = pieces.len().div_ceil(SAMPLES).max(1);
        let seen = pieces.iter().step_by(step);
        let count = seen.len() as f32;
        for pos in seen {
            let mut best: f32 = 0.0;
            for (side, towards) in [facing, facing.opposite()].into_iter().enumerate() {
                // Por detrás de una cortina de pared no corre el aire.
                if side == 1 && hang == Hang::Wall {
                    found.blocked[1] = true;
                    continue;
                }
                let mut cell = *pos;
                for (n, arrives) in SHELTER.into_iter().enumerate() {
                    cell = towards.step(cell);
                    if around.stops(cell, facing) {
                        found.blocked[side] |= n == 0;
                        break;
                    }
                    if around.is_outside(cell) {
                        best = best.max(arrives);
                        break;
                    }
                }
            }
            found.wind += best / count;
        }
        // Basta con que le dé a buena parte de la cortina para que se mueva toda.
        found.wind = (1.5 * found.wind).min(1.0);
        found
    }
}

/// El seno de `phase`, de `phase + step`, de `phase + 2 * step`...
fn wave(phase: f64, step: f64) -> [f32; EDGES] {
    let (mut sin, mut cos) = (phase.rem_euclid(TAU) as f32).sin_cos();
    let (turn_sin, turn_cos) = (step as f32).sin_cos();
    std::array::from_fn(|_| {
        let now = sin;
        (sin, cos) = (sin * turn_cos + cos * turn_sin, cos * turn_cos - sin * turn_sin);
        now
    })
}

impl Wind {
    /// El que hace a los `time` segundos, con lo que llueva y truene, de 0 a 1.
    pub fn at(time: f64, rain: f32, thunder: f32) -> Self {
        let turn = |rate: f64, start: f64| (rate * time + start).rem_euclid(TAU).sin() as f32;
        let heading = FRAC_PI_4 as f32 + 0.5 * turn(0.05, 0.0) + 0.3 * turn(0.13, 1.0);
        Self {
            strength: 1.0 + 0.6 * rain + 0.6 * thunder,
            gust: 0.6 + 0.25 * turn(0.45, 0.0) + 0.15 * turn(1.13, 2.0),
            blows: [heading.cos(), heading.sin()],
            phases: [TAU * time / 2.4, TAU * time / 1.1, TAU * time / 1.7],
        }
    }

    /// Lo que aparta hacia atrás la tela que cuelga `below` píxeles por debajo de la barra, en cada
    /// borde de las tiras de una pieza. `corner` es donde está la pieza, con
    /// [`cloth::corner`](crate::cloth::corner).
    pub fn depths(
        &self,
        facing: Facing,
        hang: Hang,
        corner: [f64; 3],
        below: f32,
        blocked: [bool; 2],
    ) -> [f32; EDGES] {
        if below <= 0.0 {
            return [0.0; EDGES];
        }
        // Las cortinas que están una detrás de otra no van a la vez.
        let [across, depth, _] = corner;
        let start = 0.06 * depth;
        let phase = |wave: usize, length: f64| self.phases[wave] - TAU * across / length - start;
        let slow = wave(phase(0, LONG), -2.0 * TAU / LONG);
        let quick = wave(phase(1, SHORT), -2.0 * TAU / SHORT);
        let falling = wave(phase(2, 1.6 * LONG) - TAU * f64::from(below) / FALLING, -1.25 * TAU / LONG);
        let ripple = 0.8 * (below / 16.0).min(1.0);

        let back = facing.opposite().normal();
        let ahead = self.blows[0] * back[0] as f32 + self.blows[1] * back[2] as f32;
        let room = blocked.map(|blocked| if blocked { TIGHT } else { LOOSE });
        std::array::from_fn(|n| {
            let (slow, quick, falling) = (slow[n], quick[n], falling[n]);
            let away = match hang {
                Hang::Center => {
                    let lean = self.gust * (6.0 * ahead + 3.5 * slow) + 1.5 * quick;
                    below * DEGREE * lean + ripple * falling
                }
                // Solo se separa de la pared.
                Hang::Wall => {
                    let lean = 2.0 + 2.2 * (1.0 + slow) + 0.7 * (1.0 + quick);
                    -self.gust * (below * DEGREE * lean + 0.5 * ripple * (1.0 + falling))
                }
            };
            let away = self.strength * away;
            away / (1.0 + away.abs() / room[usize::from(away > 0.0)])
        })
    }
}

/// Lo que se nota el viento en la tela que está en `point`, vista desde `camera`, en bloques: entero
/// hasta la primera distancia de `sight` y nada a partir de la segunda. Lejos se queda quieta, igual que
/// la que ya no se anima.
pub fn in_sight(point: [f64; 3], camera: [f64; 3], sight: [f64; 2]) -> f32 {
    let [near, far] = sight;
    if near >= far {
        return 0.0;
    }
    let away = (0..3).map(|n| (point[n] - camera[n]).powi(2)).sum::<f64>().sqrt();
    crate::touch::smooth(((far - away) / (far - near)) as f32)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cloth;

    const FREE: [bool; 2] = [false; 2];

    /// Todo lo que hace el viento durante un rato en una pieza.
    fn seen(hang: Hang, pos: Pos, below: f32, rain: f32, blocked: [bool; 2]) -> Vec<[f32; EDGES]> {
        let corner = cloth::corner(Facing::North, pos);
        (0..4000)
            .map(|n| Wind::at(f64::from(n) / 20.0, rain, 0.0).depths(Facing::North, hang, corner, below, blocked))
            .collect()
    }

    fn range(seen: &[[f32; EDGES]]) -> (f32, f32) {
        let all = || seen.iter().flatten().copied();
        (all().fold(f32::MAX, f32::min), all().fold(f32::MIN, f32::max))
    }

    #[test]
    fn it_moves_the_cloth_and_not_the_bar() {
        assert_eq!(range(&seen(Hang::Center, [3, 0, 9], 0.0, 0.0, FREE)), (0.0, 0.0));
        let (low, high) = range(&seen(Hang::Center, [3, 0, 9], 30.0, 0.0, FREE));
        assert!(high - low > 3.0 && low > -9.0 && high < 9.0, "{low} {high}");
        // Con lluvia, más; y nunca más de lo que cabe.
        let rainy = range(&seen(Hang::Center, [3, 0, 9], 30.0, 1.0, FREE));
        assert!(rainy.1 - rainy.0 > 1.2 * (high - low), "{rainy:?}");
        let (low, high) = range(&seen(Hang::Center, [3, 0, 9], 200.0, 1.0, [true, true]));
        assert!(low > -TIGHT && high < TIGHT, "{low} {high}");
    }

    #[test]
    fn a_curtain_on_a_wall_never_goes_through_it() {
        let (low, high) = range(&seen(Hang::Wall, [3, 0, 9], 30.0, 1.0, [false, true]));
        assert!(low < -2.0 && high <= 0.0, "{low} {high}");
    }

    #[test]
    fn neighbours_move_together() {
        let wind = Wind::at(123.4, 0.5, 0.0);
        for facing in Facing::ALL {
            let left = facing.turned(1).step([5, 1, 7]);
            for hang in [Hang::Center, Hang::Wall] {
                let depths = |pos| wind.depths(facing, hang, cloth::corner(facing, pos), 30.0, FREE);
                let (own, beside) = (depths([5, 1, 7]), depths(left));
                assert!((own[EDGES - 1] - beside[0]).abs() < 0.01, "{facing:?}: {own:?} {beside:?}");
            }
        }
    }

    #[test]
    fn it_has_no_jumps() {
        for hang in [Hang::Center, Hang::Wall] {
            for pair in seen(hang, [0, 0, 0], 30.0, 1.0, FREE).windows(2) {
                assert!((0..EDGES).all(|n| (pair[0][n] - pair[1][n]).abs() < 1.6), "{pair:?}");
            }
        }
    }

    /// Una casa de 5 por 5 con el techo a la altura 3: fuera de ella, al aire libre.
    struct House {
        door: bool,
    }
    impl House {
        fn is_inside(pos: Pos) -> bool {
            (-2..=2).contains(&pos[0]) && (-2..=2).contains(&pos[2])
        }
    }
    impl Around for House {
        fn stops(&self, pos: Pos, _: Facing) -> bool {
            let wall = pos[0].abs().max(pos[2].abs()) == 2;
            wall && !(self.door && pos[0] == 0 && pos[2] == -2)
        }
        fn is_outside(&self, pos: Pos) -> bool {
            !Self::is_inside(pos)
        }
    }

    #[test]
    fn only_the_open_air_moves_it() {
        let wind = |pos: Pos, facing, hang, door| Exposure::of(&[pos, [pos[0], 1, pos[2]]], facing, hang, &House { door });
        // En la puerta, y colgada por fuera de la pared: al aire.
        assert_eq!(wind([0, 0, -2], Facing::North, Hang::Center, true).wind, 1.0);
        assert_eq!(wind([0, 0, -3], Facing::North, Hang::Wall, false), Exposure { wind: 1.0, blocked: [false, true] });
        // Dentro, no, salvo que haya cerca una puerta abierta.
        assert_eq!(wind([0, 0, -1], Facing::South, Hang::Wall, false).wind, 0.0);
        assert_eq!(wind([0, 0, 0], Facing::North, Hang::Center, false), Exposure::default());
        let near = wind([0, 0, 0], Facing::North, Hang::Center, true).wind;
        assert!(near > 0.5 && near < 1.0, "{near}");
    }

    #[test]
    fn it_calms_down_far_away() {
        let seen = |away, sight| in_sight([0.0; 3], [0.0, away, 0.0], sight);
        assert_eq!([10.0, 30.0].map(|away| seen(away, [18.0, 28.0])), [1.0, 0.0]);
        assert_eq!(seen(0.0, [0.0; 2]), 0.0);
    }
}
