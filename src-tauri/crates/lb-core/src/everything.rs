//! Queries for Everything (voidtools), the file index of the whole computer.

/// Folders full of files that nobody looks for by name.
const NOISE: [&str; 13] = [
    r":\program files",
    r"\.cargo\",
    r"\.rustup\",
    r"\.cache\",
    r"\appdata\",
    r"\node_modules\",
    r"\$recycle.bin\",
    r":\windows\",
    r":\programdata\",
    r"\windowsapps\",
    r"\.git\",
    r"\target\",
    r"\__pycache__\",
];

/// Query for these words. One of the two longest is in the name of the file, the
/// others in its path. They are quoted: what is typed in the launcher is text,
/// not the syntax of Everything. `None` if it is too short to mean something.
pub fn query(text: &str) -> Option<String> {
    let mut words: Vec<String> = text
        .split_whitespace()
        .map(|word| word.replace('"', ""))
        .filter(|word| !word.is_empty())
        .collect();
    words.sort_by_key(|word| std::cmp::Reverse(word.chars().count()));
    if words.first()?.chars().count() < 3 {
        return None;
    }
    let ways: Vec<String> = (0..words.len().min(2))
        .map(|named| {
            let others = words
                .iter()
                .enumerate()
                .filter(|(index, _)| *index != named);
            let places: String = others
                .map(|(_, word)| format!(" path:\"{word}\""))
                .collect();
            format!("\"{}\"{places}", words[named])
        })
        .collect();
    Some(match &ways[..] {
        [one] => one.clone(),
        _ => format!("<{}>", ways.join(">|<")),
    })
}

/// Uses the syntax of Everything: `ext:pdf`, `*.docx`, `size:>1gb`.
pub fn is_syntax(text: &str) -> bool {
    text.contains([':', '*', '|', '<', '>', '"'])
}

pub fn is_noise(path: &str) -> bool {
    let path = path.to_lowercase();
    NOISE.iter().any(|folder| path.contains(folder))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_typed_stays_text() {
        assert_eq!(query("  "), None);
        assert_eq!(query("ab"), None);
        assert_eq!(query("a|b\"c").as_deref(), Some("\"a|bc\""));
        assert_eq!(
            query("my report").as_deref(),
            Some("<\"report\" path:\"my\">|<\"my\" path:\"report\">")
        );
        assert!(is_syntax("ext:pdf") && !is_syntax("my report"));
    }

    #[test]
    fn system_folders_are_noise() {
        assert!(is_noise(r"C:\Users\me\AppData\Local\x.txt"));
        assert!(is_noise(r"C:\Windows\notepad.exe"));
        assert!(!is_noise(r"D:\Films\Windows\x.mkv"));
    }
}
