//! The command implementations. Each takes parsed arguments and does the work,
//! so they can be read without the argument parser.

use anyhow::{Context, Result, bail};
use clap::{Args, Subcommand, ValueEnum};
use hl_core::LinearImage;
use hl_film::{Film, FilmStock, View, presets};
use hl_profile::{CameraProfile, FitOptions};
use hl_raw::{DevelopOptions, Exposure, HighlightMode, ProfileChoice, WhiteBalance};
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, ValueEnum)]
pub enum DemosaicArg {
    Bilinear,
    Mhc,
}

#[derive(Clone, Copy, ValueEnum)]
pub enum ViewArg {
    Print,
    Negative,
}

/// Options shared by the commands that develop raws.
#[derive(Args)]
pub struct RawArgs {
    /// Demosaic method.
    #[arg(long, value_enum, default_value = "mhc")]
    demosaic: DemosaicArg,
    /// White balance: `as-shot`, `none`, or three multipliers like `2.1,1,1.6`.
    #[arg(long, default_value = "as-shot")]
    wb: String,
    /// Do not clip highlights to the lowest channel's saturation.
    #[arg(long)]
    keep_highlights: bool,
    /// Camera profile: `embedded`, `none`, or the path of a profile TOML.
    #[arg(long, default_value = "embedded")]
    profile: String,
}

/// Exposure options.
#[derive(Args)]
pub struct ExposureArgs {
    /// Exposure change in stops, applied to the scene-linear image.
    #[arg(long, allow_hyphen_values = true)]
    ev: Option<f32>,
    /// Place the geometric mean luminance at 0.18.
    #[arg(long, conflicts_with = "ev")]
    auto_exposure: bool,
}

#[derive(Args)]
pub struct DevelopArgs {
    /// A raw file.
    input: PathBuf,
    /// Output file. Use .exr to keep the highlights; the format follows the extension.
    #[arg(short, long)]
    output: PathBuf,
    #[command(flatten)]
    raw: RawArgs,
    #[command(flatten)]
    exposure: ExposureArgs,
}

#[derive(Args)]
pub struct FilmArgs {
    /// A raw file or an image (png, jpg, tif, exr).
    input: PathBuf,
    /// Output file (png, tif, jpg or exr).
    #[arg(short, long)]
    output: PathBuf,
    /// A built-in stock name, or the path of a stock TOML.
    #[arg(short, long, default_value = "neutral")]
    stock: String,
    /// Show the print or the developed negative.
    #[arg(long, value_enum, default_value = "print")]
    view: ViewArg,
    /// Shrink the input so its long edge is at most this many pixels first.
    #[arg(long)]
    max_edge: Option<usize>,
    /// Multiply the stock's halation strength.
    #[arg(long)]
    halation_scale: Option<f64>,
    /// Set the grain amount (RMS density). 0 turns grain off.
    #[arg(long)]
    grain: Option<f64>,
    /// Negative exposure in stops, on top of the stock's.
    #[arg(long, allow_hyphen_values = true)]
    negative_ev: Option<f64>,
    /// Print exposure in stops.
    #[arg(long, allow_hyphen_values = true)]
    print_ev: Option<f64>,
    /// Printer light trim in stops: `r,g,b`. More red light makes a less red print.
    #[arg(long, value_delimiter = ',', allow_hyphen_values = true)]
    lights: Option<Vec<f64>>,
    #[command(flatten)]
    raw: RawArgs,
    #[command(flatten)]
    exposure: ExposureArgs,
}

#[derive(Args)]
pub struct StocksArgs {
    /// Print this stock as TOML. Without it, list the names.
    name: Option<String>,
}

#[derive(Subcommand)]
pub enum ProfileCommand {
    /// Build a profile from the colour matrix stored in a raw file.
    FromRaw {
        /// A raw file.
        input: PathBuf,
        /// Where to write the profile TOML.
        #[arg(short, long)]
        output: PathBuf,
    },
    /// Sample a 6x4 colour chart from an image and print the 24 patches as CSV.
    Sample {
        /// An image of the chart, developed with `--profile none`.
        input: PathBuf,
        /// The chart's rectangle in pixels as `x,y,w,h`. Defaults to the whole image.
        #[arg(long, value_delimiter = ',')]
        chart: Option<Vec<usize>>,
    },
    /// Fit a profile to 24 chart patches against the ColorChecker reference.
    Fit {
        /// A CSV of 24 `r,g,b` lines from `profile sample`.
        patches: PathBuf,
        /// Where to write the profile TOML.
        #[arg(short, long)]
        output: PathBuf,
        /// A name for the profile.
        #[arg(long, default_value = "fitted")]
        name: String,
        /// Do not force white to stay white.
        #[arg(long)]
        free_white: bool,
    },
}

#[derive(Args)]
pub struct SynthArgs {
    /// Output file.
    #[arg(short, long)]
    output: PathBuf,
    /// Width in pixels.
    #[arg(long, default_value_t = 1500)]
    width: usize,
    /// Height in pixels.
    #[arg(long, default_value_t = 1000)]
    height: usize,
}

#[derive(Args)]
pub struct InfoArgs {
    /// A raw file.
    input: PathBuf,
}

/// Turn the raw options into develop options.
fn develop_options(raw: &RawArgs, exposure: &ExposureArgs) -> Result<DevelopOptions> {
    let white_balance = match raw.wb.as_str() {
        "as-shot" => WhiteBalance::AsShot,
        "none" => WhiteBalance::None,
        other => {
            let v: Vec<f32> = other
                .split(',')
                .map(|s| s.trim().parse())
                .collect::<Result<_, _>>()
                .context("--wb needs as-shot, none or r,g,b")?;
            if v.len() != 3 {
                bail!("--wb needs three multipliers, got {}", v.len());
            }
            WhiteBalance::Multipliers([v[0], v[1], v[2]])
        }
    };
    let profile = match raw.profile.as_str() {
        "embedded" => ProfileChoice::Embedded,
        "none" => ProfileChoice::None,
        path => ProfileChoice::Custom(CameraProfile::from_toml(
            &std::fs::read_to_string(path).with_context(|| format!("reading profile {path}"))?,
        )?),
    };
    Ok(DevelopOptions {
        demosaic: match raw.demosaic {
            DemosaicArg::Bilinear => hl_raw::Demosaic::Bilinear,
            DemosaicArg::Mhc => hl_raw::Demosaic::MalvarHeCutler,
        },
        white_balance,
        highlights: if raw.keep_highlights {
            HighlightMode::Keep
        } else {
            HighlightMode::Clip
        },
        exposure: match (exposure.ev, exposure.auto_exposure) {
            (Some(ev), _) => Exposure::Ev(ev),
            (None, true) => Exposure::Auto,
            (None, false) => Exposure::Raw,
        },
        profile,
    })
}

/// Load a raw (with options) or an ordinary image, then apply exposure to images.
fn load_input(path: &Path, raw: &RawArgs, exposure: &ExposureArgs) -> Result<LinearImage> {
    if hl_raw::is_raw(path) {
        let file = hl_raw::load_raw(path).with_context(|| format!("reading {}", path.display()))?;
        return Ok(hl_raw::develop(&file, &develop_options(raw, exposure)?));
    }
    let mut img = hl_raw::open(path).with_context(|| format!("reading {}", path.display()))?;
    match (exposure.ev, exposure.auto_exposure) {
        (Some(ev), _) => img.scale(2f32.powf(ev)),
        (None, true) => img.scale(img.auto_exposure_gain(0.18)),
        _ => {}
    }
    Ok(img)
}

pub fn develop(a: DevelopArgs) -> Result<()> {
    let img = load_input(&a.input, &a.raw, &a.exposure)?;
    hl_core::io::save(&img, &a.output)?;
    eprintln!(
        "wrote {} ({}x{})",
        a.output.display(),
        img.width(),
        img.height()
    );
    Ok(())
}

/// Resolve a stock by built-in name or TOML path.
pub fn load_stock(name: &str) -> Result<FilmStock> {
    if let Some(s) = presets::by_name(name) {
        return Ok(s);
    }
    let text = std::fs::read_to_string(name).with_context(|| {
        format!(
            "`{name}` is not a built-in stock ({}) and is not a readable file",
            presets::NAMES.join(", ")
        )
    })?;
    Ok(FilmStock::from_toml(&text)?)
}

pub fn film(a: FilmArgs) -> Result<()> {
    let mut stock = load_stock(&a.stock)?;
    if let Some(s) = a.halation_scale {
        stock.halation.strength.iter_mut().for_each(|v| *v *= s);
    }
    if let Some(g) = a.grain {
        stock.grain.amount = g;
    }
    if let Some(ev) = a.negative_ev {
        stock.exposure_ev += ev;
    }
    if let Some(ev) = a.print_ev {
        stock.print.exposure_ev = ev;
    }
    if let Some(l) = &a.lights {
        let [r, g, b] = l[..] else {
            bail!("--lights needs three values: r,g,b")
        };
        stock.print.lights_ev = [r, g, b];
    }
    let film = Film::new(stock)?;

    let mut img = load_input(&a.input, &a.raw, &a.exposure)?;
    if let Some(edge) = a.max_edge {
        img = img.downscaled(edge);
    }
    let started = std::time::Instant::now();
    let out = film.develop_view(
        &img,
        match a.view {
            ViewArg::Print => View::Print,
            ViewArg::Negative => View::Negative,
        },
    );
    hl_core::io::save(&out, &a.output)?;
    eprintln!(
        "wrote {} ({}x{}) in {:.2}s with stock `{}`",
        a.output.display(),
        out.width(),
        out.height(),
        started.elapsed().as_secs_f32(),
        film.stock().name
    );
    Ok(())
}

pub fn stocks(a: StocksArgs) -> Result<()> {
    match a.name {
        None => {
            for name in presets::NAMES {
                let s = presets::by_name(name).expect("listed names exist");
                println!("{name:<16}{}", s.description);
            }
        }
        Some(name) => print!("{}", load_stock(&name)?.to_toml()),
    }
    Ok(())
}

pub fn profile(c: ProfileCommand) -> Result<()> {
    match c {
        ProfileCommand::FromRaw { input, output } => {
            let raw = hl_raw::load_raw(&input)?;
            let Some(p) = raw.profile else {
                bail!("{} has no colour matrix", input.display())
            };
            std::fs::write(&output, p.to_toml()?)?;
            eprintln!("wrote {} for {}", output.display(), p.name);
        }
        ProfileCommand::Sample { input, chart } => {
            let img = hl_core::io::load(&input)?;
            let rect = match chart.as_deref() {
                Some(&[x, y, w, h]) => (x, y, w, h),
                Some(_) => bail!("--chart needs four values: x,y,w,h"),
                None => (0, 0, img.width(), img.height()),
            };
            for p in sample_chart(&img, rect)? {
                println!("{:.6}, {:.6}, {:.6}", p[0], p[1], p[2]);
            }
        }
        ProfileCommand::Fit {
            patches,
            output,
            name,
            free_white,
        } => {
            let camera = hl_profile::parse_patches(&std::fs::read_to_string(&patches)?)?;
            let reference = hl_profile::chart::colorchecker_linear();
            let p = hl_profile::fit(
                &name,
                &camera,
                &reference,
                FitOptions {
                    preserve_white: !free_white,
                },
            )?;
            let r = hl_profile::evaluate(&p, &camera, &reference);
            std::fs::write(&output, p.to_toml()?)?;
            eprintln!(
                "wrote {}: mean dE {:.2}, worst {:.2}",
                output.display(),
                r.mean,
                r.max
            );
            for (n, de) in hl_profile::chart::COLORCHECKER_NAMES
                .iter()
                .zip(&r.per_patch)
            {
                eprintln!("  {n:<14}{de:>6.2}");
            }
        }
    }
    Ok(())
}

/// Average the middle of each patch of a 6x4 chart inside `rect = (x, y, w, h)`.
pub fn sample_chart(
    img: &LinearImage,
    rect: (usize, usize, usize, usize),
) -> Result<Vec<[f64; 3]>> {
    let (x0, y0, w, h) = rect;
    if x0 + w > img.width() || y0 + h > img.height() || w < 12 || h < 8 {
        bail!(
            "chart rectangle {rect:?} does not fit a {}x{} image",
            img.width(),
            img.height()
        );
    }
    let (pw, ph) = (w as f64 / 6.0, h as f64 / 4.0);
    let mut out = Vec::with_capacity(24);
    for row in 0..4 {
        for col in 0..6 {
            // The middle half of each patch, away from borders.
            let (cx, cy) = (
                x0 as f64 + (col as f64 + 0.5) * pw,
                y0 as f64 + (row as f64 + 0.5) * ph,
            );
            let (rx, ry) = ((pw * 0.25).max(1.0), (ph * 0.25).max(1.0));
            let mut acc = [0.0f64; 3];
            let mut n = 0.0;
            for y in (cy - ry) as usize..(cy + ry) as usize {
                for x in (cx - rx) as usize..(cx + rx) as usize {
                    let p = img.get(x, y);
                    for c in 0..3 {
                        acc[c] += f64::from(p[c]);
                    }
                    n += 1.0;
                }
            }
            out.push([acc[0] / n, acc[1] / n, acc[2] / n]);
        }
    }
    Ok(out)
}

pub fn synth(a: SynthArgs) -> Result<()> {
    let img = hl_core::synth::test_scene(a.width, a.height);
    hl_core::io::save(&img, &a.output)?;
    eprintln!("wrote {} ({}x{})", a.output.display(), a.width, a.height);
    Ok(())
}

pub fn info(a: InfoArgs) -> Result<()> {
    let raw = hl_raw::load_raw(&a.input)?;
    println!("camera:       {} {}", raw.make, raw.model);
    println!("size:         {}x{}", raw.mosaic.width, raw.mosaic.height);
    println!("pattern:      {:?}", raw.mosaic.cfa);
    println!(
        "as-shot wb:   {:.3}, {:.3}, {:.3}",
        raw.as_shot_wb[0], raw.as_shot_wb[1], raw.as_shot_wb[2]
    );
    println!("orientation:  {}", raw.orientation);
    println!(
        "profile:      {}",
        raw.profile.as_ref().map_or("none", |p| p.name.as_str())
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sample_chart_reads_each_patch() {
        // A 6x4 chart where patch i holds value i / 100.
        let img = LinearImage::from_fn(120, 80, |x, y| {
            let i = (y / 20) * 6 + x / 20;
            [i as f32 / 100.0; 3]
        });
        let patches = sample_chart(&img, (0, 0, 120, 80)).unwrap();
        assert_eq!(patches.len(), 24);
        for (i, p) in patches.iter().enumerate() {
            assert!((p[1] - i as f64 / 100.0).abs() < 1e-6, "patch {i}: {p:?}");
        }
    }

    #[test]
    fn sample_chart_honours_the_rectangle_and_rejects_bad_ones() {
        let img = LinearImage::filled(100, 100, [0.5; 3]);
        assert!(sample_chart(&img, (50, 50, 80, 80)).is_err());
        assert!(sample_chart(&img, (0, 0, 5, 5)).is_err());
        assert!(sample_chart(&img, (10, 10, 60, 40)).is_ok());
    }

    #[test]
    fn unknown_stocks_explain_themselves() {
        let err = load_stock("no-such-stock").unwrap_err().to_string();
        assert!(err.contains("neutral"), "{err}");
    }

    #[test]
    fn bad_wb_is_rejected() {
        let raw = RawArgs {
            demosaic: DemosaicArg::Mhc,
            wb: "1,2".into(),
            keep_highlights: false,
            profile: "embedded".into(),
        };
        let exp = ExposureArgs {
            ev: None,
            auto_exposure: false,
        };
        assert!(develop_options(&raw, &exp).is_err());
        let raw = RawArgs {
            wb: "2.0,1,1.5".into(),
            ..raw
        };
        assert!(develop_options(&raw, &exp).is_ok());
    }
}
