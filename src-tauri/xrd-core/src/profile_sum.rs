use std::collections::HashMap;

pub(crate) struct Line {
    pub center: f64,
    pub gaussian: f64,
    pub lorentzian: f64,
    pub area: f64,
}

// Bounded independently of grid length. No full reflection × grid matrix.
const CACHE_BYTES: usize = 2 * 1024 * 1024;
fn tile_len(shapes: usize) -> usize {
    if shapes == 0 {
        return 0;
    }
    (CACHE_BYTES / 8 / shapes).min(2048)
}

/// Share density evaluations only for bit-identical geometries. Reflection
/// areas are deliberately NOT combined: each point keeps its original order
/// of floating-point additions, including contributions too small to affect it.
pub(crate) fn sum(
    x: &[f64],
    lines: &[Line],
    mut density: impl FnMut(f64, f64, f64) -> f64,
) -> Vec<f64> {
    sum_prepared(
        x,
        lines,
        |line| (line.center, line.gaussian, line.lorentzian),
        |sample, &(center, g, l)| density(sample - center, g, l),
    )
}

/// Geometry preparation is bounded to one unique kernel per tile, never a
/// kernel per reflection retained for the whole grid. FCJ's center key is its
/// unshifted Bragg angle; the final zero shift is captured immutably by prepare.
pub(crate) fn sum_prepared<K>(
    x: &[f64],
    lines: &[Line],
    mut prepare: impl FnMut(&Line) -> K,
    mut density: impl FnMut(f64, &K) -> f64,
) -> Vec<f64> {
    let mut result = vec![0.; x.len()];
    if lines.is_empty() {
        return result;
    }
    let mut indices = HashMap::new();
    let mut shapes = Vec::new();
    let ids: Vec<_> = lines
        .iter()
        .map(|line| {
            let key = [
                line.center.to_bits(),
                line.gaussian.to_bits(),
                line.lorentzian.to_bits(),
            ];
            *indices.entry(key).or_insert_with(|| {
                shapes.push(line);
                shapes.len() - 1
            })
        })
        .collect();
    let tile = tile_len(shapes.len());
    // At low reuse the extra memory traffic cannot pay for itself.
    if tile == 0 || shapes.len() * 4 > lines.len() * 3 {
        for line in lines {
            let kernel = prepare(line);
            for (i, sample) in result.iter_mut().enumerate() {
                *sample += line.area * density(x[i], &kernel);
            }
        }
        return result;
    }
    let mut cache = vec![0.; shapes.len() * tile];
    for start in (0..x.len()).step_by(tile) {
        let length = tile.min(x.len() - start);
        for (j, line) in shapes.iter().enumerate() {
            let kernel = prepare(line);
            for i in 0..length {
                cache[j * tile + i] = density(x[start + i], &kernel);
            }
        }
        for (line, &id) in lines.iter().zip(&ids) {
            for i in 0..length {
                result[start + i] += line.area * cache[id * tile + i];
            }
        }
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prepared_kernels_use_physical_centers_and_are_released_per_tile() {
        // These distinct physical centers can round to the same shifted value.
        let b = 16.0_f64;
        let next = f64::from_bits(b.to_bits() + 1);
        let zero = 1e16;
        assert_eq!(b + zero, next + zero);
        let lines = [
            Line {
                center: b,
                gaussian: 0.2,
                lorentzian: 0.3,
                area: 1.,
            },
            Line {
                center: next,
                gaussian: 0.2,
                lorentzian: 0.3,
                area: 1.,
            },
        ];
        let mut prepared = Vec::new();
        let result = sum_prepared(
            &[0., 1.],
            &lines,
            |line| {
                prepared.push(line.center.to_bits());
                line.center
            },
            |x, b| x + b,
        );
        assert_eq!(prepared, vec![b.to_bits(), next.to_bits()]);
        assert_eq!(result, vec![b + next, (1. + b) + (1. + next)]);
    }

    #[test]
    fn repeated_shapes_reuse_densities_without_changing_one_addition() {
        let x: Vec<_> = (0..7001).map(|i| i as f64 * 0.01).collect();
        let lines: Vec<_> = (0..53)
            .map(|i| Line {
                center: 20. + (i % 3) as f64,
                gaussian: 0.2,
                lorentzian: 0.35,
                area: if i % 2 == 0 { 1e5 } else { 1e-10 } * (i + 1) as f64,
            })
            .collect();
        let mut scalar = vec![0.; x.len()];
        for line in &lines {
            for (i, sample) in scalar.iter_mut().enumerate() {
                *sample += line.area
                    * crate::profile::voigt(x[i] - line.center, line.gaussian, line.lorentzian)
                        .unwrap();
            }
        }
        let mut calls = 0;
        let fast = sum(&x, &lines, |offset, g, l| {
            calls += 1;
            crate::profile::voigt(offset, g, l).unwrap()
        });
        assert_eq!(
            fast.iter().map(|v| v.to_bits()).collect::<Vec<_>>(),
            scalar.iter().map(|v| v.to_bits()).collect::<Vec<_>>()
        );
        assert_eq!(calls, x.len() * 3);
        assert!(tile_len(3) * 3 * 8 <= CACHE_BYTES);
        assert_eq!(tile_len(CACHE_BYTES / 8 + 1), 0);
    }

    #[test]
    fn distinct_and_nearby_shapes_are_not_merged() {
        let x = [-0., 0.1, 0.7];
        let lines: Vec<_> = [0.2_f64, f64::from_bits(0.2_f64.to_bits() + 1), 0.3]
            .into_iter()
            .map(|g| Line {
                center: 0.,
                gaussian: g,
                lorentzian: 0.4,
                area: 1.,
            })
            .collect();
        let mut calls = 0;
        let values = sum(&x, &lines, |o, g, l| {
            calls += 1;
            crate::profile::voigt(o, g, l).unwrap()
        });
        assert_eq!(calls, x.len() * lines.len());
        assert!(values.iter().all(|v| v.is_finite()));
        assert_eq!(sum(&x, &[], |_, _, _| unreachable!()), vec![0.; x.len()]);
    }
}
