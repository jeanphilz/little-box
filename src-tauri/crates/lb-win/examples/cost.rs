//! What each question to Windows costs, and whether the cost grows:
//! `cargo run -p lb-win --example cost`. Reads only, writes no name.
#[cfg(windows)]
use std::time::{Duration, Instant};
#[cfg(windows)]
use windows::Win32::Foundation::FILETIME;
#[cfg(windows)]
use windows::Win32::System::Threading::{
    GetCurrentProcess, GetProcessHandleCount, GetProcessTimes,
};

#[cfg(windows)]
fn spent() -> f64 {
    let mut all = [FILETIME::default(); 4];
    let [a, b, c, d] = &mut all;
    unsafe { GetProcessTimes(GetCurrentProcess(), a, b, c, d) }.unwrap();
    let ms = |time: &FILETIME| {
        ((u64::from(time.dwHighDateTime) << 32) | u64::from(time.dwLowDateTime)) as f64 / 10_000.0
    };
    ms(&all[2]) + ms(&all[3])
}

#[cfg(windows)]
fn handles() -> u32 {
    let mut count = 0;
    unsafe { GetProcessHandleCount(GetCurrentProcess(), &mut count) }.unwrap();
    count
}

#[cfg(windows)]
fn main() {
    let asks: [(&str, fn()); 6] = [
        ("now_playing", || drop(lb_win::now_playing(None))),
        ("connected", || drop(lb_win::connected())),
        ("batteries", || drop(lb_win::batteries())),
        ("battery_saver", || {
            lb_win::battery_saver();
        }),
        ("is_fullscreen", || {
            lb_win::is_fullscreen();
        }),
        ("hour24", || {
            lb_win::hour24();
        }),
    ];
    // What asking many times leaves behind, while a song plays.
    let rest = || {
        let cpu = spent();
        std::thread::sleep(Duration::from_secs(5));
        (spent() - cpu) / 50.0
    };
    println!("at rest: {:.1} % of a core", rest());
    for _ in 0..400 {
        lb_win::now_playing(None);
    }
    println!("at rest after 400 songs read: {:.1} % of a core", rest());
    for (name, ask) in asks {
        ask();
        for round in 0..3 {
            let (cpu, at) = (spent(), Instant::now());
            for _ in 0..40 {
                ask();
            }
            let took = at.elapsed().as_secs_f64() * 1000.0;
            std::thread::sleep(Duration::from_millis(150));
            println!(
                "{name:14} round {round}: {:7.2} ms cpu, {:7.2} ms, {} handles",
                (spent() - cpu) / 40.0,
                took / 40.0,
                handles()
            );
        }
    }
}

#[cfg(not(windows))]
fn main() {}
