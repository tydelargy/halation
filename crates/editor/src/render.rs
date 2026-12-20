//! Background work: loading images and rendering previews.
//!
//! The UI thread never waits on either. The renderer keeps only the newest
//! request, so dragging a slider does not build up a queue of stale frames.

use hl_core::LinearImage;
use hl_core::io::to_srgb8;
use hl_film::{Film, FilmStock, View};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::Instant;

/// What to draw.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ViewMode {
    /// The scene as a plain sRGB image, clipped. Shows what the film adds.
    Original,
    /// The finished print.
    #[default]
    Print,
    /// The developed negative.
    Negative,
}

impl ViewMode {
    /// All modes, for a picker.
    pub const ALL: [ViewMode; 3] = [ViewMode::Original, ViewMode::Print, ViewMode::Negative];

    /// A label for the picker.
    pub fn label(self) -> &'static str {
        match self {
            ViewMode::Original => "Original",
            ViewMode::Print => "Print",
            ViewMode::Negative => "Negative",
        }
    }
}

/// A request to render a preview.
#[derive(Debug, Clone)]
pub struct Job {
    /// Increases with each request. Frames carry it back.
    pub id: u64,
    /// The scene, with exposure already applied.
    pub image: Arc<LinearImage>,
    /// The film.
    pub stock: FilmStock,
    /// What to draw.
    pub view: ViewMode,
}

/// A finished preview.
#[derive(Debug, Clone)]
pub struct Frame {
    /// The id of the job that made it.
    pub id: u64,
    /// Width and height.
    pub size: [usize; 2],
    /// Interleaved 8-bit sRGB.
    pub rgb8: Vec<u8>,
    /// How long it took.
    pub millis: u128,
    /// Set when the stock was rejected.
    pub error: Option<String>,
}

/// Render one job on this thread.
pub fn render(job: &Job) -> Frame {
    let started = Instant::now();
    let (w, h) = (job.image.width(), job.image.height());
    let result = match job.view {
        ViewMode::Original => Ok(to_srgb8(&job.image)),
        ViewMode::Print | ViewMode::Negative => Film::new(job.stock.clone()).map(|film| {
            let view = if job.view == ViewMode::Print {
                View::Print
            } else {
                View::Negative
            };
            to_srgb8(&film.develop_view(&job.image, view))
        }),
    };
    match result {
        Ok(rgb8) => Frame {
            id: job.id,
            size: [w, h],
            rgb8,
            millis: started.elapsed().as_millis(),
            error: None,
        },
        Err(e) => Frame {
            id: job.id,
            size: [w, h],
            rgb8: to_srgb8(&job.image),
            millis: started.elapsed().as_millis(),
            error: Some(e.to_string()),
        },
    }
}

/// A worker thread that renders the newest job.
pub struct Renderer {
    jobs: Sender<Job>,
    frames: Receiver<Frame>,
}

impl Renderer {
    /// Start the worker. `wake` is called after each frame, to repaint the UI.
    pub fn new(wake: impl Fn() + Send + 'static) -> Self {
        let (jobs, job_rx) = channel::<Job>();
        let (frame_tx, frames) = channel::<Frame>();
        std::thread::spawn(move || {
            while let Ok(mut job) = job_rx.recv() {
                // Skip to the newest request.
                while let Ok(newer) = job_rx.try_recv() {
                    job = newer;
                }
                if frame_tx.send(render(&job)).is_err() {
                    break;
                }
                wake();
            }
        });
        Self { jobs, frames }
    }

    /// Ask for a render.
    pub fn submit(&self, job: Job) {
        let _ = self.jobs.send(job);
    }

    /// The newest finished frame, if any arrived since the last call.
    pub fn latest(&self) -> Option<Frame> {
        let mut latest = None;
        while let Ok(f) = self.frames.try_recv() {
            latest = Some(f);
        }
        latest
    }
}

/// The result of loading an image.
pub struct Loaded {
    /// Which file.
    pub path: PathBuf,
    /// The scene, or what went wrong.
    pub image: Result<Arc<LinearImage>, String>,
}

/// Loads images on background threads.
pub struct Loader {
    results: Receiver<Loaded>,
    tx: Sender<Loaded>,
    wake: Arc<dyn Fn() + Send + Sync>,
}

impl Loader {
    /// A loader. `wake` is called when an image is ready.
    pub fn new(wake: impl Fn() + Send + Sync + 'static) -> Self {
        let (tx, results) = channel();
        Self {
            results,
            tx,
            wake: Arc::new(wake),
        }
    }

    /// Start loading `path`.
    pub fn load(&self, path: PathBuf) {
        let (tx, wake) = (self.tx.clone(), self.wake.clone());
        std::thread::spawn(move || {
            let image = hl_raw::open(&path).map(Arc::new).map_err(|e| e.to_string());
            let _ = tx.send(Loaded { path, image });
            wake();
        });
    }

    /// The newest loaded image, if any.
    pub fn latest(&self) -> Option<Loaded> {
        let mut latest = None;
        while let Ok(l) = self.results.try_recv() {
            latest = Some(l);
        }
        latest
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use hl_film::presets;
    use std::time::Duration;

    fn job(id: u64, view: ViewMode) -> Job {
        Job {
            id,
            image: Arc::new(LinearImage::filled(32, 24, [0.18; 3])),
            stock: presets::by_name("neutral").unwrap(),
            view,
        }
    }

    #[test]
    fn rendering_gives_a_frame_of_the_right_size_for_every_view() {
        for view in ViewMode::ALL {
            let f = render(&job(5, view));
            assert_eq!(f.id, 5);
            assert_eq!(f.size, [32, 24]);
            assert_eq!(f.rgb8.len(), 32 * 24 * 3);
            assert!(f.error.is_none());
        }
    }

    #[test]
    fn the_original_view_is_just_srgb() {
        let f = render(&job(1, ViewMode::Original));
        // 0.18 linear is about 118 in sRGB.
        assert!((i32::from(f.rgb8[0]) - 118).abs() <= 1, "{}", f.rgb8[0]);
    }

    #[test]
    fn the_print_differs_from_the_original() {
        let a = render(&job(1, ViewMode::Original));
        let b = render(&job(1, ViewMode::Print));
        let n = render(&job(1, ViewMode::Negative));
        assert_ne!(a.rgb8, b.rgb8);
        assert_ne!(b.rgb8, n.rgb8);
    }

    #[test]
    fn a_bad_stock_gives_an_error_frame_not_a_crash() {
        let mut j = job(2, ViewMode::Print);
        j.stock.negative.layers[0].curve.gamma = -1.0;
        let f = render(&j);
        assert!(f.error.as_deref().is_some_and(|e| e.contains("gamma")));
        assert_eq!(f.rgb8.len(), 32 * 24 * 3);
    }

    #[test]
    fn the_renderer_delivers_the_newest_job() {
        let r = Renderer::new(|| {});
        for id in 1..=6 {
            r.submit(job(id, ViewMode::Print));
        }
        let mut last = 0;
        for _ in 0..200 {
            if let Some(f) = r.latest() {
                last = f.id;
            }
            if last == 6 {
                break;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        assert_eq!(last, 6);
    }

    #[test]
    fn the_loader_reports_success_and_failure() {
        let dir = tempfile::tempdir().unwrap();
        let good = dir.path().join("a.exr");
        hl_core::io::save(&LinearImage::filled(4, 4, [1.0; 3]), &good).unwrap();
        let loader = Loader::new(|| {});
        loader.load(good.clone());
        let wait = |loader: &Loader| {
            for _ in 0..200 {
                if let Some(l) = loader.latest() {
                    return l;
                }
                std::thread::sleep(Duration::from_millis(10));
            }
            panic!("timed out");
        };
        let l = wait(&loader);
        assert_eq!(l.path, good);
        assert!(l.image.is_ok());
        loader.load(dir.path().join("missing.png"));
        assert!(wait(&loader).image.is_err());
    }
}
