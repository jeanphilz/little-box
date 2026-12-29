//! Tells the notifications for a few seconds: `cargo run -p lb-win --example notices`.
//! With `press`, presses the last button of each one; with `leave`, gives them back to
//! Windows after six seconds, as when an application takes the whole screen.
#[cfg(windows)]
use lb_win::{Answer, NoticeEvent, NoticeWatch};
#[cfg(windows)]
use std::sync::mpsc::channel;
#[cfg(windows)]
use std::time::{Duration, Instant};

#[cfg(windows)]
fn main() {
    let press = std::env::args().any(|one| one == "press");
    let leave = std::env::args().any(|one| one == "leave");
    let (send, told) = channel();
    let start = Instant::now();
    let takes = move || !leave || start.elapsed() < Duration::from_secs(6);
    let watch = NoticeWatch::new(takes, move |event| send.send(event).unwrap()).unwrap();
    while start.elapsed() < Duration::from_secs(14) {
        let Ok(event) = told.recv_timeout(Duration::from_millis(200)) else {
            continue;
        };
        println!("{:>5} ms {event:?}", start.elapsed().as_millis());
        if let (true, NoticeEvent::Come(notice)) = (press, &event)
            && let Some(action) = notice.actions.last()
        {
            std::thread::sleep(Duration::from_millis(900));
            println!(
                "{:>5} ms press {}",
                start.elapsed().as_millis(),
                action.label
            );
            watch.answer(notice.id, Answer::Press(action.at));
        }
    }
}

#[cfg(not(windows))]
fn main() {}
