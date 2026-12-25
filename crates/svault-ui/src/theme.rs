//! Unified Theme Engine (`titanium`, `charcoal`, `holodeck-tactical`, `e-ink`, and live Omarchy `colors.toml`).
//!
//! Enforces Omarchy's "Code vs. Color" boundary:
//! - Declarative TOML <= 64 KiB ONLY (strictly ignores `.lua`, `.sh`, `.js`, `.css`, SVGs)
//! - Generates `/theme.css` strictly from parsed RGB structs (zero CSS injection)
//! - Automatic WCAG 4.5:1 text contrast repair for minimal/arbitrary Omarchy themes.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{bail, Result};
use ratatui::style::Color as TuiColor;
use serde::{Deserialize, Serialize};

const MAX_THEME_TOML_BYTES: u64 = 64 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Rgb(pub u8, pub u8, pub u8);

impl Rgb {
    pub fn to_hex(self) -> String {
        format!("#{:02x}{:02x}{:02x}", self.0, self.1, self.2)
    }

    pub fn to_tui(self) -> TuiColor {
        TuiColor::Rgb(self.0, self.1, self.2)
    }

    pub fn parse_hex(raw: &str) -> Option<Self> {
        let s = raw
            .trim()
            .trim_start_matches('#')
            .trim_start_matches("0x")
            .trim_start_matches("0X");
        if s.len() != 6 || !s.chars().all(|c| c.is_ascii_hexdigit()) {
            return None;
        }
        let r = u8::from_str_radix(&s[0..2], 16).ok()?;
        let g = u8::from_str_radix(&s[2..4], 16).ok()?;
        let b = u8::from_str_radix(&s[4..6], 16).ok()?;
        Some(Self(r, g, b))
    }

    pub fn mix(self, other: Self, pct: f64) -> Self {
        let t = pct.clamp(0.0, 1.0);
        let lerp = |a: u8, b: u8| ((a as f64) * (1.0 - t) + (b as f64) * t).round() as u8;
        Self(lerp(self.0, other.0), lerp(self.1, other.1), lerp(self.2, other.2))
    }

    pub fn luminance(self) -> f64 {
        let chan = |v: u8| {
            let c = v as f64 / 255.0;
            if c <= 0.03928 {
                c / 12.92
            } else {
                ((c + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * chan(self.0) + 0.7152 * chan(self.1) + 0.0722 * chan(self.2)
    }

    pub fn contrast_ratio(self, other: Self) -> f64 {
        let l1 = self.luminance();
        let l2 = other.luminance();
        let (hi, lo) = if l1 > l2 { (l1, l2) } else { (l2, l1) };
        (hi + 0.05) / (lo + 0.05)
    }
}

/// Ensure `fg` meets `min_ratio` WCAG contrast against `bg` by nudging toward white or black.
pub fn ensure_contrast(fg: Rgb, bg: Rgb, min_ratio: f64) -> Rgb {
    if fg.contrast_ratio(bg) >= min_ratio {
        return fg;
    }
    let white = Rgb(255, 255, 255);
    let black = Rgb(0, 0, 0);
    let pole = if white.contrast_ratio(bg) >= black.contrast_ratio(bg) {
        white
    } else {
        black
    };
    let mut lo = 0.0;
    let mut hi = 1.0;
    for _ in 0..14 {
        let mid = (lo + hi) / 2.0;
        if fg.mix(pole, mid).contrast_ratio(bg) >= min_ratio {
            hi = mid;
        } else {
            lo = mid;
        }
    }
    fg.mix(pole, hi)
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ResolvedTheme {
    pub slug: String,
    pub name: String,
    pub source: String, // builtin | omarchy-current | omarchy-installed | svault-custom
    pub is_light: bool,
    pub canvas: Rgb,
    pub surface: Rgb,
    pub well: Rgb,
    pub hover: Rgb,
    pub rail: Rgb,
    pub rail_hover: Rgb,
    pub rail_border: Rgb,
    pub rail_ink: Rgb,
    pub rail_ink_dim: Rgb,
    pub code: Rgb,
    pub code_ink: Rgb,
    pub border: Rgb,
    pub border_strong: Rgb,
    pub ink_1: Rgb,
    pub ink_2: Rgb,
    pub ink_3: Rgb,
    pub signal: Rgb,
    pub on_signal: Rgb,
    pub focus: Rgb,
    pub ok_fg: Rgb,
    pub warn_fg: Rgb,
    pub crit_fg: Rgb,
    pub info_fg: Rgb,
    pub cat_1: Rgb,
    pub cat_2: Rgb,
    pub cat_3: Rgb,
}

impl ResolvedTheme {
    /// Emit `/theme.css` strictly from validated RGB values (zero injection possible).
    pub fn to_css(&self) -> String {
        let mode = if self.is_light { "light" } else { "dark" };
        let sig_soft = format!("rgba({},{},{},0.14)", self.signal.0, self.signal.1, self.signal.2);
        let sig_bdr = format!("rgba({},{},{},0.42)", self.signal.0, self.signal.1, self.signal.2);
        let ok_bg = format!("rgba({},{},{},0.15)", self.ok_fg.0, self.ok_fg.1, self.ok_fg.2);
        let warn_bg = format!("rgba({},{},{},0.15)", self.warn_fg.0, self.warn_fg.1, self.warn_fg.2);
        let crit_bg = format!("rgba({},{},{},0.16)", self.crit_fg.0, self.crit_fg.1, self.crit_fg.2);
        format!(
            ":root {{\n\
             color-scheme: {mode};\n\
             --sv-canvas: {};\n\
             --sv-surface: {};\n\
             --sv-well: {};\n\
             --sv-hover: {};\n\
             --sv-rail: {};\n\
             --sv-rail-hover: {};\n\
             --sv-rail-border: {};\n\
             --sv-rail-ink: {};\n\
             --sv-rail-ink-dim: {};\n\
             --sv-code: {};\n\
             --sv-code-ink: {};\n\
             --sv-border: {};\n\
             --sv-border-strong: {};\n\
             --sv-ink-1: {};\n\
             --sv-ink-2: {};\n\
             --sv-ink-3: {};\n\
             --sv-signal: {};\n\
             --sv-signal-soft: {sig_soft};\n\
             --sv-signal-border: {sig_bdr};\n\
             --sv-on-signal: {};\n\
             --sv-focus: {};\n\
             --sv-ok-fg: {};\n\
             --sv-ok-bg: {ok_bg};\n\
             --sv-warn-fg: {};\n\
             --sv-warn-bg: {warn_bg};\n\
             --sv-crit-fg: {};\n\
             --sv-crit-bg: {crit_bg};\n\
             --sv-info-fg: {};\n\
             --sv-cat-1: {};\n\
             --sv-cat-2: {};\n\
             --sv-cat-3: {};\n\
             }}\n",
            self.canvas.to_hex(),
            self.surface.to_hex(),
            self.well.to_hex(),
            self.hover.to_hex(),
            self.rail.to_hex(),
            self.rail_hover.to_hex(),
            self.rail_border.to_hex(),
            self.rail_ink.to_hex(),
            self.rail_ink_dim.to_hex(),
            self.code.to_hex(),
            self.code_ink.to_hex(),
            self.border.to_hex(),
            self.border_strong.to_hex(),
            self.ink_1.to_hex(),
            self.ink_2.to_hex(),
            self.ink_3.to_hex(),
            self.signal.to_hex(),
            self.on_signal.to_hex(),
            self.focus.to_hex(),
            self.ok_fg.to_hex(),
            self.warn_fg.to_hex(),
            self.crit_fg.to_hex(),
            self.info_fg.to_hex(),
            self.cat_1.to_hex(),
            self.cat_2.to_hex(),
            self.cat_3.to_hex(),
        )
    }

    /// Audit WCAG contrast ratios for `svault theme check`.
    pub fn contrast_report(&self) -> Vec<(String, f64, bool)> {
        vec![
            ("ink_1 / surface".into(), self.ink_1.contrast_ratio(self.surface), self.ink_1.contrast_ratio(self.surface) >= 4.5),
            ("ink_2 / surface".into(), self.ink_2.contrast_ratio(self.surface), self.ink_2.contrast_ratio(self.surface) >= 4.5),
            ("ink_3 / surface".into(), self.ink_3.contrast_ratio(self.surface), self.ink_3.contrast_ratio(self.surface) >= 4.5),
            ("rail_ink / rail".into(), self.rail_ink.contrast_ratio(self.rail), self.rail_ink.contrast_ratio(self.rail) >= 4.5),
            ("on_signal / signal".into(), self.on_signal.contrast_ratio(self.signal), self.on_signal.contrast_ratio(self.signal) >= 4.5),
            ("focus / surface".into(), self.focus.contrast_ratio(self.surface), self.focus.contrast_ratio(self.surface) >= 3.0),
        ]
    }
}

pub fn builtin_themes() -> Vec<ResolvedTheme> {
    vec![
        // Exact ClusterNAS / Periodic Titanium machined light palette
        ResolvedTheme {
            slug: "titanium".into(),
            name: "ClusterNAS Titanium".into(),
            source: "builtin".into(),
            is_light: true,
            canvas: Rgb(0xdc, 0xde, 0xd8),
            surface: Rgb(0xf2, 0xf2, 0xee),
            well: Rgb(0xe5, 0xe6, 0xe0),
            hover: Rgb(0xd8, 0xda, 0xd2),
            rail: Rgb(0x26, 0x28, 0x2b),
            rail_hover: Rgb(0x31, 0x34, 0x38),
            rail_border: Rgb(0x38, 0x3b, 0x40),
            rail_ink: Rgb(0xe4, 0xe5, 0xe0),
            rail_ink_dim: Rgb(0x9c, 0xa0, 0xa7),
            code: Rgb(0x22, 0x24, 0x27),
            code_ink: Rgb(0xe8, 0xe9, 0xe4),
            border: Rgb(0xc5, 0xc7, 0xbe),
            border_strong: Rgb(0xa7, 0xaa, 0xa0),
            ink_1: Rgb(0x18, 0x1a, 0x1d),
            ink_2: Rgb(0x46, 0x4a, 0x50),
            ink_3: ensure_contrast(Rgb(0x6c, 0x71, 0x78), Rgb(0xf2, 0xf2, 0xee), 4.5),
            signal: Rgb(0xcc, 0x41, 0x20),
            on_signal: Rgb(0xff, 0xff, 0xff),
            focus: Rgb(0xcc, 0x41, 0x20),
            ok_fg: Rgb(0x18, 0x6a, 0x40),
            warn_fg: Rgb(0x8f, 0x54, 0x0a),
            crit_fg: Rgb(0xb4, 0x23, 0x2d),
            info_fg: Rgb(0x1d, 0x5f, 0x99),
            cat_1: Rgb(0x1d, 0x5f, 0x99),
            cat_2: Rgb(0x7c, 0x3a, 0xed),
            cat_3: Rgb(0x0d, 0x7a, 0x74),
        },
        // Exact ClusterNAS / Periodic Charcoal machined dark palette
        ResolvedTheme {
            slug: "charcoal".into(),
            name: "ClusterNAS Charcoal".into(),
            source: "builtin".into(),
            is_light: false,
            canvas: Rgb(0x20, 0x22, 0x24),
            surface: Rgb(0x2a, 0x2c, 0x2f),
            well: Rgb(0x23, 0x25, 0x28),
            hover: Rgb(0x33, 0x36, 0x3a),
            rail: Rgb(0x18, 0x19, 0x1b),
            rail_hover: Rgb(0x25, 0x27, 0x2a),
            rail_border: Rgb(0x31, 0x34, 0x38),
            rail_ink: Rgb(0xec, 0xec, 0xe9),
            rail_ink_dim: Rgb(0x9c, 0xa0, 0xa7),
            code: Rgb(0x18, 0x1a, 0x1c),
            code_ink: Rgb(0xe8, 0xe9, 0xe4),
            border: Rgb(0x3b, 0x3e, 0x43),
            border_strong: Rgb(0x50, 0x54, 0x5b),
            ink_1: Rgb(0xec, 0xec, 0xe9),
            ink_2: Rgb(0xb4, 0xb8, 0xbe),
            ink_3: ensure_contrast(Rgb(0x83, 0x88, 0x90), Rgb(0x2a, 0x2c, 0x2f), 4.5),
            signal: Rgb(0xe2, 0x56, 0x34),
            on_signal: ensure_contrast(Rgb(0x11, 0x11, 0x11), Rgb(0xe2, 0x56, 0x34), 4.5),
            focus: Rgb(0xe2, 0x56, 0x34),
            ok_fg: Rgb(0x54, 0xc4, 0x89),
            warn_fg: Rgb(0xe7, 0xac, 0x4c),
            crit_fg: Rgb(0xf0, 0x71, 0x79),
            info_fg: Rgb(0x60, 0xa5, 0xfa),
            cat_1: Rgb(0x60, 0xa5, 0xfa),
            cat_2: Rgb(0xc0, 0x84, 0xfc),
            cat_3: Rgb(0x2d, 0xd4, 0xbf),
        },
        // Holodeck Tactical HUD dark globe palette
        ResolvedTheme {
            slug: "holodeck-tactical".into(),
            name: "Holodeck Tactical".into(),
            source: "builtin".into(),
            is_light: false,
            canvas: Rgb(0x02, 0x06, 0x11),
            surface: Rgb(0x05, 0x0b, 0x16),
            well: Rgb(0x07, 0x13, 0x26),
            hover: Rgb(0x0c, 0x1a, 0x30),
            rail: Rgb(0x04, 0x09, 0x13),
            rail_hover: Rgb(0x0c, 0x1a, 0x30),
            rail_border: Rgb(0x1f, 0x26, 0x33),
            rail_ink: Rgb(0xee, 0xf4, 0xff),
            rail_ink_dim: Rgb(0x94, 0x9c, 0xa8),
            code: Rgb(0x04, 0x09, 0x13),
            code_ink: Rgb(0xee, 0xf4, 0xff),
            border: Rgb(0x1f, 0x26, 0x33),
            border_strong: Rgb(0x1c, 0x5b, 0x7c),
            ink_1: Rgb(0xee, 0xf4, 0xff),
            ink_2: Rgb(0x94, 0x9c, 0xa8),
            ink_3: ensure_contrast(Rgb(0x7c, 0x87, 0x98), Rgb(0x05, 0x0b, 0x16), 4.5),
            signal: Rgb(0x38, 0xbd, 0xf8),
            on_signal: Rgb(0x02, 0x06, 0x11),
            focus: Rgb(0x38, 0xbd, 0xf8),
            ok_fg: Rgb(0x10, 0xb9, 0x81),
            warn_fg: Rgb(0xf5, 0x9e, 0x0b),
            crit_fg: Rgb(0xef, 0x44, 0x44),
            info_fg: Rgb(0x38, 0xbd, 0xf8),
            cat_1: Rgb(0x38, 0xbd, 0xf8),
            cat_2: Rgb(0xa7, 0x8b, 0xfa),
            cat_3: Rgb(0x34, 0xd3, 0x99),
        },
        // High-contrast monochrome E-Ink & Print palette
        ResolvedTheme {
            slug: "e-ink".into(),
            name: "E-Ink / Print".into(),
            source: "builtin".into(),
            is_light: true,
            canvas: Rgb(0xff, 0xff, 0xff),
            surface: Rgb(0xff, 0xff, 0xff),
            well: Rgb(0xf2, 0xf2, 0xf2),
            hover: Rgb(0xe6, 0xe6, 0xe6),
            rail: Rgb(0xf2, 0xf2, 0xf2),
            rail_hover: Rgb(0xe0, 0xe0, 0xe0),
            rail_border: Rgb(0x00, 0x00, 0x00),
            rail_ink: Rgb(0x00, 0x00, 0x00),
            rail_ink_dim: Rgb(0x33, 0x33, 0x33),
            code: Rgb(0xf5, 0xf5, 0xf5),
            code_ink: Rgb(0x00, 0x00, 0x00),
            border: Rgb(0x76, 0x76, 0x76),
            border_strong: Rgb(0x00, 0x00, 0x00),
            ink_1: Rgb(0x00, 0x00, 0x00),
            ink_2: Rgb(0x22, 0x22, 0x22),
            ink_3: Rgb(0x44, 0x44, 0x44),
            signal: Rgb(0x00, 0x00, 0x00),
            on_signal: Rgb(0xff, 0xff, 0xff),
            focus: Rgb(0x00, 0x00, 0x00),
            ok_fg: Rgb(0x00, 0x00, 0x00),
            warn_fg: Rgb(0x00, 0x00, 0x00),
            crit_fg: Rgb(0x00, 0x00, 0x00),
            info_fg: Rgb(0x00, 0x00, 0x00),
            cat_1: Rgb(0x11, 0x11, 0x11),
            cat_2: Rgb(0x33, 0x33, 0x33),
            cat_3: Rgb(0x55, 0x55, 0x55),
        },
    ]
}

/// Parse an Omarchy `colors.toml` (declarative Code-vs-Color ONLY, <= 64 KiB) with WCAG auto-repair.
pub fn parse_omarchy_colors_toml(slug: &str, name: &str, source: &str, raw: &str) -> Result<ResolvedTheme> {
    if raw.len() as u64 > MAX_THEME_TOML_BYTES {
        bail!("theme TOML exceeds 64 KiB safety cap");
    }
    let table: toml::Table = toml::from_str(raw)?;
    let get = |keys: &[&str]| -> Option<Rgb> {
        for k in keys {
            if let Some(v) = table.get(*k).and_then(|x| x.as_str()) {
                if let Some(rgb) = Rgb::parse_hex(v) {
                    return Some(rgb);
                }
            }
        }
        None
    };

    let bg = get(&["background", "color0"]).unwrap_or(Rgb(0x20, 0x22, 0x24));
    let is_light = table
        .get("mode")
        .and_then(|v| v.as_str())
        .map(|m| m.eq_ignore_ascii_case("light"))
        .unwrap_or_else(|| bg.luminance() > 0.179);

    let default_fg = if is_light { Rgb(0x18, 0x1a, 0x1d) } else { Rgb(0xec, 0xec, 0xe9) };
    let fg = ensure_contrast(get(&["foreground", "color7"]).unwrap_or(default_fg), bg, 4.5);
    let surface = bg.mix(fg, 0.04);
    let well = bg.mix(fg, 0.07);
    let hover = bg.mix(fg, 0.10);
    let border = bg.mix(fg, 0.18);
    let border_strong = bg.mix(fg, 0.32);

    let rail = if is_light { bg.mix(fg, 0.08) } else { bg.mix(Rgb(0, 0, 0), 0.25) };
    let rail_ink = ensure_contrast(fg, rail, 4.5);
    let rail_ink_dim = ensure_contrast(fg.mix(rail, 0.30), rail, 4.5);

    let ink_1 = ensure_contrast(fg, surface, 4.5);
    let ink_2 = ensure_contrast(fg.mix(bg, 0.22), surface, 4.5);
    let muted_raw = get(&["muted", "color8"]).unwrap_or_else(|| fg.mix(bg, 0.42));
    let ink_3 = ensure_contrast(muted_raw, surface, 4.5);

    let accent_raw = get(&["accent", "blue", "color4"]).unwrap_or(ink_1);
    let on_signal = if Rgb(0xff, 0xff, 0xff).contrast_ratio(accent_raw) >= 4.5 {
        Rgb(0xff, 0xff, 0xff)
    } else if Rgb(0x11, 0x11, 0x11).contrast_ratio(accent_raw) >= 4.5 {
        Rgb(0x11, 0x11, 0x11)
    } else {
        ensure_contrast(bg, accent_raw, 4.5)
    };
    let focus = ensure_contrast(accent_raw, surface, 3.0);

    let ok_fg = ensure_contrast(get(&["green", "color2"]).unwrap_or(Rgb(0x54, 0xc4, 0x89)), surface, 4.5);
    let warn_fg = ensure_contrast(get(&["yellow", "color3"]).unwrap_or(Rgb(0xe7, 0xac, 0x4c)), surface, 4.5);
    let crit_fg = ensure_contrast(get(&["red", "color1"]).unwrap_or(Rgb(0xf0, 0x71, 0x79)), surface, 4.5);
    let info_fg = ensure_contrast(get(&["blue", "color4"]).unwrap_or(accent_raw), surface, 4.5);
    let cat_2 = ensure_contrast(get(&["magenta", "color5"]).unwrap_or(Rgb(0xc0, 0x84, 0xfc)), surface, 3.0);
    let cat_3 = ensure_contrast(get(&["cyan", "color6"]).unwrap_or(Rgb(0x2d, 0xd4, 0xbf)), surface, 3.0);

    Ok(ResolvedTheme {
        slug: slug.to_string(),
        name: name.to_string(),
        source: source.to_string(),
        is_light,
        canvas: bg,
        surface,
        well,
        hover,
        rail,
        rail_hover: rail.mix(rail_ink, 0.08),
        rail_border: rail.mix(rail_ink, 0.18),
        rail_ink,
        rail_ink_dim,
        code: rail,
        code_ink: rail_ink,
        border,
        border_strong,
        ink_1,
        ink_2,
        ink_3,
        signal: accent_raw,
        on_signal,
        focus,
        ok_fg,
        warn_fg,
        crit_fg,
        info_fg,
        cat_1: info_fg,
        cat_2,
        cat_3,
    })
}

fn read_safe_toml(path: &Path) -> Option<String> {
    let meta = fs::metadata(path).ok()?;
    if !meta.is_file() || meta.len() > MAX_THEME_TOML_BYTES {
        return None;
    }
    fs::read_to_string(path).ok()
}

/// Discover all available themes: built-ins + live Omarchy current theme + installed Omarchy themes
/// + user declarative `~/.config/svault/themes/*.toml` plugins.
pub fn discover_all_themes() -> Vec<ResolvedTheme> {
    let mut map: BTreeMap<String, ResolvedTheme> = BTreeMap::new();
    for t in builtin_themes() {
        map.insert(t.slug.clone(), t);
    }

    let home = std::env::var("HOME").ok().map(PathBuf::from);
    if let Some(ref h) = home {
        // 1. Live Omarchy current theme (~/.local/state/omarchy/current/theme/ first, then ~/.config/omarchy/current/theme/)
        for cand in [
            h.join(".local/state/omarchy/current/theme/colors.toml"),
            h.join(".config/omarchy/current/theme/colors.toml"),
        ] {
            if let Some(raw) = read_safe_toml(&cand) {
                if let Ok(t) = parse_omarchy_colors_toml("omarchy", "Omarchy (Live System)", "omarchy-current", &raw) {
                    map.insert(t.slug.clone(), t);
                    break;
                }
            }
        }

        // 2. Installed Omarchy themes
        let mut theme_roots = vec![
            PathBuf::from("/usr/share/omarchy/themes"),
            h.join(".local/share/omarchy/themes"),
            h.join(".config/omarchy/themes"),
        ];
        if let Ok(p) = std::env::var("OMARCHY_PATH") {
            theme_roots.insert(0, PathBuf::from(p).join("themes"));
        }
        for root in theme_roots {
            if let Ok(entries) = fs::read_dir(&root) {
                for entry in entries.flatten() {
                    let dir = entry.path();
                    if dir.is_dir() {
                        let cfile = dir.join("colors.toml");
                        if let Some(raw) = read_safe_toml(&cfile) {
                            let dirname = entry.file_name().to_string_lossy().to_string();
                            let slug = format!("omarchy-{dirname}");
                            if let Ok(t) = parse_omarchy_colors_toml(
                                &slug,
                                &format!("Omarchy · {dirname}"),
                                "omarchy-installed",
                                &raw,
                            ) {
                                map.insert(t.slug.clone(), t);
                            }
                        }
                    }
                }
            }
        }

        // 3. Declarative SVault custom themes (~/.config/svault/themes/*.toml)
        let custom_dir = h.join(".config/svault/themes");
        if let Ok(entries) = fs::read_dir(&custom_dir) {
            for entry in entries.flatten() {
                let p = entry.path();
                if p.extension().and_then(|e| e.to_str()) == Some("toml") {
                    if let Some(raw) = read_safe_toml(&p) {
                        let stem = p.file_stem().and_then(|s| s.to_str()).unwrap_or("custom");
                        if let Ok(t) = parse_omarchy_colors_toml(stem, stem, "svault-custom", &raw) {
                            map.insert(t.slug.clone(), t);
                        }
                    }
                }
            }
        }
    }

    map.into_values().collect()
}

pub fn resolve_theme(slug: &str) -> ResolvedTheme {
    let all = discover_all_themes();
    all.into_iter()
        .find(|t| t.slug == slug)
        .unwrap_or_else(|| builtin_themes().into_iter().next().unwrap())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn omarchy_minimal_background_only_repairs_contrast() {
        let t = parse_omarchy_colors_toml("test", "Minimal", "omarchy-current", "background = \"#111827\"\n").unwrap();
        for (pair, ratio, pass) in t.contrast_report() {
            assert!(pass, "contrast failed for {pair}: {ratio:.2}");
        }
    }

    #[test]
    fn builtins_pass_contrast_audit() {
        for t in builtin_themes() {
            for (pair, ratio, pass) in t.contrast_report() {
                assert!(pass, "builtin {} failed {pair}: {ratio:.2}", t.slug);
            }
        }
    }
}
