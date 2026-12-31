//! Banco de pruebas del motor de audio: reproduce en silencio (mute) por la salida real,
//! con carga de CPU opcional en otro proceso, y cuenta los cortes.
//!
//! audio_stress --secs 60 --load 6 --prio normal|above --cf 2 --eq --norm --commands archivo...
//! La carga corre aparte, siempre con tiempo límite.

use play_any_lib::audio::engine::{EngineEvent, EngineInitOptions};
use play_any_lib::audio::{AudioEngine, TrackSource, Transition};
use std::path::PathBuf;
use std::process::{Child, Command};
use std::sync::OnceLock;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

static ENGINE: OnceLock<AudioEngine> = OnceLock::new();
static FILES: OnceLock<Vec<PathBuf>> = OnceLock::new();
static INDEX: AtomicUsize = AtomicUsize::new(0);

fn play(i: usize, transition: Transition) {
    let (Some(engine), Some(files)) = (ENGINE.get(), FILES.get()) else {
        return;
    };
    engine
        .load_and_play(TrackSource::new(&files[i % files.len()]), transition)
        .expect("cargar tema");
}

struct KillOnDrop(Child);
impl Drop for KillOnDrop {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn burn(threads: usize, secs: u64, above: bool) {
    let deadline = Instant::now() + Duration::from_secs(secs);
    let handles: Vec<_> = (0..threads)
        .map(|_| {
            std::thread::spawn(move || {
                #[cfg(windows)]
                if above {
                    use windows::Win32::System::Threading::{
                        GetCurrentThread, SetThreadPriority, THREAD_PRIORITY_ABOVE_NORMAL,
                    };
                    let _ = unsafe {
                        SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_ABOVE_NORMAL)
                    };
                }
                #[cfg(not(windows))]
                let _ = above;
                let mut x = 1.000_1f64;
                while Instant::now() < deadline {
                    for _ in 0..20_000 {
                        x = std::hint::black_box((x * 1.000_000_1).sqrt() + 0.5);
                    }
                }
            })
        })
        .collect();
    for h in handles {
        let _ = h.join();
    }
}

/// CPU usada por este proceso, en ms.
#[cfg(windows)]
fn own_cpu_ms() -> f64 {
    use windows::Win32::Foundation::FILETIME;
    use windows::Win32::System::Threading::{GetCurrentProcess, GetProcessTimes};
    let ms = |f: FILETIME| {
        ((u64::from(f.dwHighDateTime) << 32) | u64::from(f.dwLowDateTime)) as f64 / 10_000.0
    };
    let (mut c, mut e, mut k, mut u) = Default::default();
    let _ = unsafe { GetProcessTimes(GetCurrentProcess(), &mut c, &mut e, &mut k, &mut u) };
    ms(k) + ms(u)
}

#[cfg(not(windows))]
fn own_cpu_ms() -> f64 {
    0.0
}

fn main() {
    let (mut secs, mut load, mut cf) = (60u64, 0usize, 0u8);
    let (mut above, mut eq, mut norm, mut commands, mut is_burn) =
        (false, false, false, false, false);
    let mut files = Vec::new();
    let mut args = std::env::args().skip(1);
    while let Some(a) = args.next() {
        match a.as_str() {
            "--burn" => is_burn = true,
            "--secs" => secs = args.next().unwrap().parse().unwrap(),
            "--load" => load = args.next().unwrap().parse().unwrap(),
            "--cf" => cf = args.next().unwrap().parse().unwrap(),
            "--prio" => above = args.next().unwrap() == "above",
            "--eq" => eq = true,
            "--norm" => norm = true,
            "--commands" => commands = true,
            _ => files.push(PathBuf::from(a)),
        }
    }
    if is_burn {
        burn(load, secs, above);
        return;
    }
    assert!(!files.is_empty(), "faltan archivos");

    FILES.set(files).unwrap();
    let engine = AudioEngine::new(
        EngineInitOptions {
            volume: 0.5,
            muted: true,
            eq_enabled: eq,
            eq_bands: [-2.0, -1.0, 0.5, 2.0, 3.0, 3.0, 2.0, 1.0, 0.5, -1.0],
            loudness_normalize: norm,
            crossfade_secs: cf,
            cut_log_path: std::env::var_os("CUT_LOG").map(PathBuf::from),
        },
        |event| {
            if event == EngineEvent::NearEnd {
                play(INDEX.fetch_add(1, Ordering::AcqRel) + 1, Transition::Natural);
            }
        },
    )
    .expect("motor de audio");

    let engine = ENGINE.get_or_init(|| engine);
    play(0, Transition::Cut);
    std::thread::sleep(Duration::from_secs(1));

    let _burner = (load > 0).then(|| {
        KillOnDrop(
            Command::new(std::env::current_exe().unwrap())
                .args(["--burn", "--load", &load.to_string()])
                .args(["--secs", &(secs + 5).to_string()])
                .args(["--prio", if above { "above" } else { "normal" }])
                .spawn()
                .expect("carga"),
        )
    });

    let start = Instant::now();
    let base = engine.cut_totals();
    let cpu_base = own_cpu_ms();
    let mut last_cmd = Instant::now();
    let mut seek_next = true;
    let mut pending = false;
    let (mut seek_ms, mut track_ms) = (Vec::new(), Vec::new());
    while start.elapsed() < Duration::from_secs(secs) {
        std::thread::sleep(Duration::from_millis(20));
        if commands {
            if pending && let Some(took) = engine.last_response() {
                pending = false;
                let ms = took.as_secs_f64() * 1000.0;
                if seek_next { track_ms.push(ms) } else { seek_ms.push(ms) }
            }
            if last_cmd.elapsed() > Duration::from_millis(1500) {
                last_cmd = Instant::now();
                if seek_next {
                    engine.seek(20.0 + (INDEX.load(Ordering::Acquire) % 5) as f64 * 11.0);
                } else {
                    play(INDEX.fetch_add(1, Ordering::AcqRel) + 1, Transition::Cut);
                }
                seek_next = !seek_next;
                pending = true;
            }
        }
    }
    let t = engine.cut_totals();
    let med = |v: &mut Vec<f64>| {
        v.sort_by(f64::total_cmp);
        if v.is_empty() { (0.0, 0.0) } else { (v[v.len() / 2], v[v.len() - 1]) }
    };
    let (s, tr) = (med(&mut seek_ms), med(&mut track_ms));
    println!(
        "segs={secs} carga={load}{} cf={cf} eq={eq} norm={norm} | cortes={} ({:.0} ms) | esperas={} ({:.0} ms) | cpu={:.0} ms/min | temas={} | adelantar med/max={:.0}/{:.0} ms cambiar={:.0}/{:.0} ms",
        if above { " alta" } else { "" },
        t.cuts - base.cuts,
        (t.cut_us - base.cut_us) as f64 / 1000.0,
        t.waits - base.waits,
        (t.wait_us - base.wait_us) as f64 / 1000.0,
        (own_cpu_ms() - cpu_base) * 60.0 / secs as f64,
        INDEX.load(Ordering::Acquire) + 1,
        s.0, s.1, tr.0, tr.1
    );
}
