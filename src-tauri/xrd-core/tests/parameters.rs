use apio_xrd::parameters::{ParameterLink, ParameterOverride, ParameterRegistry, ParameterSpec};

fn spec(id: &str, value: f64, lower: f64, upper: f64) -> ParameterSpec {
    ParameterSpec {
        id: id.into(),
        label: id.into(),
        unit: "Å".into(),
        value,
        lower,
        upper,
        scale: 1.,
        refine: true,
    }
}
fn link(target: &str, source: &str, factor: f64, offset: f64) -> ParameterLink {
    ParameterLink {
        target: target.into(),
        source: source.into(),
        factor,
        offset,
    }
}

#[test]
fn linked_target_bounds_apply_to_resolved_value_not_unused_default() {
    let registry = ParameterRegistry::new(
        vec![spec("source", 0.42, 0.1, 1.), spec("target", 0.42, 0.1, 1.)],
        &[
            ParameterOverride {
                id: "source".into(),
                value: Some(0.7),
                ..Default::default()
            },
            ParameterOverride {
                id: "target".into(),
                lower: Some(0.6),
                upper: Some(0.8),
                ..Default::default()
            },
        ],
        &[link("target", "source", 1., 0.)],
    )
    .unwrap();
    assert_eq!(registry.resolve(&[0.7]).unwrap(), vec![0.7, 0.7]);
    assert!(registry.resolve(&[0.5]).is_err());
}

#[test]
fn linked_bounds_and_fixed_values_are_enforced() {
    let registry = ParameterRegistry::new(
        vec![spec("a", 3., 0., 10.), spec("b", 7., 5., 9.)],
        &[],
        &[link("b", "a", 2., 1.)],
    )
    .unwrap();
    assert_eq!(registry.independent().len(), 1);
    assert_eq!(
        (
            registry.independent()[0].lower,
            registry.independent()[0].upper
        ),
        (2., 4.)
    );
    assert_eq!(registry.resolve(&[3.]).unwrap(), vec![3., 7.]);
    assert!(registry.resolve(&[1.]).is_err());
    assert!(registry.resolve(&[]).is_err());
    let fixed = ParameterOverride {
        id: "a".into(),
        refine: Some(false),
        ..Default::default()
    };
    let registry = ParameterRegistry::new(
        vec![spec("a", 3., 0., 10.), spec("b", 7., 5., 9.)],
        &[fixed],
        &[link("b", "a", 2., 1.)],
    )
    .unwrap();
    assert!(registry.independent().is_empty());
    assert_eq!(registry.resolve(&[]).unwrap(), vec![3., 7.]);
}

#[test]
fn negative_factors_forward_references_and_constants_are_exact() {
    let registry = ParameterRegistry::new(
        vec![
            spec("c", 4., 2., 6.),
            spec("b", 3., 0., 10.),
            spec("a", 3., 0., 10.),
            spec("constant", 2., 1., 3.),
        ],
        &[],
        &[
            link("c", "b", -2., 10.),
            link("b", "a", 1., 0.),
            link("constant", "a", 0., 2.),
        ],
    )
    .unwrap();
    assert_eq!(
        (
            registry.independent()[0].lower,
            registry.independent()[0].upper
        ),
        (2., 4.)
    );
    assert_eq!(registry.resolve(&[4.]).unwrap(), vec![2., 4., 4., 2.]);
}

#[test]
fn rejects_unknown_duplicate_cyclic_and_incompatible_links() {
    let specs = vec![spec("a", 3., 0., 10.), spec("b", 3., 0., 10.)];
    for links in [
        vec![link("b", "missing", 1., 0.)],
        vec![link("b", "a", 1., 0.), link("b", "a", 1., 0.)],
        vec![link("a", "b", 1., 0.), link("b", "a", 1., 0.)],
    ] {
        assert!(ParameterRegistry::new(specs.clone(), &[], &links).is_err());
    }
    let mut incompatible = specs.clone();
    incompatible[1].unit = "°".into();
    assert!(ParameterRegistry::new(incompatible, &[], &[link("b", "a", 1., 0.)]).is_err());
    assert!(
        ParameterRegistry::new(vec![spec("a", 1., 0., 2.), spec("a", 1., 0., 2.)], &[], &[])
            .is_err()
    );
}

#[test]
fn rejects_nonfinite_values_contradictory_bounds_and_invalid_overrides() {
    for invalid in [
        spec("a", f64::NAN, 0., 10.),
        spec("a", 1., 2., 0.),
        ParameterSpec {
            scale: 0.,
            ..spec("a", 1., 0., 10.)
        },
    ] {
        assert!(ParameterRegistry::new(vec![invalid], &[], &[]).is_err());
    }
    let a = spec("a", 3., 0., 10.);
    for override_ in [
        ParameterOverride {
            id: "missing".into(),
            ..Default::default()
        },
        ParameterOverride {
            id: "a".into(),
            lower: Some(-1.),
            ..Default::default()
        },
        ParameterOverride {
            id: "a".into(),
            value: Some(f64::INFINITY),
            ..Default::default()
        },
    ] {
        assert!(ParameterRegistry::new(vec![a.clone()], &[override_], &[]).is_err());
    }
    assert!(
        ParameterRegistry::new(
            vec![a.clone(), spec("b", 20., 19., 21.)],
            &[],
            &[link("b", "a", 1., 0.)]
        )
        .is_err()
    );
    assert!(ParameterRegistry::new(vec![a; 65], &[], &[]).is_err());
}

#[test]
fn scientific_unicode_labels_use_character_limits() {
    let parameter = ParameterSpec {
        label: "Δ".repeat(400),
        ..spec("phase/a", 3., 0., 10.)
    };
    assert!(ParameterRegistry::new(vec![parameter], &[], &[]).is_ok());
}
