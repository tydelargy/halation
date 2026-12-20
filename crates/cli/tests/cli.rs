//! Run the real `halation` binary.

use hl_core::LinearImage;
use std::path::Path;
use std::process::{Command, Output};

fn halation(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_halation"))
        .args(args)
        .output()
        .expect("binary runs")
}

fn ok(args: &[&str]) -> String {
    let out = halation(args);
    assert!(
        out.status.success(),
        "{args:?} failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8(out.stdout).unwrap()
}

fn p(path: &Path) -> &str {
    path.to_str().unwrap()
}

#[test]
fn synth_then_film_makes_a_print_of_the_same_size() {
    let dir = tempfile::tempdir().unwrap();
    let scene = dir.path().join("scene.exr");
    let print = dir.path().join("print.png");
    ok(&[
        "synth",
        "-o",
        p(&scene),
        "--width",
        "300",
        "--height",
        "200",
    ]);
    ok(&["film", p(&scene), "-o", p(&print), "--stock", "neutral"]);
    let img = hl_core::io::load(&print).unwrap();
    assert_eq!((img.width(), img.height()), (300, 200));
    // The print is display-referred: nothing above 1.
    assert!(img.pixels().iter().flatten().all(|v| *v <= 1.0001));
}

#[test]
fn every_builtin_stock_runs() {
    let dir = tempfile::tempdir().unwrap();
    let scene = dir.path().join("scene.exr");
    ok(&["synth", "-o", p(&scene), "--width", "120", "--height", "80"]);
    for name in ["reference", "neutral", "warm-halation", "vivid"] {
        let out = dir.path().join(format!("{name}.png"));
        ok(&["film", p(&scene), "-o", p(&out), "-s", name]);
        assert!(out.exists(), "{name}");
    }
}

#[test]
fn the_stocks_command_lists_and_exports() {
    let list = ok(&["stocks"]);
    for name in ["reference", "neutral", "warm-halation", "vivid"] {
        assert!(list.contains(name), "{list}");
    }
    let toml = ok(&["stocks", "vivid"]);
    let stock = hl_film::FilmStock::from_toml(&toml).unwrap();
    assert_eq!(stock.name, "vivid");
}

#[test]
fn a_stock_file_can_be_edited_and_used() {
    let dir = tempfile::tempdir().unwrap();
    let scene = dir.path().join("scene.exr");
    ok(&["synth", "-o", p(&scene), "--width", "120", "--height", "80"]);
    let mut stock = hl_film::presets::by_name("neutral").unwrap();
    stock.name = "my-stock".into();
    stock.halation.strength = [0.5, 0.2, 0.05];
    let stock_path = dir.path().join("mine.toml");
    std::fs::write(&stock_path, stock.to_toml()).unwrap();
    let out = dir.path().join("out.png");
    let out_run = halation(&["film", p(&scene), "-o", p(&out), "-s", p(&stock_path)]);
    assert!(out_run.status.success());
    assert!(String::from_utf8_lossy(&out_run.stderr).contains("my-stock"));
}

#[test]
fn flags_change_the_result() {
    let dir = tempfile::tempdir().unwrap();
    let scene = dir.path().join("scene.exr");
    ok(&[
        "synth",
        "-o",
        p(&scene),
        "--width",
        "150",
        "--height",
        "100",
    ]);
    let render = |name: &str, extra: &[&str]| {
        let out = dir.path().join(name);
        let mut args = vec![
            "film",
            p(&scene),
            "-o",
            p(&out),
            "-s",
            "neutral",
            "--grain",
            "0",
        ];
        args.extend_from_slice(extra);
        ok(&args);
        hl_core::io::load(&out).unwrap()
    };
    let base = render("base.png", &[]);
    let over = render("over.png", &["--negative-ev", "1.5"]);
    let no_halation = render("nohal.png", &["--halation-scale", "0"]);
    let warm = render("warm.png", &["--lights=-0.6,0,0.6"]);
    let mean = |i: &LinearImage, c: usize| {
        i.pixels().iter().map(|p| p[c]).sum::<f32>() / i.pixels().len() as f32
    };
    assert!(mean(&over, 1) > mean(&base, 1), "overexposing brightens");
    assert_ne!(base, no_halation);
    assert!(
        mean(&warm, 0) / mean(&warm, 2) > mean(&base, 0) / mean(&base, 2),
        "less red light, more blue light warms the print"
    );
}

#[test]
fn max_edge_shrinks_the_input_first() {
    let dir = tempfile::tempdir().unwrap();
    let scene = dir.path().join("scene.exr");
    let out = dir.path().join("small.png");
    ok(&[
        "synth",
        "-o",
        p(&scene),
        "--width",
        "400",
        "--height",
        "200",
    ]);
    ok(&["film", p(&scene), "-o", p(&out), "--max-edge", "100"]);
    let img = hl_core::io::load(&out).unwrap();
    assert!(img.width().max(img.height()) <= 100);
}

#[test]
fn the_negative_view_is_darker_in_the_blue_channel_than_the_red() {
    let dir = tempfile::tempdir().unwrap();
    let scene = dir.path().join("scene.exr");
    let out = dir.path().join("neg.png");
    ok(&["synth", "-o", p(&scene), "--width", "120", "--height", "80"]);
    ok(&["film", p(&scene), "-o", p(&out), "--view", "negative"]);
    let img = hl_core::io::load(&out).unwrap();
    let mean =
        |c: usize| img.pixels().iter().map(|p| p[c]).sum::<f32>() / img.pixels().len() as f32;
    assert!(
        mean(0) > mean(2),
        "an orange mask passes more red than blue"
    );
}

#[test]
fn develop_applies_exposure_to_ordinary_images() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("in.exr");
    let output = dir.path().join("out.exr");
    hl_core::io::save(&LinearImage::filled(8, 8, [0.1, 0.2, 0.3]), &input).unwrap();
    ok(&["develop", p(&input), "-o", p(&output), "--ev", "2"]);
    let img = hl_core::io::load(&output).unwrap();
    assert!((img.get(1, 1)[1] - 0.8).abs() < 1e-3);
    ok(&["develop", p(&input), "-o", p(&output), "--ev=-1"]);
    assert!((hl_core::io::load(&output).unwrap().get(1, 1)[1] - 0.1).abs() < 1e-3);
}

#[test]
fn a_profile_fitted_to_a_perfect_chart_is_the_identity() {
    let dir = tempfile::tempdir().unwrap();
    // A 6x4 chart image of the reference patches, as a perfect camera would see it.
    let chart = hl_profile::chart::colorchecker_linear();
    let img = LinearImage::from_fn(120, 80, |x, y| {
        let c = chart[(y / 20) * 6 + x / 20];
        [c[0] as f32, c[1] as f32, c[2] as f32]
    });
    let image_path = dir.path().join("chart.exr");
    hl_core::io::save(&img, &image_path).unwrap();

    let csv = ok(&["profile", "sample", p(&image_path)]);
    assert_eq!(csv.lines().count(), 24);
    let csv_path = dir.path().join("patches.csv");
    std::fs::write(&csv_path, csv).unwrap();

    let profile_path = dir.path().join("profile.toml");
    ok(&[
        "profile",
        "fit",
        p(&csv_path),
        "-o",
        p(&profile_path),
        "--name",
        "perfect",
    ]);
    let profile =
        hl_profile::CameraProfile::from_toml(&std::fs::read_to_string(&profile_path).unwrap())
            .unwrap();
    assert_eq!(profile.name, "perfect");
    for (i, row) in profile.camera_to_linear.iter().enumerate() {
        for (j, v) in row.iter().enumerate() {
            let want = if i == j { 1.0 } else { 0.0 };
            assert!((v - want).abs() < 1e-3, "[{i}][{j}] = {v}");
        }
    }
}

#[test]
fn errors_are_reported_with_a_failing_exit_code() {
    let dir = tempfile::tempdir().unwrap();
    let out = dir.path().join("x.png");
    let missing = halation(&["film", "/nonexistent/in.png", "-o", p(&out)]);
    assert!(!missing.status.success());
    assert!(String::from_utf8_lossy(&missing.stderr).contains("reading"));

    let scene = dir.path().join("s.exr");
    ok(&["synth", "-o", p(&scene), "--width", "40", "--height", "30"]);
    let bad_stock = halation(&["film", p(&scene), "-o", p(&out), "-s", "nope"]);
    assert!(!bad_stock.status.success());
    assert!(String::from_utf8_lossy(&bad_stock.stderr).contains("neutral"));

    let bad_lights = halation(&["film", p(&scene), "-o", p(&out), "--lights", "1,2"]);
    assert!(!bad_lights.status.success());
    assert!(String::from_utf8_lossy(&bad_lights.stderr).contains("r,g,b"));

    let bad_ext = halation(&["film", p(&scene), "-o", p(&dir.path().join("x.xyz"))]);
    assert!(!bad_ext.status.success());
}
