//! La fonction seule, sans l'application : `cargo run -p lb-win --example accents`.

#[cfg(windows)]
fn main() {
    use lb_core::config::Config;
    use lb_win::{Engine, Options};

    let engine = Engine::start(Config::default(), Options::default());
    let _engine = match engine {
        Ok(engine) => engine,
        Err(error) => return eprintln!("Impossible d'installer le hook : {error}"),
    };
    println!("Maintenez une lettre dans n'importe quelle application. Entrée pour quitter.");
    let _ = std::io::stdin().read_line(&mut String::new());
}

#[cfg(not(windows))]
fn main() {}
