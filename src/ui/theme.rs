//! Identité visuelle de Gest MDP : couleurs, polices, espacements.
//!
//! Direction (version 1.2) : noir, violet et bleu. Fond noir pur, violet
//! pour l'action principale et la sélection, bleu pour les actions
//! secondaires (copier, afficher) ; rouge pour supprimer, ambre pour avertir.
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
    /// Violet : action principale, sélection, chiffres d'un mot de passe.
    pub accent: Color32,
    /// Texte posé sur l'accent (bouton principal).
    pub on_accent: Color32,
    /// Fond teinté de violet : élément sélectionné.
    pub accent_soft: Color32,
    /// Bleu : actions secondaires (copier, afficher), groupe sélectionné,
    /// liens, symboles d'un mot de passe, jauge « fort ».
    pub secondary: Color32,
    /// Ambre : avertissement, jauge « moyen ».
    pub warning: Color32,
    pub danger: Color32,
}

pub const DARK: Palette = Palette {
    base: Color32::from_rgb(0x00, 0x00, 0x00),
    sidebar: Color32::from_rgb(0x00, 0x00, 0x00),
    surface: Color32::from_rgb(0x12, 0x12, 0x14),
    hover: Color32::from_rgb(0x1E, 0x1E, 0x22),
    raised: Color32::from_rgb(0x18, 0x18, 0x1B),
    border: Color32::from_rgb(0x26, 0x26, 0x2B),
    text: Color32::from_rgb(0xED, 0xED, 0xEF),
    muted: Color32::from_rgb(0xA1, 0xA1, 0xAA),
    accent: Color32::from_rgb(0x9B, 0x7B, 0xF7),
    on_accent: Color32::from_rgb(0x14, 0x08, 0x2E),
    accent_soft: Color32::from_rgb(0x2A, 0x21, 0x42),
    secondary: Color32::from_rgb(0x60, 0xA5, 0xFA),
    warning: Color32::from_rgb(0xF2, 0xA9, 0x3B),
    danger: Color32::from_rgb(0xE5, 0x86, 0x76),
};

pub const LIGHT: Palette = Palette {
    base: Color32::from_rgb(0xF5, 0xF5, 0xF7),
    sidebar: Color32::from_rgb(0xED, 0xED, 0xF0),
    surface: Color32::from_rgb(0xFF, 0xFF, 0xFF),
    hover: Color32::from_rgb(0xE7, 0xE7, 0xEB),
    raised: Color32::from_rgb(0xFF, 0xFF, 0xFF),
    border: Color32::from_rgb(0xD4, 0xD4, 0xDA),
    text: Color32::from_rgb(0x18, 0x18, 0x1B),
    muted: Color32::from_rgb(0x52, 0x52, 0x5B),
    accent: Color32::from_rgb(0x6D, 0x4A, 0xD6),
    on_accent: Color32::from_rgb(0xFF, 0xFF, 0xFF),
    accent_soft: Color32::from_rgb(0xE6, 0xDF, 0xFB),
    secondary: Color32::from_rgb(0x1D, 0x5F, 0xC4),
    warning: Color32::from_rgb(0x9A, 0x5B, 0x00),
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
    // Chargeurs d'images d'egui_extras : nécessaires pour afficher les
    // icônes SVG (voir ui/icons.rs).
    egui_extras::install_image_loaders(ctx);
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
    v.hyperlink_color = p.secondary;
    v.warn_fg_color = p.warning;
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
                ("primaire", p.accent, 4.5),
                ("secondaire", p.secondary, 4.5),
                ("avertissement", p.warning, 4.5),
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
    fn dark_theme_is_black_violet_blue() {
        assert_eq!(DARK.base, Color32::from_rgb(0x00, 0x00, 0x00));
        assert_eq!(DARK.sidebar, Color32::from_rgb(0x00, 0x00, 0x00));
        assert_eq!(DARK.accent, Color32::from_rgb(0x9B, 0x7B, 0xF7));
        assert_eq!(DARK.secondary, Color32::from_rgb(0x60, 0xA5, 0xFA));
        assert_eq!(DARK.danger, Color32::from_rgb(0xE5, 0x86, 0x76));
    }

    #[test]
    fn contrast_formula_matches_reference_values() {
        assert!((contrast(Color32::BLACK, Color32::WHITE) - 21.0).abs() < 1e-9);
        assert!((contrast(Color32::WHITE, Color32::WHITE) - 1.0).abs() < 1e-9);
    }
}
