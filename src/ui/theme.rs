//! Identité visuelle de Gest MDP : couleurs, polices, espacements.
//!
//! Direction : « coffre-fort ». Ardoise bleu-vert et laiton, plutôt que le
//! bleu que reprennent presque tous les gestionnaires de mots de passe.
//! Police : Atkinson Hyperlegible, dessinée par le Braille Institute pour
//! qu'aucun caractère ne soit confondu avec un autre (0/O, 1/l/I) — utile
//! quand on lit des mots de passe, qui n'ont pas de sens.
//!
//! Tout est réuni ici : les écrans demandent leurs couleurs à `palette()`
//! au lieu d'écrire des couleurs en dur.

use std::sync::Arc;

use eframe::egui::{
    self, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Margin, Shadow, Stroke, TextStyle,
    Theme, Visuals,
};

/// Couleurs d'un thème (clair ou sombre).
#[derive(Debug, Clone, Copy)]
pub struct Palette {
    /// Fond de la zone principale.
    pub base: Color32,
    /// Fond de la barre latérale des groupes.
    pub sidebar: Color32,
    /// Champs de saisie, boutons, lignes.
    pub surface: Color32,
    /// Ligne survolée.
    pub hover: Color32,
    /// Fenêtres et menus, au-dessus du reste.
    pub raised: Color32,
    /// Bordures et séparateurs.
    pub border: Color32,
    pub text: Color32,
    /// Texte secondaire (libellés, chemins, dates).
    pub muted: Color32,
    /// Laiton : action principale, sélection, chiffres d'un mot de passe.
    pub accent: Color32,
    /// Texte posé sur l'accent (bouton principal).
    pub on_accent: Color32,
    /// Fond teinté de laiton : élément sélectionné.
    pub accent_soft: Color32,
    /// Bleu-vert : liens, symboles d'un mot de passe.
    pub cyan: Color32,
    pub danger: Color32,
}

pub const DARK: Palette = Palette {
    base: Color32::from_rgb(0x17, 0x24, 0x26),
    sidebar: Color32::from_rgb(0x13, 0x20, 0x22),
    surface: Color32::from_rgb(0x1F, 0x31, 0x34),
    hover: Color32::from_rgb(0x27, 0x3C, 0x3F),
    raised: Color32::from_rgb(0x21, 0x35, 0x38),
    border: Color32::from_rgb(0x31, 0x49, 0x4C),
    text: Color32::from_rgb(0xE6, 0xEE, 0xEC),
    muted: Color32::from_rgb(0x93, 0xA9, 0xA6),
    accent: Color32::from_rgb(0xD9, 0xAE, 0x52),
    on_accent: Color32::from_rgb(0x1B, 0x14, 0x06),
    accent_soft: Color32::from_rgb(0x47, 0x46, 0x31),
    cyan: Color32::from_rgb(0x6F, 0xC3, 0xC8),
    danger: Color32::from_rgb(0xE5, 0x86, 0x76),
};

pub const LIGHT: Palette = Palette {
    base: Color32::from_rgb(0xF3, 0xF6, 0xF5),
    sidebar: Color32::from_rgb(0xE8, 0xEE, 0xED),
    surface: Color32::from_rgb(0xFF, 0xFF, 0xFF),
    hover: Color32::from_rgb(0xE3, 0xEA, 0xE9),
    raised: Color32::from_rgb(0xFF, 0xFF, 0xFF),
    border: Color32::from_rgb(0xC6, 0xD3, 0xD1),
    text: Color32::from_rgb(0x13, 0x23, 0x25),
    muted: Color32::from_rgb(0x4F, 0x66, 0x64),
    accent: Color32::from_rgb(0x83, 0x5C, 0x0D),
    on_accent: Color32::from_rgb(0xFF, 0xFF, 0xFF),
    accent_soft: Color32::from_rgb(0xE6, 0xDD, 0xC6),
    cyan: Color32::from_rgb(0x1F, 0x6E, 0x74),
    danger: Color32::from_rgb(0xB2, 0x40, 0x2F),
};

/// Palette du thème affiché.
pub fn palette(ui: &egui::Ui) -> &'static Palette {
    if ui.visuals().dark_mode { &DARK } else { &LIGHT }
}

/// Styles de texte propres à l'application.
pub fn password_style() -> TextStyle {
    TextStyle::Name("mot_de_passe".into())
}
pub fn title_style() -> TextStyle {
    TextStyle::Name("titre".into())
}
/// Famille grasse (titres, noms).
pub fn bold_family() -> FontFamily {
    FontFamily::Name("gras".into())
}

/// À appeler une fois au démarrage.
pub fn install(ctx: &egui::Context) {
    install_fonts(ctx);
    for (theme, palette) in [(Theme::Dark, &DARK), (Theme::Light, &LIGHT)] {
        ctx.set_visuals_of(theme, visuals(theme, palette));
        ctx.style_mut_of(theme, |style| {
            style.text_styles = [
                (TextStyle::Small, FontId::new(12.5, FontFamily::Proportional)),
                (TextStyle::Body, FontId::new(15.0, FontFamily::Proportional)),
                (TextStyle::Button, FontId::new(15.0, FontFamily::Proportional)),
                (TextStyle::Monospace, FontId::new(14.5, FontFamily::Monospace)),
                (TextStyle::Heading, FontId::new(19.0, bold_family())),
                (title_style(), FontId::new(26.0, bold_family())),
                (password_style(), FontId::new(19.0, FontFamily::Monospace)),
            ]
            .into();
            let s = &mut style.spacing;
            s.item_spacing = egui::vec2(8.0, 7.0);
            s.button_padding = egui::vec2(12.0, 6.0);
            s.interact_size.y = 30.0;
            s.indent = 18.0;
            s.window_margin = Margin::same(18);
            s.menu_margin = Margin::same(6);
        });
    }
}

fn install_fonts(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();
    let mut add = |name: &str, bytes: &'static [u8]| {
        fonts.font_data.insert(name.to_owned(), Arc::new(FontData::from_static(bytes)));
    };
    add("atkinson", include_bytes!("../../assets/polices/AtkinsonHyperlegible-Regular.ttf"));
    add("atkinson_gras", include_bytes!("../../assets/polices/AtkinsonHyperlegible-Bold.ttf"));
    add("atkinson_mono", include_bytes!("../../assets/polices/AtkinsonHyperlegibleMono-Regular.ttf"));

    // Nos polices d'abord ; celles d'egui restent derrière pour les
    // symboles et emoji qu'Atkinson ne contient pas (🔒, 🗑…).
    let defaults = fonts.families.get(&FontFamily::Proportional).cloned().unwrap_or_default();
    let with = |first: &[&str]| first.iter().map(|s| (*s).to_owned()).chain(defaults.clone()).collect::<Vec<_>>();
    fonts.families.insert(FontFamily::Proportional, with(&["atkinson"]));
    fonts.families.insert(bold_family(), with(&["atkinson_gras", "atkinson"]));
    fonts.families.insert(FontFamily::Monospace, with(&["atkinson_mono"]));
    ctx.set_fonts(fonts);
}

fn visuals(theme: Theme, p: &Palette) -> Visuals {
    let mut v = match theme {
        Theme::Dark => Visuals::dark(),
        Theme::Light => Visuals::light(),
    };
    let radius = CornerRadius::same(6);

    v.panel_fill = p.base;
    v.window_fill = p.raised;
    v.window_stroke = Stroke::new(1.0, p.border);
    v.window_corner_radius = CornerRadius::same(12);
    v.menu_corner_radius = CornerRadius::same(8);
    let shadow = Color32::from_black_alpha(if theme == Theme::Dark { 110 } else { 40 });
    v.window_shadow = Shadow { offset: [0, 8], blur: 24, spread: 0, color: shadow };
    v.popup_shadow = Shadow { offset: [0, 4], blur: 12, spread: 0, color: shadow };

    v.extreme_bg_color = p.surface;
    v.text_edit_bg_color = Some(p.surface);
    v.faint_bg_color = p.hover;
    v.hyperlink_color = p.cyan;
    v.warn_fg_color = p.accent;
    v.error_fg_color = p.danger;
    v.selection.bg_fill = p.accent_soft;
    v.selection.stroke = Stroke::new(1.0, p.text);
    v.indent_has_left_vline = false;

    let w = &mut v.widgets;
    w.noninteractive.bg_fill = p.base;
    w.noninteractive.weak_bg_fill = p.base;
    w.noninteractive.bg_stroke = Stroke::new(1.0, p.border);
    w.noninteractive.fg_stroke = Stroke::new(1.0, p.text);
    w.noninteractive.corner_radius = radius;

    for (state, fill) in [
        (&mut w.inactive, p.surface),
        (&mut w.hovered, p.hover),
        (&mut w.active, p.border),
        (&mut w.open, p.hover),
    ] {
        state.bg_fill = fill;
        state.weak_bg_fill = fill;
        state.fg_stroke = Stroke::new(1.0, p.text);
        state.corner_radius = radius;
        state.expansion = 0.0;
    }
    // `bg_fill` sert aux cases à cocher, boutons radio et curseurs : la
    // couleur des bordures les rend visibles sur les surfaces comme sur les
    // menus (les boutons, eux, utilisent `weak_bg_fill`).
    w.inactive.bg_fill = p.border;
    w.hovered.bg_fill = p.border;
    w.inactive.bg_stroke = Stroke::new(1.0, p.border);
    w.hovered.bg_stroke = Stroke::new(1.0, p.muted);
    w.active.bg_stroke = Stroke::new(1.0, p.accent);
    w.open.bg_stroke = Stroke::new(1.0, p.border);
    v
}

// ---------------------------------------------------------------------------
// Contraste (WCAG 2) : vérifié par les tests pour les deux thèmes.
// ---------------------------------------------------------------------------

#[cfg(test)]
/// Luminance relative d'une couleur (formule WCAG).
fn luminance(c: Color32) -> f64 {
    let channel = |v: u8| {
        let s = v as f64 / 255.0;
        if s <= 0.03928 { s / 12.92 } else { ((s + 0.055) / 1.055).powf(2.4) }
    };
    0.2126 * channel(c.r()) + 0.7152 * channel(c.g()) + 0.0722 * channel(c.b())
}

#[cfg(test)]
/// Rapport de contraste entre deux couleurs, de 1 (aucun) à 21 (noir/blanc).
pub fn contrast(a: Color32, b: Color32) -> f64 {
    let (la, lb) = (luminance(a), luminance(b));
    (la.max(lb) + 0.05) / (la.min(lb) + 0.05)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Texte courant : au moins 4,5:1 (WCAG AA) sur tous les fonds où il
    /// apparaît.
    #[test]
    fn text_is_readable_on_every_background() {
        for (name, p) in [("sombre", DARK), ("clair", LIGHT)] {
            for (what, fg, min) in [
                ("texte", p.text, 7.0),
                ("texte discret", p.muted, 4.5),
                ("laiton", p.accent, 4.5),
                ("bleu-vert", p.cyan, 4.5),
                ("danger", p.danger, 4.5),
            ] {
                for (bg_name, bg) in
                    [("fond", p.base), ("latéral", p.sidebar), ("surface", p.surface), ("sélection", p.accent_soft)]
                {
                    // Le texte discret et les couleurs ne sont jamais posés sur
                    // la sélection ; seul le texte courant doit y être lisible.
                    if bg_name == "sélection" && what != "texte" {
                        continue;
                    }
                    let c = contrast(fg, bg);
                    assert!(c >= min, "thème {name} : {what} sur {bg_name} = {c:.2} (minimum {min})");
                }
            }
            let c = contrast(p.on_accent, p.accent);
            assert!(c >= 4.5, "thème {name} : texte du bouton principal = {c:.2}");
        }
    }

    #[test]
    fn contrast_formula_matches_reference_values() {
        assert!((contrast(Color32::BLACK, Color32::WHITE) - 21.0).abs() < 1e-9);
        assert!((contrast(Color32::WHITE, Color32::WHITE) - 1.0).abs() < 1e-9);
    }
}
