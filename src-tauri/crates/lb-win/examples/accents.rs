//! The feature on its own, without the app: `cargo run -p lb-win --example accents`.

#[cfg(windows)]
fn main() {
    use lb_core::config::Config;
    use lb_win::{Engine, Options};

    let engine = Engine::start(Config::default(), Options::default());
    let _engine = match engine {
        Ok(engine) => engine,
        Err(error) => return eprintln!("Could not install the hook: {error}"),
    };
    println!("Hold a letter in any application. Press Enter to quit.");
    let _ = std::io::stdin().read_line(&mut String::new());
}

#[cfg(not(windows))]
fn main() {}
