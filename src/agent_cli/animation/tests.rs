use super::*;
use crate::agent_cli::text::plain;

fn at(animation: Animation, frame: usize) -> String {
    let spun = animation.every() * frame as u32;
    plain(&drawn(animation, spun, style::SPINNER, "Running 3s", 7))
}

#[test]
fn braille_shows_scramjets_frames_in_turn() {
    let frames = [0, 1, 2, 9, 10].map(|frame| at(Animation::Braille, frame));
    assert_eq!(
        frames.each_ref().map(|shown| shown.chars().next().unwrap()),
        ['⠋', '⠙', '⠹', '⠏', '⠋']
    );
    assert_eq!(frames[0], "⠋ Running 3s");
    let between = drawn(
        Animation::Braille,
        Duration::from_millis(79),
        style::SPINNER,
        "",
        0,
    );
    assert_eq!(plain(&between), "⠋ ");
    assert!(next_frame() > Duration::ZERO && next_frame() <= Duration::from_millis(250));
}

#[test]
fn a_shimmer_sweeps_a_wide_band_over_what_the_agent_does_without_a_mark() {
    let steps = |n| shimmer(10, 7, n).collect::<Vec<_>>();
    assert_eq!(steps(0), [0; 10]);
    assert_eq!(steps(1), [1, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
    assert_eq!(steps(4), [5, 5, 3, 1, 0, 0, 0, 0, 0, 0]);
    assert_eq!(steps(7), [1, 3, 5, 5, 5, 3, 1, 0, 0, 0]);
    assert_eq!(steps(12), [0, 0, 0, 0, 0, 1, 3, 0, 0, 0]);
    assert_eq!(steps(13), [0, 0, 0, 0, 0, 0, 1, 0, 0, 0]);
    assert!((14..19).all(|n| steps(n) == [0; 10]));
    assert_eq!(steps(19), steps(0));
    assert_eq!(at(Animation::Shimmer, 7), "  Running 3s");
    let shown = drawn(
        Animation::Shimmer,
        Animation::Shimmer.every() * 7,
        style::SPINNER,
        "Running 3s",
        7,
    );
    assert!(shown.contains("\x1b[1mnni"), "{shown:?}");
}

#[test]
fn the_text_stays_where_braille_puts_it() {
    for animation in Animation::ALL {
        for frame in 0..40 {
            let shown: Vec<char> = at(animation, frame).chars().collect();
            let text: String = shown[2..9].iter().collect();
            assert_eq!(text, "Running", "{animation:?} {frame}");
            assert_eq!(shown.len(), 12, "{animation:?} {frame}");
        }
    }
}

#[test]
fn orbit_laps_up_the_mark_along_the_text_down_after_it_and_back() {
    let laps: Vec<String> = (0..25).map(|frame| at(Animation::Orbit, frame)).collect();
    assert_eq!(
        laps.len(),
        track(&"Running 3s".chars().collect::<Vec<_>>(), 7).len() + 1
    );
    assert_eq!(
        laps[..5],
        [
            " ⣀Running 3s",
            " ⡄Running 3s",
            " ⠆Running 3s",
            " ⠃Running 3s",
            " ⠉Running 3s"
        ]
    );
    assert_eq!(laps[5], "  Running 3s");
    assert_eq!(
        laps[12..17],
        [
            "  Running⠉3s",
            "  Running⠘3s",
            "  Running⠰3s",
            "  Running⢠3s",
            "  Running⣀3s"
        ]
    );
    assert_eq!(laps[23], "  Running 3s");
    assert_eq!(laps[24], laps[0]);
    let text: Vec<char> = "Running 3s".chars().collect();
    let paint = Paint {
        color: style::SPINNER,
        own: true,
    };
    // Out along the text, its tail behind it to the left; back, to the right.
    let lit = |frame, at: usize| orbit(&text, 7, frame, paint)[2 + at].0.clone();
    assert_eq!(lit(8, 3), style::fade(false, FULL));
    assert_eq!(lit(8, 2), style::fade(false, 3));
    assert_eq!(lit(8, 1), style::fade(false, 1));
    assert_eq!(lit(8, 4), style::STATUS.get());
    assert_eq!(lit(20, 3), style::fade(true, FULL));
    assert_eq!(lit(20, 4), style::fade(true, 3));
    // Without a space after what the agent does, it turns back at once.
    let tight: Vec<char> = "Thinking".chars().collect();
    assert!(
        !track(&tight, 8)
            .iter()
            .any(|spot| matches!(spot, Spot::Turn(_)))
    );
}

#[test]
fn a_drop_falls_splashes_and_ripples_out_fading() {
    let marks: Vec<char> = (0..7)
        .map(|frame| at(Animation::Drop, frame).chars().next().unwrap())
        .collect();
    assert_eq!(marks, ['⠁', '⠂', '⠄', '⡀', '⣀', '⣀', '⣀']);
    assert_eq!(drop(7, 5).1, [5, 0, 0, 0, 0, 0, 0]);
    assert_eq!(drop(7, 6).1, [2, 5, 0, 0, 0, 0, 0]);
    assert_eq!(drop(7, 11).1, [0, 0, 0, 0, 0, 1, 2]);
    assert_eq!(drop(7, 13).1, [0; 7]);
    assert_eq!(drop(7, 13).0, None);
    assert_eq!(at(Animation::Drop, 20), "  Running 3s");
    assert_eq!(at(Animation::Drop, 22), at(Animation::Drop, 0));
}

#[test]
fn a_tide_fills_from_the_left_with_a_soft_edge_and_drains() {
    assert_eq!(tide(3, 0), [0, 0, 0]);
    assert_eq!(tide(3, 1), [2, 0, 0]);
    assert_eq!(tide(3, 2), [5, 0, 0]);
    assert_eq!(tide(3, 5), [5, 5, 2]);
    assert_eq!(tide(3, 6), [5, 5, 5]);
    assert_eq!(tide(3, 12), [5, 5, 5]);
    assert_eq!(tide(3, 13), [5, 5, 2]);
    assert_eq!(tide(3, 18), [0, 0, 0]);
    assert_eq!(tide(3, 24), [0, 0, 0]);
    assert_eq!(tide(3, 25), tide(3, 1));
}

#[test]
fn a_trace_scrolls_a_heartbeat_through_two_cells() {
    assert_eq!(trace(0), ('⠤', '⠤'));
    assert_eq!(trace(3), ('⠤', '⠔'));
    assert_eq!(trace(7), ('⠤', '⢧'));
    assert_eq!(trace(9), ('⢧', '⠤'));
    assert_eq!(trace(BEAT.len()), trace(0));
    assert_eq!(at(Animation::Trace, 0), "⠤⠤Running 3s");
}

#[test]
fn sand_piles_up_grain_by_grain_then_empties_from_the_top_with_a_glow() {
    let marks: String = (0..10).map(|n| sand(n).0).collect();
    assert_eq!(marks, "⠁⠂⠄⡀⡈⡐⡠⣀⣁⣂");
    let piles: Vec<char> = (0..8)
        .map(|k| sand((0..=k).map(|k| 4 - k / 2).sum::<usize>() - 1).0)
        .collect();
    assert_eq!(piles, ['⡀', '⣀', '⣄', '⣤', '⣦', '⣶', '⣷', '⣿']);
    let emptying: Vec<(char, usize)> = (20..31).map(sand).collect();
    assert_eq!(
        emptying,
        [
            ('⣿', 1),
            ('⣿', 3),
            ('⣷', 5),
            ('⣶', 5),
            ('⣦', 4),
            ('⣤', 3),
            ('⣄', 2),
            ('⣀', 1),
            ('⡀', 0),
            ('⠀', 0),
            ('⠁', 0),
        ]
    );
}

#[test]
fn typing_walks_a_caret_through_what_the_agent_does_and_blinks_at_its_end() {
    assert_eq!(typing(10, 7, 0), (vec![0; 10], Some(0)));
    assert_eq!(
        typing(10, 7, 3),
        (vec![2, 3, 4, 0, 0, 0, 0, 0, 0, 0], Some(3))
    );
    let blinks: Vec<Option<usize>> = (7..15).map(|n| typing(10, 7, n).1).collect();
    assert_eq!(
        blinks,
        [Some(7), Some(7), None, None, Some(7), Some(7), None, None]
    );
    assert_eq!(typing(10, 7, 15).1, Some(0));
    assert_eq!(typing(7, 7, 7).1, Some(6));
    let shown = drawn(
        Animation::Typing,
        Animation::Typing.every() * 2,
        style::SPINNER,
        "Running 3s",
        7,
    );
    assert!(shown.contains("\x1b[7mn"), "{shown:?}");
    assert_eq!(plain(&shown), "  Running 3s");
}

#[test]
fn while_a_request_waits_to_be_retried_each_moves_in_the_warning_color() {
    let retrying = |animation: Animation, frame: u32| {
        let spun = animation.every() * frame;
        drawn(animation, spun, style::SPINNER_RETRYING, "Retrying 2s", 8)
    };
    for animation in Animation::ALL {
        let frames: Vec<String> = (0..40).map(|frame| retrying(animation, frame)).collect();
        assert!(
            frames
                .iter()
                .any(|shown| shown.contains(style::SPINNER_RETRYING.get())),
            "{animation:?}"
        );
        assert!(
            frames.iter().any(|shown| *shown != frames[0]),
            "{animation:?}"
        );
    }
}

#[test]
fn every_animation_is_named_as_the_setting_names_it_and_a_removed_one_is_unknown() {
    for animation in Animation::ALL {
        assert_eq!(Animation::named(animation.name()), Some(animation));
    }
    for unknown in ["spinner", "contrail", "pulse", "scan", "still"] {
        assert_eq!(Animation::named(unknown), None);
    }
}

#[test]
fn the_default_is_listed_first_and_each_is_kept_as_its_place_in_the_list() {
    assert_eq!(Animation::ALL[0], Animation::RECOMMENDED);
    assert_eq!(Animation::default(), Animation::RECOMMENDED);
    for (place, animation) in Animation::ALL.into_iter().enumerate() {
        assert_eq!(animation as usize, place, "{animation:?}");
    }
}
