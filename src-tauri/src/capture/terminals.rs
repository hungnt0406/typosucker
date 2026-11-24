//! Terminal detection. Editor terminals (VS Code, Cursor, Zed, JetBrains) are
//! deliberately not listed: they count as their editor (FR-014).

/// macOS bundle ids and Linux WM_CLASS names, compared case-insensitively.
pub(crate) const TERMINALS: &[&str] = &[
    "com.apple.Terminal",
    "com.googlecode.iterm2",
    "com.mitchellh.ghostty",
    "net.kovidgoyal.kitty",
    "org.alacritty",
    "Alacritty",
    "com.github.wez.wezterm",
    "org.wezfurlong.wezterm",
    "dev.warp.Warp-Stable",
    "gnome-terminal-server",
    "org.gnome.Terminal",
    "org.gnome.Console",
    "kgx",
    "konsole",
    "xterm",
    "kitty",
    "wezterm",
    "ghostty",
    "tilix",
    "terminator",
    "xfce4-terminal",
    "foot",
];

pub fn is_terminal(id: &str) -> bool {
    TERMINALS.iter().any(|t| t.eq_ignore_ascii_case(id))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_listed_terminal_is_a_terminal_in_any_case() {
        for id in TERMINALS {
            assert!(is_terminal(id), "{id}");
            assert!(is_terminal(&id.to_uppercase()), "{id} upper");
            assert!(is_terminal(&id.to_lowercase()), "{id} lower");
        }
    }

    #[test]
    fn editors_and_other_apps_are_not_terminals() {
        for id in [
            "com.microsoft.VSCode",
            "com.todesktop.230313mzl4w4u92", // Cursor
            "dev.zed.Zed",
            "com.jetbrains.intellij",
            "com.apple.TextEdit",
            "",
            "xterm-but-not-really",
        ] {
            assert!(!is_terminal(id), "{id}");
        }
    }
}
