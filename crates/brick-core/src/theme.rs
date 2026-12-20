//! Colour themes, based on well-known code editor and terminal palettes.
//! Each app picks what it needs; `voices` are four distinct note colours (SATB in the
//! notation app), chosen so none of them clashes with `warn`.

use crate::canvas::Rgb;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Theme {
    pub name: &'static str,
    /// Main background.
    pub bg: Rgb,
    /// Header, status bar and dialog background.
    pub panel: Rgb,
    /// Main text and symbols.
    pub ink: Rgb,
    /// Secondary text.
    pub dim: Rgb,
    /// Staff and tab lines.
    pub line: Rgb,
    /// Headings and highlights.
    pub accent: Rgb,
    /// Errors (for example, notes that cannot be played).
    pub warn: Rgb,
    /// Warnings (for example, a wide hand stretch).
    pub caution: Rgb,
    pub voices: [Rgb; 4],
}

const fn hex(v: u32) -> Rgb {
    Rgb((v >> 16) as u8, (v >> 8) as u8, v as u8)
}

macro_rules! theme {
    ($name:expr, bg $bg:expr, panel $panel:expr, ink $ink:expr, dim $dim:expr, line $line:expr,
     accent $accent:expr, warn $warn:expr, caution $caution:expr, voices $v0:expr, $v1:expr, $v2:expr, $v3:expr) => {
        Theme {
            name: $name,
            bg: hex($bg),
            panel: hex($panel),
            ink: hex($ink),
            dim: hex($dim),
            line: hex($line),
            accent: hex($accent),
            warn: hex($warn),
            caution: hex($caution),
            voices: [hex($v0), hex($v1), hex($v2), hex($v3)],
        }
    };
}

pub const THEMES: &[Theme] = &[
    theme!("Midnight", bg 0x16181e, panel 0x22252e, ink 0xd6dae4, dim 0x8a90a0, line 0x626876,
        accent 0xffd66e, warn 0xff4646, caution 0xff9628, voices 0xff7878, 0xffbe5a, 0x6ec8ff, 0x96e68c),
    theme!("Dracula", bg 0x282a36, panel 0x343746, ink 0xf8f8f2, dim 0x8b93c0, line 0x6272a4,
        accent 0xbd93f9, warn 0xff5555, caution 0xf1fa8c, voices 0xff79c6, 0xffb86c, 0x8be9fd, 0x50fa7b),
    theme!("Monokai", bg 0x272822, panel 0x3e3d32, ink 0xf8f8f2, dim 0x9a9580, line 0x75715e,
        accent 0xe6db74, warn 0xf92672, caution 0xe6db74, voices 0xae81ff, 0xfd971f, 0x66d9ef, 0xa6e22e),
    theme!("One Dark", bg 0x282c34, panel 0x21252b, ink 0xabb2bf, dim 0x7f848e, line 0x5c6370,
        accent 0xe5c07b, warn 0xe06c75, caution 0xe5c07b, voices 0xc678dd, 0xd19a66, 0x61afef, 0x98c379),
    theme!("Nord", bg 0x2e3440, panel 0x3b4252, ink 0xeceff4, dim 0x929db3, line 0x616e88,
        accent 0xebcb8b, warn 0xbf616a, caution 0xebcb8b, voices 0xb48ead, 0xd08770, 0x88c0d0, 0xa3be8c),
    theme!("Gruvbox", bg 0x282828, panel 0x3c3836, ink 0xebdbb2, dim 0xa89984, line 0x665c54,
        accent 0xfe8019, warn 0xfb4934, caution 0xfe8019, voices 0xd3869b, 0xfabd2f, 0x83a598, 0xb8bb26),
    theme!("Solarized Dark", bg 0x002b36, panel 0x073642, ink 0xeee8d5, dim 0x839496, line 0x657b83,
        accent 0xb58900, warn 0xdc322f, caution 0xb58900, voices 0xd33682, 0xcb4b16, 0x268bd2, 0x859900),
    theme!("Catppuccin", bg 0x1e1e2e, panel 0x313244, ink 0xcdd6f4, dim 0x9399b2, line 0x6c7086,
        accent 0xf9e2af, warn 0xf38ba8, caution 0xf9e2af, voices 0xcba6f7, 0xfab387, 0x89b4fa, 0xa6e3a1),
    theme!("Tokyo Night", bg 0x1a1b26, panel 0x24283b, ink 0xc0caf5, dim 0x7a82ad, line 0x545c7e,
        accent 0xe0af68, warn 0xf7768e, caution 0xe0af68, voices 0xbb9af7, 0xff9e64, 0x7aa2f7, 0x9ece6a),
    theme!("Solarized Light", bg 0xfdf6e3, panel 0xeee8d5, ink 0x073642, dim 0x657b83, line 0x93a1a1,
        accent 0xb58900, warn 0xdc322f, caution 0xb58900, voices 0xd33682, 0xcb4b16, 0x268bd2, 0x859900),
    theme!("GitHub Light", bg 0xffffff, panel 0xf6f8fa, ink 0x1f2328, dim 0x656d76, line 0x8c959f,
        accent 0x9a6700, warn 0xcf222e, caution 0x9a6700, voices 0x8250df, 0xbc4c00, 0x0969da, 0x1a7f37),
    theme!("Paper", bg 0xf4f1e8, panel 0xe4dfd0, ink 0x1a1a1a, dim 0x5a5a5a, line 0x6a6a6a,
        accent 0x8a5a00, warn 0xc00000, caution 0xa86400, voices 0xb0306a, 0xa65f00, 0x1f5fb0, 0x2f7a2f),
];

/// Index of the theme called `name` (case ignored), or 0.
pub fn theme_index(name: &str) -> usize {
    THEMES.iter().position(|t| t.name.eq_ignore_ascii_case(name)).unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn luma(c: Rgb) -> f32 {
        0.2126 * c.0 as f32 + 0.7152 * c.1 as f32 + 0.0722 * c.2 as f32
    }

    #[test]
    fn themes_have_readable_text() {
        for t in THEMES {
            let contrast = (luma(t.ink) - luma(t.bg)).abs();
            assert!(contrast > 120.0, "{}: ink on bg too weak ({contrast})", t.name);
            assert!((luma(t.line) - luma(t.bg)).abs() > 40.0, "{}: staff lines too faint", t.name);
        }
        assert_eq!(theme_index("nord"), 4);
        assert_eq!(theme_index("nope"), 0);
    }
}
