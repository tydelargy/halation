//! Behaviour of the whole film chain: the things the model is supposed to
//! produce without being told to.

use hl_core::LinearImage;
use hl_film::{Film, View, presets};

fn film(name: &str) -> Film {
    Film::new(presets::by_name(name).unwrap()).unwrap()
}

fn luma(p: [f32; 3]) -> f32 {
    0.2126 * p[0] + 0.7152 * p[1] + 0.0722 * p[2]
}

#[test]
fn mid_gray_prints_to_the_requested_neutral_for_every_preset() {
    for name in presets::NAMES {
        // Colour timing is meant to move the balance, so test with it off.
        let mut stock = presets::by_name(name).unwrap();
        stock.print.lights_ev = [0.0; 3];
        let f = Film::new(stock).unwrap();
        let out = f.develop(&LinearImage::filled(32, 32, [0.18; 3]));
        // Average over the frame so grain does not matter.
        let n = out.pixels().len() as f32;
        let p: [f32; 3] =
            std::array::from_fn(|c| out.pixels().iter().map(|p| p[c]).sum::<f32>() / n);
        for c in p {
            assert!((c - 0.18).abs() < 0.01, "{name}: {p:?}");
        }
    }
}

#[test]
fn the_gray_ramp_stays_roughly_neutral() {
    let f = film("reference");
    for stops in -3..=4 {
        let v = 0.18 * 2f32.powi(stops);
        let p = f.develop_pixel([v; 3]);
        let (lo, hi) = (
            p.iter().cloned().fold(f32::MAX, f32::min),
            p.iter().cloned().fold(0.0, f32::max),
        );
        // Unwanted dye absorption makes neutrals drift warm in the shadows and
        // slightly cool in the highlights. That is real crossover, but it must
        // stay modest. Below about -3 stops the cast grows; see
        // docs/design/film-model.md, known limits.
        assert!(hi / lo.max(1e-6) < 2.2, "{stops} stops: {p:?}");
    }
}

#[test]
fn output_rises_with_exposure() {
    for name in presets::NAMES {
        let f = film(name);
        let mut last = -1.0;
        for i in -80..60 {
            let v = 0.18 * 10f32.powf(i as f32 / 20.0);
            let y = luma(f.develop_pixel([v; 3]));
            assert!(
                y >= last - 1e-5,
                "{name} not monotonic at {v}: {y} < {last}"
            );
            last = y;
        }
    }
}

#[test]
fn highlights_roll_off_instead_of_clipping() {
    let f = film("neutral");
    let at = |stops: i32| luma(f.develop_pixel([0.18 * 2f32.powi(stops); 3]));
    let gain_mid = at(1) - at(0);
    let gain_high = at(5) - at(4);
    let gain_deep = at(8) - at(7);
    assert!(
        gain_high < gain_mid * 0.5,
        "mid {gain_mid} high {gain_high}"
    );
    assert!(gain_deep < gain_high);
    // Still distinguishes bright highlights: it does not hard clip at white.
    assert!(at(4) > at(3) + 1e-4);
    assert!(at(6) < 1.0);
}

#[test]
fn toe_lifts_nothing_below_the_base_fog_floor() {
    let f = film("neutral");
    let black = luma(f.develop_pixel([0.0; 3]));
    let deep_shadow = luma(f.develop_pixel([0.18 / 256.0; 3]));
    assert!(black < 0.02, "black {black}");
    assert!(deep_shadow >= black);
    assert!(deep_shadow < 0.05);
}

#[test]
fn exposure_compensation_brightens_the_print() {
    let mut s = presets::by_name("reference").unwrap();
    let base = luma(Film::new(s.clone()).unwrap().develop_pixel([0.18; 3]));
    s.exposure_ev = 1.0;
    let over = luma(Film::new(s.clone()).unwrap().develop_pixel([0.18; 3]));
    s.exposure_ev = -1.0;
    let under = luma(Film::new(s).unwrap().develop_pixel([0.18; 3]));
    assert!(under < base && base < over, "{under} {base} {over}");
}

#[test]
fn print_timing_changes_colour_balance() {
    let mut s = presets::by_name("reference").unwrap();
    // Like a real printer: less red light and more blue light makes a warmer print.
    s.print.lights_ev = [-0.5, 0.0, 0.5];
    let warm = Film::new(s.clone()).unwrap().develop_pixel([0.18; 3]);
    assert!(warm[0] > warm[2], "{warm:?}");
    s.print.lights_ev = [0.5, 0.0, -0.5];
    let cool = Film::new(s).unwrap().develop_pixel([0.18; 3]);
    assert!(cool[2] > cool[0], "{cool:?}");
}

#[test]
fn saturated_colours_keep_their_hue_through_the_chain() {
    let f = film("reference");
    let red = f.develop_pixel([0.4, 0.03, 0.03]);
    let green = f.develop_pixel([0.03, 0.4, 0.03]);
    let blue = f.develop_pixel([0.03, 0.03, 0.4]);
    assert!(red[0] > red[1] * 2.0 && red[0] > red[2] * 2.0, "{red:?}");
    assert!(
        green[1] > green[0] * 1.5 && green[1] > green[2] * 1.2,
        "{green:?}"
    );
    assert!(
        blue[2] > blue[0] * 2.0 && blue[2] > blue[1] * 2.0,
        "{blue:?}"
    );
}

#[test]
fn crosstalk_desaturates_a_little_compared_with_the_input() {
    // Overlapping sensitivities and unwanted dye absorption mean a pure colour
    // does not come out with zero in the other channels.
    let f = film("reference");
    let red = f.develop_pixel([0.5, 0.0, 0.0]);
    assert!(red[1] > 0.0 && red[2] > 0.0, "{red:?}");
}

#[test]
fn headroom_values_and_bad_input_never_produce_nan() {
    let f = film("warm-halation");
    for v in [0.0, 1e-9, 0.18, 16.0, 1000.0, 1e9] {
        for p in [[v; 3], [v, 0.0, 0.0], [0.0, v, 0.0], [0.0, 0.0, v]] {
            let out = f.develop_pixel(p);
            assert!(
                out.iter().all(|c| c.is_finite() && *c >= 0.0),
                "{p:?} -> {out:?}"
            );
        }
    }
    // Slightly negative input, as a profile can produce for saturated colours.
    let out = f.develop_pixel([-0.2, 0.3, 0.1]);
    assert!(out.iter().all(|c| c.is_finite()), "{out:?}");
}

#[test]
fn a_uniform_image_with_no_spatial_effects_matches_the_pixel_path() {
    let f = film("reference");
    let out = f.develop(&LinearImage::filled(6, 6, [0.3, 0.2, 0.1]));
    let px = f.develop_pixel([0.3, 0.2, 0.1]);
    for (a, b) in out.get(3, 3).iter().zip(&px) {
        assert!((a - b).abs() < 1e-5);
    }
}

fn point_light_scene(size: usize, level: f32) -> LinearImage {
    let mut img = LinearImage::filled(size, size, [0.02; 3]);
    let c = size / 2;
    for y in c - 2..=c + 2 {
        for x in c - 2..=c + 2 {
            img.set(x, y, [level; 3]);
        }
    }
    img
}

#[test]
fn halation_puts_a_red_glow_around_a_bright_light() {
    let f = film("warm-halation");
    let size = 200;
    let out = f.develop(&point_light_scene(size, 40.0));
    let ring = out.get(size / 2 + 8, size / 2); // just outside the light
    let far = out.get(8, 8);
    assert!(ring[0] > far[0] * 1.5, "no glow: ring {ring:?} far {far:?}");
    // Red-sensitive layer gets more halation than green, so the glow is warm.
    let warm = ring[0] / ring[2];
    let far_warm = far[0] / far[2];
    assert!(warm > far_warm * 1.2, "glow not warm: {warm} vs {far_warm}");
}

#[test]
fn without_halation_there_is_no_glow() {
    let mut s = presets::by_name("warm-halation").unwrap();
    s.halation.strength = [0.0; 3];
    s.scatter.amount = 0.0;
    s.grain.amount = 0.0;
    let f = Film::new(s).unwrap();
    let size = 200;
    let out = f.develop(&point_light_scene(size, 40.0));
    let ring = out.get(size / 2 + 8, size / 2);
    let far = out.get(8, 8);
    for c in 0..3 {
        assert!((ring[c] - far[c]).abs() < 1e-5, "{ring:?} vs {far:?}");
    }
}

#[test]
fn halation_grows_with_the_brightness_of_the_source() {
    let f = film("warm-halation");
    let size = 200;
    let dim = f
        .develop(&point_light_scene(size, 2.0))
        .get(size / 2 + 8, size / 2)[0];
    let bright = f
        .develop(&point_light_scene(size, 60.0))
        .get(size / 2 + 8, size / 2)[0];
    assert!(bright > dim, "dim {dim} bright {bright}");
}

#[test]
fn halation_looks_the_same_at_any_resolution() {
    let f = film("warm-halation");
    // The light covers the same fraction of the frame at both sizes.
    let scaled = |size: usize| {
        let mut img = LinearImage::filled(size, size, [0.02; 3]);
        let half = size / 50;
        for y in size / 2 - half..size / 2 + half {
            for x in size / 2 - half..size / 2 + half {
                img.set(x, y, [40.0; 3]);
            }
        }
        img
    };
    let small = f.develop(&scaled(100));
    let big = f.develop(&scaled(300));
    // Same position as a fraction of the frame: 4 % to the right of centre.
    let a = small.get(50 + 4, 50)[0];
    let b = big.get(150 + 12, 150)[0];
    assert!((a - b).abs() / a.max(b) < 0.35, "{a} vs {b}");
}

#[test]
fn grain_is_deterministic_and_changes_the_image() {
    let img = LinearImage::filled(64, 64, [0.18; 3]);
    let mut s = presets::by_name("reference").unwrap();
    let clean = Film::new(s.clone()).unwrap().develop(&img);
    s.grain.amount = 0.03;
    let a = Film::new(s.clone()).unwrap().develop(&img);
    let b = Film::new(s).unwrap().develop(&img);
    assert_eq!(a, b);
    assert_ne!(a, clean);
}

#[test]
fn the_negative_view_is_orange_and_inverted() {
    let f = film("reference");
    let dark = f
        .develop_view(&LinearImage::filled(4, 4, [0.01; 3]), View::Negative)
        .get(1, 1);
    let bright = f
        .develop_view(&LinearImage::filled(4, 4, [2.0; 3]), View::Negative)
        .get(1, 1);
    // Orange mask: more red than green, more green than blue.
    assert!(dark[0] > dark[1] && dark[1] > dark[2], "{dark:?}");
    // Brighter scene -> denser negative -> less light through it.
    assert!(luma(bright) < luma(dark));
}

#[test]
fn print_scale_is_reported_and_positive() {
    for name in presets::NAMES {
        let s = film(name).print_scale();
        assert!(s.iter().all(|v| *v > 0.0 && v.is_finite()), "{name}: {s:?}");
    }
}

#[test]
fn bad_stocks_are_rejected_before_use() {
    let mut s = presets::by_name("neutral").unwrap();
    s.negative.layers[0].curve.d_max = 0.0;
    assert!(Film::new(s).is_err());
}

#[test]
fn an_impossible_gray_target_is_a_calibration_error() {
    let mut s = presets::by_name("neutral").unwrap();
    s.print.gray_reflectance = 0.9999;
    assert!(Film::new(s).is_err());
}
