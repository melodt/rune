use rune::render::cpu_boot::{self, Scene, Target};
use rune::text::set_icon_swap;
use rune::{Color, Cx, Direction, El, Env, Icon, Runtime, col, icon, memo};

static OUTLINE: Icon = Icon {
    name: "coverage-corner",
    view: 16.0,
    body: r#"<path d="M2 2h9v4H6v8H2z" fill="currentColor"/>"#,
};
static SWAP_ORIGINAL: Icon = Icon {
    name: "coverage-swap-original",
    ..OUTLINE
};
static SWAPPED: Icon = Icon {
    name: "coverage-corner-swap",
    view: 16.0,
    body: r#"<path d="M3 3h10v10H9V7H3z" fill="currentColor"/>"#,
};
static ANIMATED: Icon = Icon {
    name: "coverage-animated",
    view: 16.0,
    body: r#"<path d="M2 2h9v4H6v8H2z" fill="currentColor"><animate attributeName="opacity" values="0.2;1" dur="1s" fill="freeze"/></path>"#,
};

#[derive(Clone, Copy, Hash)]
enum Pose {
    Still,
    Mirrored,
    Turned,
    Animated(u8),
    Swappable,
}

#[derive(Clone, Copy)]
struct Sample {
    bands: bool,
    left: f32,
    pose: Pose,
}

fn view(s: &Sample, _: &mut Cx<Sample>) -> El {
    col()
        .pl(s.left)
        .pt(6.0)
        .child(memo("sample", (s.bands, s.pose), || {
            let leaf = icon(
                match s.pose {
                    Pose::Animated(_) => &ANIMATED,
                    Pose::Swappable => &SWAP_ORIGINAL,
                    _ => &OUTLINE,
                },
                12.0,
            )
            .size(16.0, 12.0)
            .key("icon")
            .color(Color::WHITE);
            let leaf = match s.pose {
                Pose::Still | Pose::Swappable => leaf,
                Pose::Mirrored => leaf.dir(Direction::Rtl).mirror_in_rtl(),
                Pose::Turned => leaf.icon_rotation(0.35),
                Pose::Animated(progress) => leaf.icon_progress(f32::from(progress) / 8.0),
            };
            if s.bands {
                leaf.icon_coverage_bands()
            } else {
                leaf
            }
        }))
}

fn runtime(s: Sample, scale: f32) -> Runtime<Sample> {
    let mut rt = Runtime::new(s, view, (40.0, 40.0), Env::new(false, scale));
    rt.set_paint_keep_strict(true);
    rt.frame(0.0);
    rt
}

fn pixels(rt: &Runtime<Sample>, scale: f32) -> Vec<u8> {
    let side = (40.0 * scale) as u32;
    let mut rgba = vec![0; (side * side * 4) as usize];
    let scene = Scene::new(
        &rt.instances,
        &rt.text.atlas,
        &rt.images,
        (side, side),
        [0.0; 4],
    );
    cpu_boot::paint(&scene, &mut Target::new(&mut rgba, side, side), 1).expect("paint icon");
    assert!(rgba.chunks_exact(4).any(|p| p[3] > 0), "the icon painted");
    assert_eq!(rt.paint_keep_mismatches(), 0);
    rgba
}

#[test]
fn coverage_bands_survive_memo_reuse_layout_phase_changes_and_dpi_round_trip() {
    let sample = Sample {
        bands: false,
        left: 4.0,
        pose: Pose::Still,
    };
    let mut rt = runtime(sample, 1.25);
    let default = pixels(&rt, 1.25);
    rt.update(|s, _| s.bands = true);
    rt.frame(0.0);
    let bands = pixels(&rt, 1.25);
    assert!(
        bands != default,
        "enabling this memo changes its rasterizer"
    );

    // The memo's element stays identical when its parent moves by a fractional device pixel.
    rt.update(|s, tx| {
        s.left = 4.2;
        tx.instant();
    });
    rt.frame(0.0);
    let moved = pixels(&rt, 1.25);
    let fresh = Sample {
        bands: true,
        left: 4.2,
        ..sample
    };
    assert!(moved != bands, "the change in phase reached the rasterizer");
    assert!(moved == pixels(&runtime(fresh, 1.25), 1.25));

    for scale in [1.0, 1.5, 2.0, 1.25] {
        rt.set_viewport((40.0, 40.0), scale);
        rt.frame(0.0);
        assert!(
            pixels(&rt, scale) == pixels(&runtime(fresh, scale), scale),
            "{scale}x"
        );
    }

    rt.update(|s, tx| {
        s.bands = false;
        s.left = 4.0;
        tx.instant();
    });
    rt.frame(0.0);
    assert!(pixels(&rt, 1.25) == default);
}

#[test]
fn coverage_bands_leave_mirrored_turned_and_smil_frames_unchanged() {
    for pose in [Pose::Mirrored, Pose::Turned] {
        let base = Sample {
            bands: false,
            left: 4.0,
            pose,
        };
        let enabled = Sample {
            bands: true,
            ..base
        };
        assert!(pixels(&runtime(base, 1.25), 1.25) == pixels(&runtime(enabled, 1.25), 1.25));
    }
    let base = Sample {
        bands: false,
        left: 4.0,
        pose: Pose::Animated(0),
    };
    let mut control = runtime(base, 1.25);
    let mut enabled = runtime(
        Sample {
            bands: true,
            ..base
        },
        1.25,
    );
    let first = pixels(&control, 1.25);
    for progress in 0..=8 {
        for rt in [&mut control, &mut enabled] {
            rt.update(move |s, _| s.pose = Pose::Animated(progress));
            rt.frame(1.0 / 60.0);
        }
        assert!(
            pixels(&control, 1.25) == pixels(&enabled, 1.25),
            "SMIL frame {progress}"
        );
    }
    assert!(
        first != pixels(&enabled, 1.25),
        "the animated mask advanced"
    );
}

// The global callback only swaps this test's icon.
#[test]
fn coverage_bands_use_the_standard_mask_for_a_swapped_resource() {
    fn swap(icon: &Icon) -> Option<&'static Icon> {
        (icon.name == SWAP_ORIGINAL.name).then_some(&SWAPPED)
    }
    struct Restore;
    impl Drop for Restore {
        fn drop(&mut self) {
            set_icon_swap(None);
        }
    }
    let sample = Sample {
        bands: true,
        left: 4.0,
        pose: Pose::Swappable,
    };
    let mut rt = runtime(sample, 1.25);
    let original = pixels(&rt, 1.25);
    {
        let _restore = Restore;
        set_icon_swap(Some(swap));
        let standard = Sample {
            bands: false,
            ..sample
        };
        let swapped = pixels(&runtime(standard, 1.25), 1.25);
        assert!(
            swapped != original,
            "the replacement uses a different outline"
        );
        assert!(pixels(&runtime(sample, 1.25), 1.25) == swapped);

        // Rebuild the same runtime without dropping its glyph atlas.
        rt.frame_snapshot(0.0);
        rt.frame(0.0);
        assert!(pixels(&rt, 1.25) == swapped);
    }
    rt.frame_snapshot(0.0);
    rt.frame(0.0);
    assert!(pixels(&rt, 1.25) == original);
}
