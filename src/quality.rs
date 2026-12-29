//! Cuánto se mueve la tela, según lo que pida quien juega y lo que aguante su ordenador, sin el juego
//! detrás.

/// El ajuste de la página del mod y sus opciones: la primera es automática y las demás van de más a
/// menos movimiento.
pub const SETTING: &str = "movement";
pub const OPTIONS: [&str; 4] = ["auto", "full", "reduced", "minimal"];

/// Cuánto se mueve la tela.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum Level {
    /// Solo al abrirse y al cerrarse.
    Minimal,
    /// También con el viento y con quien la cruza, pero solo de cerca.
    Reduced,
    #[default]
    Full,
}

impl Level {
    /// El de la opción número `choice`; `None` si es la automática.
    pub fn chosen(choice: u32) -> Option<Self> {
        match choice {
            1 => Some(Self::Full),
            2 => Some(Self::Reduced),
            3 => Some(Self::Minimal),
            _ => None,
        }
    }

    /// A cuántos bloques de quien juega deja de estar suelta la tela.
    pub fn reach(self) -> i32 {
        match self {
            Self::Full => 32,
            Self::Reduced => 16,
            Self::Minimal => 0,
        }
    }

    /// Las piezas sueltas que puede haber en un nivel: las más cercanas.
    pub fn most(self) -> usize {
        match self {
            Self::Full => 400,
            Self::Reduced => 120,
            Self::Minimal => 0,
        }
    }

    /// Hasta dónde se nota todo el viento y dónde deja de notarse, en bloques. Es antes de que se
    /// recoja la tela: así no se ve el cambio.
    pub fn sight(self) -> [f64; 2] {
        match self {
            Self::Full => [18.0, 28.0],
            Self::Reduced => [8.0, 14.0],
            Self::Minimal => [0.0, 0.0],
        }
    }

    /// Cuántos pueden apartarla a la vez, además de los jugadores.
    pub fn crowd(self) -> usize {
        match self {
            Self::Full => 40,
            Self::Reduced => 12,
            Self::Minimal => 0,
        }
    }

    /// Cada cuántos ticks se vuelve a mirar la luz que le da.
    pub fn lit(self) -> f64 {
        match self {
            Self::Full => 5.0,
            Self::Reduced | Self::Minimal => 10.0,
        }
    }

    fn lower(self) -> Self {
        match self {
            Self::Full => Self::Reduced,
            _ => Self::Minimal,
        }
    }

    fn higher(self) -> Self {
        match self {
            Self::Minimal => Self::Reduced,
            _ => Self::Full,
        }
    }
}

/// Las opciones gráficas del juego que dicen si se prefiere ir ligero.
#[derive(Clone, Copy, Debug)]
pub struct Graphics {
    /// 0 si salen todas las partículas, 1 si menos y 2 si las mínimas.
    pub particles: u8,
    pub smooth_lighting: bool,
    pub entity_distance: f32,
    /// Los fotogramas por segundo a los que se ha limitado el juego, si se ha limitado.
    pub limit: Option<f32>,
}

impl Graphics {
    /// El nivel que les corresponde.
    fn level(self) -> Level {
        let light = self.particles.min(2) + u8::from(!self.smooth_lighting) + u8::from(self.entity_distance < 0.9);
        match light {
            0..=1 => Level::Full,
            2..=3 => Level::Reduced,
            _ => Level::Minimal,
        }
    }
}

/// Lo que tarda en dibujarse una pieza suelta en un ordenador modesto, en segundos, y a partir de qué
/// parte del fotograma merece la pena ahorrárselo.
const COST: f32 = 60e-6;
const SHARE: f32 = 0.08;

/// Los fotogramas por segundo por debajo de los cuales el juego va lento.
const SLOW: f32 = 40.0;

/// Los segundos que tiene que ir lento para bajar un nivel, y los que tiene que ir bien para subirlo: la
/// primera vez y como mucho.
const TIRED: u32 = 4;
const RESTED: [u32; 2] = [20, 600];

/// El nivel automático.
#[derive(Clone, Debug)]
pub struct Tuner {
    /// Lo que se ha bajado de lo que piden las opciones.
    level: Level,
    slow: u32,
    well: u32,
    rest: u32,
}

impl Default for Tuner {
    fn default() -> Self {
        Self { level: Level::Full, slow: 0, well: 0, rest: RESTED[0] }
    }
}

impl Tuner {
    /// Pasa un segundo a `fps` fotogramas, con `pieces` piezas sueltas a la vista.
    pub fn second(&mut self, graphics: Graphics, fps: f32, pieces: usize) {
        let goal = graphics.limit.map_or(SLOW, |limit| SLOW.min(0.75 * limit));
        let share = pieces as f32 * COST * fps;
        self.slow = if fps < goal && share >= SHARE { self.slow + 1 } else { 0 };
        self.well = if fps > 1.3 * goal { self.well + 1 } else { 0 };
        // Se compara con lo que se ve ahora, que puede ser menos de lo que ya se ha bajado.
        let seen = self.level(graphics);
        if self.slow >= TIRED {
            self.level = seen.lower();
            (self.slow, self.well) = (0, 0);
            // Si hay que volver a bajarlo, se tarda más en volver a probar.
            self.rest = (2 * self.rest).min(RESTED[1]);
        } else if self.well >= self.rest && self.level < Level::Full {
            self.level = self.level.higher();
            self.well = 0;
        }
    }

    pub fn level(&self, graphics: Graphics) -> Level {
        self.level.min(graphics.level())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FANCY: Graphics = Graphics { particles: 0, smooth_lighting: true, entity_distance: 1.0, limit: None };

    fn after(tuner: &mut Tuner, graphics: Graphics, seconds: u32, fps: f32, pieces: usize) -> Level {
        (0..seconds).for_each(|_| tuner.second(graphics, fps, pieces));
        tuner.level(graphics)
    }

    #[test]
    fn it_follows_the_graphics_options() {
        let level = |particles, smooth_lighting, entity_distance| {
            Tuner::default().level(Graphics { particles, smooth_lighting, entity_distance, limit: None })
        };
        assert_eq!(level(0, true, 1.0), Level::Full);
        assert_eq!(level(1, true, 1.0), Level::Full);
        assert_eq!(level(1, false, 0.75), Level::Reduced);
        assert_eq!(level(2, false, 0.5), Level::Minimal);
    }

    #[test]
    fn it_goes_down_only_if_the_curtains_weigh() {
        assert_eq!(after(&mut Tuner::default(), FANCY, 60, 25.0, 4), Level::Full);
        assert_eq!(after(&mut Tuner::default(), FANCY, 60, 90.0, 400), Level::Full);
        assert_eq!(after(&mut Tuner::default(), FANCY, 4, 25.0, 200), Level::Reduced);
        assert_eq!(after(&mut Tuner::default(), FANCY, 9, 25.0, 200), Level::Minimal);
        // Quien ha limitado el juego a 30 no va lento.
        let limited = Graphics { limit: Some(30.0), ..FANCY };
        assert_eq!(after(&mut Tuner::default(), limited, 60, 29.0, 400), Level::Full);
        // Un tirón suelto no cuenta.
        let mut tuner = Tuner::default();
        for _ in 0..20 {
            after(&mut tuner, FANCY, 2, 20.0, 400);
            assert_eq!(after(&mut tuner, FANCY, 1, 60.0, 400), Level::Full);
        }
    }

    #[test]
    fn it_goes_back_up_with_more_and_more_care() {
        let mut tuner = Tuner::default();
        after(&mut tuner, FANCY, TIRED, 25.0, 200);
        assert_eq!(after(&mut tuner, FANCY, 39, 80.0, 0), Level::Reduced);
        assert_eq!(after(&mut tuner, FANCY, 1, 80.0, 0), Level::Full);
        after(&mut tuner, FANCY, TIRED, 25.0, 200);
        assert_eq!(after(&mut tuner, FANCY, 79, 80.0, 0), Level::Reduced);
        assert_eq!(after(&mut tuner, FANCY, 1, 80.0, 0), Level::Full);
        // Ni sube ni baja si va justo.
        after(&mut tuner, FANCY, TIRED, 25.0, 200);
        assert_eq!(after(&mut tuner, FANCY, 2000, 45.0, 200), Level::Reduced);
    }

    #[test]
    fn the_wind_stops_before_the_cloth_is_gathered() {
        for level in [Level::Full, Level::Reduced] {
            let [near, far] = level.sight();
            assert!(near < far && far < f64::from(level.reach()));
        }
        let all: Vec<_> = (0..OPTIONS.len() as u32).map(Level::chosen).collect();
        assert_eq!(all, [None, Some(Level::Full), Some(Level::Reduced), Some(Level::Minimal)]);
    }
}
