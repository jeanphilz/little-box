//! Run from a package (see `docs/microsoft-store.md`): what Windows lets a copy
//! from the Microsoft Store do. The report goes to the file named in
//! `report.txt`, next to the program.

#[cfg(windows)]
fn main() {
    use std::fmt::Write;

    use windows::Win32::System::Registry::{HKEY_CURRENT_USER, REG_DWORD, RegSetKeyValueW};
    use windows::core::w;

    let program = std::env::current_exe().expect("program");
    let folder = program.parent().expect("folder");
    let out = std::fs::read_to_string(folder.join("report.txt")).expect("report.txt");
    let out = std::path::Path::new(out.trim());
    let packaged = lb_win::is_packaged();
    if std::env::args().any(|argument| argument == "--child") || !packaged {
        let data = std::env::var("APPDATA").unwrap_or_default();
        let _ = std::fs::write(format!("{data}\\lb-packaged-child.txt"), "child");
        let _ = std::fs::write(
            out.with_extension("child.txt"),
            format!("packaged {packaged}\n"),
        );
        return;
    }
    let mut report = format!("packaged {packaged}\n");
    let _ = writeln!(report, "startup {}", lb_win::startup_enabled());
    let _ = writeln!(report, "startup on {:?}", lb_win::set_startup(true));
    let _ = writeln!(report, "startup {}", lb_win::startup_enabled());
    let _ = writeln!(report, "startup off {:?}", lb_win::set_startup(false));
    let value = 1u32;
    let written = unsafe {
        RegSetKeyValueW(
            HKEY_CURRENT_USER,
            w!("Software\\little-box-probe"),
            w!("Value"),
            REG_DWORD.0,
            Some((&raw const value).cast()),
            4,
        )
    };
    let _ = writeln!(report, "registry {written:?}");
    // The same program, outside of the package.
    let outside = std::fs::read_to_string(folder.join("outside.txt")).unwrap_or_default();
    let _ = writeln!(report, "open {}", lb_win::open_target(outside.trim()));
    let _ = std::fs::write(out, report);
}

#[cfg(not(windows))]
fn main() {}
