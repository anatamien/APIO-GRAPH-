//! Isolate the structural path used by load_phases, before profile, LP and mass scaling.
//! Synthetic cells only. Each stored line represents a Friedel pair: I = 2 |F|².
//! Absolute oracles below are closed forms evaluated with 60-digit decimal arithmetic
//! using the neutral C and O coefficients as printed in src/it92.tsv, s² = 1/(4d²).
//! See <https://dictionary.iucr.org/Structure_factor> and
//! <https://dictionary.iucr.org/Reflection_conditions>.

use apio_xrd::crystal::Phase;
use std::{collections::BTreeMap, path::Path};

type Hkl = [i32; 3];

fn lines(cell: [f64; 4], group: &str, sites: &str, dmin: f64) -> BTreeMap<Hkl, f64> {
    let [a, b, c, beta] = cell;
    let cif = format!(
        "data_synthetic
_cell_length_a {a}
_cell_length_b {b}
_cell_length_c {c}
_cell_angle_alpha 90
_cell_angle_beta {beta}
_cell_angle_gamma 90
_space_group_name_H-M_alt '{group}'
loop_
_atom_site_label
_atom_site_type_symbol
_atom_site_fract_x
_atom_site_fract_y
_atom_site_fract_z
_atom_site_occupancy
_atom_site_B_iso_or_equiv
{sites}
"
    );
    let phase = Phase::read_text(Path::new("synthetic.cif"), &cif, dmin).unwrap();
    let mut result = BTreeMap::new();
    for line in phase.lines {
        let hkl = line
            .hkl
            .map(|v| {
                assert_eq!(v.fract(), 0.0, "non-integral index {v}");
                v as i32
            })
            .into();
        assert!(
            result.insert(hkl, line.intensity).is_none(),
            "duplicate {hkl:?}"
        );
    }
    result
}

fn check(hkl: Hkl, actual: f64, expected: f64) {
    assert!(
        (actual - expected).abs() <= 1e-10 * expected,
        "{hkl:?}: got {actual}, expected {expected}"
    );
}

#[test]
fn face_centered_special_site_has_only_unmixed_indices_and_exact_powder_multiplicities() {
    // At 4a the 192 operations give only four atoms. Their phases sum to 4
    // for unmixed parity, zero otherwise. dmin selects 0 < h²+k²+l² <= 14.
    let p = lines([5., 5., 5., 90.], "F m -3 m", "C1 C 0 0 0 1 0", 1.3);
    // (h²+k²+l², full multiplicity, 2 (4 f_C(n/100))²).
    let shells = [
        (3, 8, 498.7780224310976),
        (4, 6, 405.4699843032187),
        (8, 12, 222.03673150300412),
        (11, 24, 165.7577163239069),
        (12, 8, 153.50346994544256),
    ];
    let mut counts = [0; 5];
    for (&hkl, &value) in &p {
        let [h, k, l] = hkl;
        assert!(h > 0 || (h == 0 && (k > 0 || (k == 0 && l > 0))));
        assert!(
            h % 2 == k.abs() % 2 && h % 2 == l.abs() % 2,
            "forbidden {hkl:?}"
        );
        let n = h * h + k * k + l * l;
        let i = shells
            .iter()
            .position(|&(q, _, _)| q == n)
            .expect("unexpected shell");
        counts[i] += 2;
        check(hkl, value, shells[i].2);
    }
    assert_eq!(counts, shells.map(|(_, m, _)| m));
}

#[test]
fn screw_and_glide_extinctions_do_not_remove_general_reflections() {
    // P 1 21/c 1: inversion pairs ±(x,y,z), ±(-x,y+1/2,-z+1/2).
    let cell = [6., 7., 8., 120.];
    let p = lines(cell, "P 1 21/c 1", "C1 C .0625 .0625 .0625 1 0", 1.65);
    for hkl in [[0, 1, 0], [0, 3, 0], [0, 0, 1], [1, 0, 1], [1, 0, -1]] {
        assert!(!p.contains_key(&hkl), "forbidden {hkl:?}");
    }
    // Even k on 0k0, even l on h0l, but neither restriction on 111.
    // 4s² = (h²/36 + l²/64 + hl/48) / (3/4) + k²/49.
    for (hkl, expected) in [
        ([0, 2, 0], 313.3097979820422),
        ([1, 0, 2], 55.0958710229163),
        ([1, 0, -2], 597.3678664640861),
        ([1, 1, 1], 230.43558154377874),
    ] {
        check(hkl, p[&hkl], expected);
    }
    // Expand by hand in P1 and translate all four sites by (1/4,3/8,1/2).
    // Only the complex phase of F changes, never the intensities.
    let expanded = lines(
        cell,
        "P 1",
        "C1 C .3125 .4375 .5625 1 0
C2 C .1875 .9375 .9375 1 0
C3 C .1875 .3125 .4375 1 0
C4 C .3125 .8125 .0625 1 0",
        1.65,
    );
    assert_eq!(p.len(), expanded.len());
    for (hkl, value) in expanded {
        check(hkl, p[&hkl], value);
    }
}

#[test]
fn mixed_site_and_quarter_translation_add_amplitudes_not_intensities() {
    let p = lines(
        [8., 7., 6., 90.],
        "P 1",
        "C1 C 0 0 0 .375 1.5
O1 O 0 0 0 .625 .5
O2 O .25 0 0 .25 2",
        1.99,
    );
    // s²=h²/256, A=.375 f_C exp(-1.5s²)+.625 f_O exp(-.5s²),
    // B=.25 f_O exp(-2s²). At h = 1,2,4, F = A+iB, A-B, A+B.
    for (h, expected) in [
        (1, 102.21867340209914),
        (2, 37.41092614843595),
        (4, 49.607606177882026),
    ] {
        check([h, 0, 0], p[&[h, 0, 0]], expected);
    }
}

#[test]
fn occupancy_contrast_lifts_body_centering_cancellation_in_a_primitive_cell() {
    // Keep the weak 100 well above the legacy 1e-6 * Imax reporting cutoff.
    let cell = [5., 5., 5., 90.];
    let equal = lines(cell, "P 1", "C1 C 0 0 0 1 0\nC2 C .5 .5 .5 1 0", 1.3);
    let unequal = lines(cell, "P 1", "C1 C 0 0 0 1 0\nC2 C .5 .5 .5 .997 0", 1.3);
    assert!(!equal.contains_key(&[1, 0, 0]));
    // Odd h+k+l gives (1-occ) f_C, even gives (1+occ) f_C.
    check(
        [1, 0, 0],
        *unequal.get(&[1, 0, 0]).expect("missing weak 100"),
        0.00046958453241015024,
    );
    check(
        [1, 1, 0],
        unequal[&[1, 1, 0]],
        equal[&[1, 1, 0]] * (1.997_f64 / 2.).powi(2),
    );
}
