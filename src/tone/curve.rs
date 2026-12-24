//! Five equally spaced tonal anchors. Fixed input positions keep curves easy
//! to drag and guarantee a single output for every byte. A shape-preserving
//! Hermite spline handles both smooth S-curves and flat highlight roll-off.
pub const INPUT: [u8; 5] = [0, 64, 128, 192, 255];

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Curve(pub [u8; 5]);

impl Default for Curve {
    fn default() -> Self {
        Self(INPUT)
    }
}

impl Curve {
    pub const LINEAR: Self = Self(INPUT);
    pub const LIFT: Self = Self([0, 97, 147, 197, 255]);
    pub const SOFT: Self = Self([12, 70, 128, 185, 243]);
    pub const CONTRAST: Self = Self([0, 45, 128, 210, 255]);
    pub const LIGHTS: Self = Self([0, 64, 124, 169, 239]);

    pub fn table(self) -> [u8; 256] {
        if self == Self::LINEAR {
            return std::array::from_fn(|i| i as u8);
        }
        let x = INPUT.map(f64::from);
        let y = self.0.map(f64::from);
        let dx: [f64; 4] = std::array::from_fn(|i| x[i + 1] - x[i]);
        let delta: [f64; 4] = std::array::from_fn(|i| (y[i + 1] - y[i]) / dx[i]);
        let mut slopes = [delta[0], 0., 0., 0., delta[3]];
        for i in 1..4 {
            let (a, b) = (delta[i - 1], delta[i]);
            // At local extrema or along flat sections, horizontal tangents
            // keep samples inside the two neighboring anchor values.
            if a * b > 0. {
                let wa = 2. * dx[i] + dx[i - 1];
                let wb = dx[i] + 2. * dx[i - 1];
                slopes[i] = (wa + wb) / (wa / a + wb / b);
            }
        }
        std::array::from_fn(|value| {
            let i = value / 64;
            let t = (value as f64 - x[i]) / dx[i];
            let u = 1. - t;
            let v = y[i] * (1. + 2. * t) * u * u
                + y[i + 1] * (1. + 2. * u) * t * t
                + dx[i] * t * u * (u * slopes[i] - t * slopes[i + 1]);
            v.round() as u8
        })
    }
}

/// First apply the shared curve, then the per-channel curves. The whole
/// pipeline compiles to three byte lookups per pixel, including levels.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Curves(pub [Curve; 4]);
impl Curves {
    pub fn blank(&self) -> bool {
        *self == Self::default()
    }
    pub fn first_change(&self) -> Option<usize> {
        self.0.iter().position(|c| *c != Curve::LINEAR)
    }
    pub(super) fn combine(self, base: [u8; 256]) -> [[u8; 256]; 3] {
        if self.blank() {
            return [base; 3];
        }
        let master = self.0[0].table();
        let shared = base.map(|x| master[x as usize]);
        std::array::from_fn(|channel| {
            let lut = self.0[channel + 1].table();
            shared.map(|v| lut[v as usize])
        })
    }
}
