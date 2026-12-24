//! Fit a bilinear field in sRGB from the perimeter. Robust reweighting
//! removes isolated subject pixels touching the edge. Require a clear win
//! over the ordinary flat background before trusting the fit.
use super::{Color, RgbaImage, lab};

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Ramp(pub [Color; 4]);

struct Sample {
    basis: [f64; 4],
    color: Color,
    weight: f64,
}

fn basis(x: f64, y: f64) -> [f64; 4] {
    [(1. - x) * (1. - y), x * (1. - y), (1. - x) * y, x * y]
}

// Solve the same four normal equations for all three channels.
fn solve(samples: &[Sample]) -> Option<[[f64; 3]; 4]> {
    let mut rows = [[0.; 7]; 4];
    for s in samples {
        for (row, &a) in rows.iter_mut().zip(&s.basis) {
            for (dst, b) in row
                .iter_mut()
                .zip(s.basis.into_iter().chain(s.color.map(f64::from)))
            {
                *dst += s.weight * a * b;
            }
        }
    }
    for i in 0..4 {
        let pivot = (i..4).max_by(|&a, &b| rows[a][i].abs().total_cmp(&rows[b][i].abs()))?;
        rows.swap(i, pivot);
        let scale = rows[i][i];
        if scale.abs() < 1e-6 {
            return None;
        }
        for v in &mut rows[i] {
            *v /= scale;
        }
        let unit = rows[i];
        for (j, row) in rows.iter_mut().enumerate() {
            if i == j {
                continue;
            }
            let f = row[i];
            for (a, b) in row.iter_mut().zip(unit) {
                *a -= f * b;
            }
        }
    }
    Some(rows.map(|r| [r[4], r[5], r[6]]))
}

fn predicted(model: [[f64; 3]; 4], b: [f64; 4]) -> Color {
    std::array::from_fn(|k| (0..4).map(|i| model[i][k] * b[i]).sum::<f64>().round() as u8)
}

fn distance(a: Color, b: Color) -> f32 {
    let a = lab(a);
    let b = lab(b);
    ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt()
}

impl Ramp {
    pub(super) fn detect(src: &RgbaImage, flat: Option<Color>) -> Option<(Self, u8)> {
        let (w, h) = src.dimensions();
        if w < 12 || h < 12 {
            return None;
        }
        let mut samples = Vec::new();
        let mut observe = |x, y| {
            let [r, g, b, a] = src[(x, y)].0;
            if a >= 240 {
                samples.push(Sample {
                    basis: basis(x as f64 / (w - 1) as f64, y as f64 / (h - 1) as f64),
                    color: [r, g, b],
                    weight: 1.,
                });
            }
        };
        let n = w.min(h).min(384);
        for i in 0..n {
            let x = i * (w - 1) / (n - 1);
            let y = i * (h - 1) / (n - 1);
            observe(x, 0);
            observe(x, h - 1);
            observe(0, y);
            observe(w - 1, y);
        }
        if samples.len() < 3 * n as usize {
            return None;
        }
        for limit in [52., 32., 20., 13., 9., 8.] {
            let model = solve(&samples)?;
            for s in &mut samples {
                let fit = predicted(model, s.basis);
                let error = fit
                    .into_iter()
                    .zip(s.color)
                    .map(|(a, b)| f64::from(a.abs_diff(b)).powi(2))
                    .sum::<f64>();
                s.weight = 1. / (1. + error / (limit * limit)).powi(2);
            }
        }
        let corners = solve(&samples)?.map(|c| c.map(|v| v.round() as u8));
        if !corners
            .iter()
            .any(|&a| corners.iter().any(|&b| distance(a, b) > 14.))
        {
            return None;
        }
        let model = corners.map(|c| c.map(f64::from));
        let score = |solid: Option<Color>| {
            let mut d: Vec<_> = samples
                .iter()
                .map(|s| distance(s.color, solid.unwrap_or_else(|| predicted(model, s.basis))))
                .collect();
            let k = d.len() * 4 / 5;
            *d.select_nth_unstable_by(k, f32::total_cmp).1
        };
        let error = score(None);
        if error > 8. || flat.is_some() && score(flat) < (error + 1.) * 2. {
            return None;
        }
        Some((
            Self(corners),
            (error * 1.6 + 5.).round().clamp(7., 20.) as u8,
        ))
    }

    pub fn color(self, x: f32, y: f32) -> Color {
        let [a, b, c, d] = self.0;
        let mix = |a: f32, b: f32, t: f32| a + (b - a) * t;
        std::array::from_fn(|k| {
            let l = mix(a[k] as f32, c[k] as f32, y);
            let r = mix(b[k] as f32, d[k] as f32, y);
            mix(l, r, x).round() as u8
        })
    }
}
