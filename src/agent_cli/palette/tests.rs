use super::*;

fn close(a: f64, b: f64, within: f64) -> bool {
    (a - b).abs() <= within
}

#[test]
fn colors_go_to_oklch_and_back_as_they_were() {
    let white = Oklch::of((255, 255, 255));
    assert!(close(white.l, 1.0, 1e-3) && white.c < 1e-3, "{white:?}");
    let red = Oklch::of((255, 0, 0));
    assert!(close(red.l, 0.628, 1e-3), "{red:?}");
    assert!(
        close(red.c, 0.2577, 1e-3) && close(red.h, 29.23, 0.05),
        "{red:?}"
    );
    for rgb in [
        (0, 0, 0),
        (56, 225, 255),
        (255, 158, 90),
        (16, 20, 28),
        (128, 128, 128),
    ] {
        assert_eq!(Oklch::of(rgb).rgb(), rgb);
    }
    // Past what sRGB shows, chroma gives way and the lightness and hue stay.
    let vivid = Oklch {
        l: 0.9,
        c: 0.3,
        h: 264.0,
    }
    .rgb();
    let shown = Oklch::of(vivid);
    assert!(
        close(shown.l, 0.9, 0.01) && close(shown.h, 264.0, 2.0),
        "{shown:?}"
    );
    assert!(shown.c < 0.1, "{shown:?}");
}

#[test]
fn contrast_is_wcag_2s_ratio() {
    assert!(close(contrast((0, 0, 0), (255, 255, 255)), 21.0, 1e-9));
    assert!(close(contrast((255, 255, 255), (255, 255, 255)), 1.0, 1e-9));
    assert!(close(
        contrast((118, 118, 118), (255, 255, 255)),
        4.54,
        0.01
    ));
    assert!(is_dark((16, 20, 28)) && !is_dark((250, 250, 250)));
}

#[test]
fn a_color_is_lit_to_the_contrast_asked_for_on_dark_and_light_backgrounds() {
    for background in [(16, 20, 28), (40, 30, 50), (250, 248, 240)] {
        for target in [1.1, 4.5, 7.0, 12.0] {
            let color = lit(200.0, 0.12, background, target);
            let ratio = contrast(color, background);
            assert!(
                close(ratio, target, target * 0.02),
                "{background:?} {target}: {ratio}"
            );
            let (lighter, dark) = (
                Oklch::of(color).l > Oklch::of(background).l,
                is_dark(background),
            );
            assert_eq!(lighter, dark, "{background:?} {target}");
        }
    }
}

#[test]
fn hues_have_everyday_names() {
    let name = |rgb| hue_name(Oklch::of(rgb));
    assert_eq!(name((255, 0, 0)), "red");
    assert_eq!(name((0, 255, 0)), "green");
    assert_eq!(name((0, 0, 255)), "blue");
    assert_eq!(name((0, 255, 255)), "cyan");
    assert_eq!(name((255, 158, 90)), "orange");
    assert_eq!(name((185, 140, 255)), "violet");
    assert_eq!(name((0, 128, 128)), "teal");
    assert_eq!(name((128, 0, 128)), "purple");
    assert_eq!(name((255, 105, 180)), "pink");
    assert_eq!(name((128, 130, 128)), "gray");
}

#[test]
fn each_count_of_main_colors_has_harmonies_described_in_a_line() {
    for count in 1..=5 {
        let found = harmonies(count);
        assert!(!found.is_empty(), "{count}");
        for index in found {
            let harmony = &HARMONIES[index];
            assert!(harmony.about.ends_with('.') && !harmony.about.contains('\n'));
        }
    }
    assert_eq!(harmonies(3).len(), 3);
}

#[test]
fn hues_in_their_sectors_score_full_and_drift_lowers_the_score_by_chroma() {
    let triadic = HARMONIES[3].offsets;
    let perfect = fit(&[(20.0, 0.1), (140.0, 0.1), (260.0, 0.1)], triadic, None);
    assert!(close(perfect.score, 1.0, 1e-9), "{perfect:?}");
    // In any order, each in a place of its own: three hues together are no triad.
    let mixed = fit(&[(265.0, 0.1), (25.0, 0.1), (138.0, 0.1)], triadic, None);
    assert!(close(mixed.score, 1.0, 1e-9), "{mixed:?}");
    let mut places = mixed.places.clone();
    places.sort();
    assert_eq!(places, [0, 1, 2]);
    let bunched = fit(&[(20.0, 0.1), (30.0, 0.1), (40.0, 0.1)], triadic, None);
    assert!(bunched.score < 0.2, "{bunched:?}");
    // A hue 30 degrees out, which the best turn shares among them, counts for less as it
    // grays.
    let off = |chroma| fit(&[(20.0, 0.1), (170.0, chroma), (260.0, 0.1)], triadic, None);
    assert!(off(0.1).score < 0.95, "{:?}", off(0.1));
    let held = |chroma| {
        fit(
            &[(20.0, 0.1), (170.0, chroma), (260.0, 0.1)],
            triadic,
            Some(20.0),
        )
    };
    assert!(held(0.01).score > held(0.1).score + 0.1);
    // A turn given is kept, and the hues are scored against it.
    let turned = fit(
        &[(20.0, 0.1), (140.0, 0.1), (260.0, 0.1)],
        triadic,
        Some(50.0),
    );
    assert_eq!(turned.rotation, 50.0);
    assert!(turned.score < 0.9, "{turned:?}");
}

#[test]
fn a_roll_keeps_the_locked_colors_and_places_the_others_around_them() {
    let mut rng = Rng::new(7);
    for (index, harmony) in HARMONIES.iter().enumerate() {
        let mut draft = Draft::rolled(index, Background::Dark, &mut rng);
        let count = harmony.count();
        assert_eq!(draft.mains.len(), count);
        let locked: Vec<bool> = (0..count).map(|index| index == 0).collect();
        let first = draft.mains[0].clone();
        for _ in 0..20 {
            draft.roll(&locked, &mut rng);
            assert_eq!(draft.mains[0], first, "{}", harmony.name);
            // Rolled within a few degrees of their sectors, around the locked one.
            let fit = draft.fit(&locked);
            assert!(fit.score > 0.85, "{} {fit:?}", harmony.name);
        }
    }
}

#[test]
fn steps_toward_the_harmony_end_in_a_perfect_score_and_leave_locked_colors() {
    let mut draft = Draft::rolled(4, Background::Dark, &mut Rng::new(3));
    draft.mains[1].hue = (draft.mains[0].hue + 100.0).rem_euclid(360.0);
    draft.mains[2].hue = (draft.mains[0].hue + 250.0).rem_euclid(360.0);
    let locked = [true, false, false];
    let first = draft.mains[0].clone();
    let before = draft.fit(&locked).score;
    assert!(before < 0.8, "{before}");
    let mut steps = 0;
    while draft.harmonize(&locked) {
        steps += 1;
        assert!(steps < 30);
    }
    assert!(steps > 1);
    assert_eq!(draft.mains[0], first);
    assert!(close(draft.fit(&locked).score, 1.0, 1e-9));
    assert!(close(
        fit(&draft.hues(), HARMONIES[4].offsets, None).score,
        1.0,
        1e-9
    ));
}

/// Every token's contrast with the main background, with the band of its kind.
fn contrasts(built: &Built) -> Vec<(Token, f64, (f64, f64))> {
    (TOKENS.iter())
        .map(|&token| {
            let ratio = contrast(built.color(token), built.background);
            (token, ratio, role(token).0.band())
        })
        .collect()
}

#[test]
fn every_role_of_a_rolled_theme_keeps_its_contrast_within_its_band() {
    let mut rng = Rng::new(11);
    // Terminals' own: Windows Terminal's Campbell, Solarized's, Catppuccin Mocha's, One Half
    // Light's, black and white.
    let terminals = [
        (12, 12, 12),
        (0, 43, 54),
        (30, 30, 46),
        (0, 0, 0),
        (250, 250, 250),
        (253, 246, 227),
        (255, 255, 255),
    ];
    // And a theme's own: scramjet-dark's panels' and a parchment.
    let own = [(16, 20, 28), (240, 228, 200)];
    let backgrounds = [Background::Dark, Background::Light]
        .into_iter()
        .chain(terminals.map(Background::Terminal))
        .chain(own.map(Background::Own));
    for background in backgrounds {
        let rolls = match background {
            Background::Terminal(_) | Background::Own(_) => 3,
            _ => 8,
        };
        for harmony in 0..HARMONIES.len() {
            for _ in 0..rolls {
                let mut draft = Draft::rolled(harmony, background, &mut rng);
                let ends = [-CONTRAST_STEPS, 0, CONTRAST_STEPS];
                let lightness = [-LIGHTNESS_STEPS, 0, LIGHTNESS_STEPS];
                for (steps, lightness) in ends.into_iter().flat_map(|steps| {
                    lightness
                        .into_iter()
                        .map(move |lightness| (steps, lightness))
                }) {
                    draft.contrast = steps;
                    draft.lightness = lightness;
                    let built = draft.build();
                    match background {
                        Background::Dark => assert!(is_dark(built.background)),
                        Background::Light => assert!(!is_dark(built.background)),
                        Background::Terminal(rgb) | Background::Own(rgb) => {
                            assert_eq!(is_dark(built.background), is_dark(rgb))
                        }
                    }
                    match (background, lightness) {
                        (Background::Terminal(rgb), 0) => {
                            assert_eq!((built.background, built.own_background()), (rgb, None))
                        }
                        (Background::Own(rgb), 0) => {
                            assert_eq!(built.own_background(), Some(rgb))
                        }
                        _ => assert_eq!(built.own_background(), Some(built.background)),
                    }
                    for (token, ratio, (low, high)) in contrasts(&built) {
                        assert!(
                            ratio >= low * 0.98 && ratio <= high * 1.02,
                            "{token:?} {ratio} not in {low}-{high}: {draft:?}"
                        );
                    }
                }
            }
        }
    }
}

#[test]
fn contrast_steps_change_only_lightness_and_meanings_keep_their_hues() {
    let mut draft = Draft::rolled(3, Background::Dark, &mut Rng::new(5));
    let middle = draft.build();
    draft.contrast = 2;
    let higher = draft.build();
    assert_eq!(middle.background, higher.background);
    for token in [Token::Text, Token::Muted, Token::Accent, Token::Border] {
        let (before, after) = (middle.color(token), higher.color(token));
        let (b, a) = (Oklch::of(before), Oklch::of(after));
        assert!(a.l > b.l, "{token:?}");
        // Grayer colors' hues move more as they are rounded to 8 bits a channel.
        let within = if b.c > 0.05 { 3.0 } else { 15.0 };
        assert!(close(a.h, b.h, within), "{token:?} {b:?} {a:?}");
        let bg = middle.background;
        assert!(contrast(after, bg) > contrast(before, bg), "{token:?}");
    }
    for (token, meaning) in [
        (Token::Error, Meaning::Error),
        (Token::Success, Meaning::Success),
        (Token::Warning, Meaning::Warning),
    ] {
        let hue = Oklch::of(middle.color(token)).h;
        let (from, to) = meaning.range();
        assert!(hue >= from - 3.0 && hue <= to + 3.0, "{token:?} {hue}");
    }
}

#[test]
fn lightness_steps_move_the_background_alone_and_reach_its_range_at_the_ends() {
    let backgrounds = [
        Background::Dark,
        Background::Light,
        Background::Terminal((0, 43, 54)),
        Background::Own((240, 228, 200)),
    ];
    for background in backgrounds {
        let mut draft = Draft::rolled(3, background, &mut Rng::new(7));
        let mut last = None;
        for steps in -LIGHTNESS_STEPS..=LIGHTNESS_STEPS {
            draft.lightness = steps;
            let built = draft.build();
            let now = Oklch::of(built.background);
            // Near white, steps toward it are small.
            if let Some(last) = last {
                assert!(now.l > last - 1e-3, "{background:?} {steps}: {now:?}");
            }
            last = Some(now.l);
            if steps == 0 {
                draft.lightness = -1;
                let darker = Oklch::of(draft.build().background).l;
                assert!(darker < now.l - 0.01, "{background:?}");
            }
            let (low, high) = LIGHTNESS[usize::from(!is_dark(built.background))];
            match steps {
                LIGHTNESS_STEPS => assert!(close(now.l, high.max(now.l), 0.01)),
                steps if steps == -LIGHTNESS_STEPS => assert!(now.l <= low + 0.01),
                _ => {}
            }
            draft.lightness = 0;
            let base = Oklch::of(draft.build().background);
            // Dark grays' hues move more as they are rounded to 8 bits a channel.
            if base.c > 0.02 && now.c > 0.02 {
                assert!(
                    close(now.h, base.h, 8.0),
                    "{background:?} {steps} {now:?} {base:?}"
                );
            }
        }
    }
    // Rolls keep the steps.
    let mut rng = Rng::new(3);
    let mut draft = Draft::rolled(3, Background::Dark, &mut rng);
    draft.lightness = 2;
    draft.roll(&[], &mut rng);
    assert_eq!(draft.lightness, 2);
}

#[test]
fn a_meaning_takes_a_main_colors_hue_in_its_range_else_the_nearest_end() {
    let main = |hue| Main {
        hue,
        chroma: 0.1,
        lift: 0.5,
    };
    assert_eq!(Meaning::Success.hue(&[main(300.0), main(150.0)]), 150.0);
    assert_eq!(Meaning::Success.hue(&[main(200.0)]), 165.0);
    assert_eq!(Meaning::Error.hue(&[main(350.0)]), 10.0);
    assert_eq!(Meaning::Warning.hue(&[main(250.0), main(55.0)]), 65.0);
}

#[test]
fn scores_are_said_in_plain_words() {
    assert_eq!(contrast_words(4.0, Kind::Dim), "a bit faint");
    assert_eq!(contrast_words(11.3, Kind::Text), "good");
    assert_eq!(contrast_words(2.5, Kind::Secondary), "too faint");
    assert_eq!(contrast_words(19.0, Kind::Text), "harsh");
}

#[test]
fn scores_go_from_red_for_bad_to_green_for_good() {
    assert_eq!(harmony_quality(1.0), 1.0);
    assert_eq!(harmony_quality(0.3), 0.0);
    assert_eq!(contrast_quality(11.3, Kind::Text), 1.0);
    assert_eq!(contrast_quality(2.0, Kind::Text), 0.0);
    let faint = contrast_quality(7.0, Kind::Text);
    let harsh = contrast_quality(21.0, Kind::Text);
    assert!((0.01..0.7).contains(&faint) && (0.4..0.85).contains(&harsh));
    for background in [(12, 12, 12), (250, 250, 250)] {
        let hue = |quality| Oklch::of(quality_color(quality, background)).h;
        let (bad, middling, good) = (hue(0.0), hue(0.5), hue(1.0));
        assert!(
            bad < 45.0 && (60.0..110.0).contains(&middling),
            "{bad} {middling}"
        );
        assert!((125.0..165.0).contains(&good), "{good}");
        let ratio = contrast(quality_color(0.5, background), background);
        assert!(ratio > 4.5, "{ratio}");
    }
}
