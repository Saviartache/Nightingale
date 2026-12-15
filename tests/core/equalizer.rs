use super::*;

#[test]
fn presets_are_distinct_bounded_and_leave_headroom_for_boosts() {
    let mut eq = Equalizer::default();
    assert!(!eq.enabled);
    assert_eq!(eq.output(), Curve::default());
    let mut curves = std::collections::BTreeSet::new();
    for preset in Preset::ALL {
        if preset == Preset::Custom {
            continue;
        }
        eq.select(preset);
        let curve = eq.output();
        assert!(curve.valid(), "{preset:?}");
        assert!(curves.insert(curve.gains), "{preset:?}");
        assert!(curve.gains.iter().all(|gain| gain + curve.level(None) <= 0));
    }
}

#[test]
fn manual_edits_start_from_the_selected_sound_and_survive_preset_changes() {
    let mut eq = Equalizer::default();
    eq.select(Preset::Rock);
    let original = eq.output();
    eq.set_band(1, 8);
    let edited = eq.output();
    assert_eq!(eq.preset, Preset::Custom);
    assert_eq!(edited.level(None), -8);
    assert_eq!(&edited.gains[2..], &original.gains[2..]);
    eq.set_preamp(Some(-4));
    eq.set_band(2, 9);
    let custom = eq.output();
    assert_eq!(custom.preamp, Some(-4));
    eq.enabled = false;
    assert_eq!(eq.output(), Curve::default());
    assert_eq!(eq.curve(), custom);
    eq.select(Preset::Rock);
    assert_eq!(eq.output(), original);
    eq.select(Preset::Flat);
    assert_eq!(eq.output(), Curve::default());
    eq.select(Preset::Custom);
    assert_eq!(eq.output(), custom);
    eq.set_preamp(None);
    assert_eq!(eq.output().level(None), -9);
}

#[test]
fn resetting_an_already_neutral_band_keeps_the_custom_profile_intact() {
    let mut eq = Equalizer::default();
    eq.set_band(0, -6);
    eq.set_preamp(Some(1));
    let custom = eq.output();
    eq.select(Preset::Rock);
    eq.set_band(3, 0);
    assert_eq!(eq.preset, Preset::Rock);
    eq.select(Preset::Custom);
    assert_eq!(eq.output(), custom);
}

#[test]
fn editing_while_bypassed_activates_audio_and_only_valid_bands_change() {
    let mut eq = Equalizer::default();
    eq.set_band(FREQUENCIES.len(), 4);
    assert_eq!(eq, Equalizer::default());
    eq.set_band(0, i8::MAX);
    assert!(eq.enabled);
    assert_eq!(eq.output().gains[0], LIMIT);
    eq.set_preamp(Some(i8::MIN));
    assert_eq!(eq.output().preamp, Some(-LIMIT));
    assert!(eq.valid());
}
