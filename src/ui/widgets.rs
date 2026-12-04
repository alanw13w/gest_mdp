//! Composants visuels réutilisés par les écrans : lignes de liste,
//! pastilles d'initiale, affichage coloré des mots de passe, boutons.
//!
//! Les parties « calcul » (classe d'un caractère, initiale, couleur de la
//! pastille) sont des fonctions pures testées en bas du fichier.

use eframe::egui::{
    self, Align, Align2, Color32, CornerRadius, CursorIcon, FontFamily, FontId, Label, Layout, Rect, Response,
    RichText, Sense, Stroke, StrokeKind, TextFormat, UiBuilder, text::LayoutJob, vec2,
};

use super::icons::Icon;
use super::theme::{self, Palette};

// ---------------------------------------------------------------------------
// Mot de passe coloré : lettres normales, chiffres en violet, symboles en
// bleu. On voit d'un coup d'œil « 0 » (chiffre) contre « O » (lettre).
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CharKind {
    Letter,
    Digit,
    Symbol,
}

pub fn char_kind(c: char) -> CharKind {
    if c.is_ascii_digit() {
        CharKind::Digit
    } else if c.is_alphabetic() {
        CharKind::Letter
    } else {
        CharKind::Symbol
    }
}

/// Texte d'un mot de passe prêt à afficher, coloré caractère par caractère.
pub fn password_job(password: &str, font: FontId, p: &Palette) -> LayoutJob {
    let mut job = LayoutJob::default();
    for c in password.chars() {
        let color = match char_kind(c) {
            CharKind::Letter => p.text,
            CharKind::Digit => p.accent,
            CharKind::Symbol => p.secondary,
        };
        let mut buf = [0u8; 4];
        job.append(c.encode_utf8(&mut buf), 0.0, TextFormat::simple(font.clone(), color));
    }
    job
}

/// Affiche un mot de passe : coloré s'il est révélé, sinon masqué par une
/// suite de points de longueur fixe (on ne trahit pas sa longueur).
pub fn password_value(ui: &mut egui::Ui, password: &str, revealed: bool) {
    let p = theme::palette(ui);
    let font = theme::password_style().resolve(ui.style());
    if revealed {
        ui.add(Label::new(password_job(password, font, p)).wrap());
    } else {
        ui.label(RichText::new(super::vault_view::MASK).font(font).color(p.muted));
    }
}

// ---------------------------------------------------------------------------
// Pastille d'initiale : repère visuel stable pour chaque entrée.
// ---------------------------------------------------------------------------

/// Teintes des pastilles (fond), une série par thème ; le texte est posé
/// dessus avec la couleur de texte normale (contraste vérifié par test).
const TILES_DARK: [Color32; 6] = [
    Color32::from_rgb(0x5A, 0x4A, 0x22),
    Color32::from_rgb(0x1F, 0x53, 0x57),
    Color32::from_rgb(0x3D, 0x56, 0x40),
    Color32::from_rgb(0x5C, 0x3B, 0x35),
    Color32::from_rgb(0x3A, 0x45, 0x60),
    Color32::from_rgb(0x4E, 0x3A, 0x55),
];
const TILES_LIGHT: [Color32; 6] = [
    Color32::from_rgb(0xF1, 0xE2, 0xBC),
    Color32::from_rgb(0xCD, 0xE7, 0xE8),
    Color32::from_rgb(0xD7, 0xE6, 0xCF),
    Color32::from_rgb(0xF2, 0xD5, 0xCD),
    Color32::from_rgb(0xD8, 0xDD, 0xEE),
    Color32::from_rgb(0xE6, 0xD6, 0xEC),
];

/// Lettre affichée dans la pastille : premier caractère alphanumérique du
/// titre, en majuscule ; « ? » pour une entrée sans titre.
pub fn initial(title: &str) -> char {
    title
        .chars()
        .find(|c| c.is_alphanumeric())
        .and_then(|c| c.to_uppercase().next())
        .unwrap_or('?')
}

/// Teinte de la pastille, toujours la même pour un même titre.
pub fn tile_index(title: &str) -> usize {
    let sum: u32 = title.to_lowercase().chars().map(|c| c as u32).fold(0u32, |a, c| a.wrapping_mul(31).wrapping_add(c));
    (sum % TILES_DARK.len() as u32) as usize
}

fn paint_tile(ui: &egui::Ui, rect: Rect, title: &str) {
    let p = theme::palette(ui);
    let tiles = if ui.visuals().dark_mode { &TILES_DARK } else { &TILES_LIGHT };
    ui.painter().rect_filled(rect, CornerRadius::same(8), tiles[tile_index(title)]);
    ui.painter().text(
        rect.center(),
        Align2::CENTER_CENTER,
        initial(title),
        FontId::new(rect.height() * 0.5, theme::bold_family()),
        p.text,
    );
}

/// Grande pastille (en-tête du détail).
pub fn tile(ui: &mut egui::Ui, title: &str, size: f32) {
    let (rect, _) = ui.allocate_exact_size(vec2(size, size), Sense::hover());
    paint_tile(ui, rect, title);
}

// ---------------------------------------------------------------------------
// Lignes de liste
// ---------------------------------------------------------------------------

/// Fond d'une ligne : violet léger si sélectionnée, teinte au survol.
fn paint_row(ui: &egui::Ui, rect: Rect, response: &Response, selected: bool) {
    let p = theme::palette(ui);
    let fill = if selected {
        p.accent_soft
    } else if response.hovered() {
        p.hover
    } else {
        Color32::TRANSPARENT
    };
    ui.painter().rect_filled(rect, CornerRadius::same(8), fill);
    if selected {
        // Petit trait violet à gauche : la sélection se voit même de loin.
        let bar = Rect::from_min_size(rect.left_top() + vec2(0.0, 8.0), vec2(3.0, rect.height() - 16.0));
        ui.painter().rect_filled(bar, CornerRadius::same(2), p.accent);
    }
    if response.has_focus() {
        ui.painter().rect_stroke(rect, CornerRadius::same(8), Stroke::new(1.5, p.accent), StrokeKind::Inside);
    }
}

/// Ligne d'entrée sur deux lignes : pastille, titre, puis utilisateur.
/// `trailing` : texte discret aligné à droite (le groupe, pendant une
/// recherche).
pub fn entry_row(ui: &mut egui::Ui, title: &str, subtitle: &str, trailing: Option<&str>, selected: bool) -> Response {
    let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), 52.0), Sense::click());
    paint_row(ui, rect, &response, selected);

    let tile = Rect::from_center_size(rect.left_center() + vec2(28.0, 0.0), vec2(34.0, 34.0));
    paint_tile(ui, tile, title);

    let p = theme::palette(ui);
    let mut right = rect.right() - 10.0;
    if let Some(text) = trailing {
        let galley = ui.painter().layout_no_wrap(text.to_owned(), FontId::proportional(13.0), p.muted);
        let width = galley.size().x.min(rect.width() * 0.35);
        let pos = egui::pos2(right - width, rect.center().y - galley.size().y / 2.0);
        ui.painter().with_clip_rect(Rect::from_min_size(pos, vec2(width, galley.size().y))).galley(pos, galley, p.muted);
        right -= width + 12.0;
    }
    let text_rect = Rect::from_min_max(egui::pos2(tile.right() + 12.0, rect.top() + 7.0), egui::pos2(right, rect.bottom() - 5.0));
    let mut child = ui.new_child(UiBuilder::new().max_rect(text_rect).layout(Layout::top_down(Align::Min)));
    child.spacing_mut().item_spacing.y = 1.0;
    let shown = if title.is_empty() { "(sans titre)" } else { title };
    child.add(Label::new(RichText::new(shown).color(p.text)).truncate().selectable(false));
    if !subtitle.is_empty() {
        child.add(Label::new(RichText::new(subtitle).color(p.muted).size(13.0)).truncate().selectable(false));
    }
    response.on_hover_cursor(CursorIcon::PointingHand)
}

/// Ligne de groupe dans la barre latérale.
pub struct GroupRow<'a> {
    pub name: &'a str,
    pub count: usize,
    pub depth: usize,
    pub selected: bool,
    /// Icône devant le nom (dossier, corbeille).
    pub icon: Icon,
    /// `Some(ouvert)` si le groupe a des sous-groupes (flèche cliquable).
    pub expanded: Option<bool>,
}

/// Réponses d'une ligne de groupe : la ligne elle-même, et un clic sur la
/// flèche (déplier / replier).
pub struct GroupRowResponse {
    pub row: Response,
    pub toggled: bool,
}

pub fn group_row(ui: &mut egui::Ui, g: GroupRow<'_>) -> GroupRowResponse {
    let (rect, row) = ui.allocate_exact_size(vec2(ui.available_width(), 32.0), Sense::click());
    paint_row(ui, rect, &row, g.selected);
    let p = theme::palette(ui);
    let painter = ui.painter();

    let indent = 10.0 + g.depth as f32 * 16.0;
    let arrow_rect = Rect::from_center_size(egui::pos2(rect.left() + indent + 7.0, rect.center().y), vec2(18.0, 24.0));
    let mut toggled = false;
    if let Some(open) = g.expanded {
        let arrow = ui.interact(arrow_rect, row.id.with("fleche"), Sense::click());
        toggled = arrow.clicked();
        let color = if arrow.hovered() { p.text } else { p.muted };
        // Triangle dessiné à la main : les polices chargées n'ont pas de
        // flèche (⏷ s'afficherait comme un carré vide).
        let c = arrow_rect.center();
        let points = if open {
            vec![c + vec2(-4.5, -2.5), c + vec2(4.5, -2.5), c + vec2(0.0, 3.5)]
        } else {
            vec![c + vec2(-2.5, -4.5), c + vec2(3.5, 0.0), c + vec2(-2.5, 4.5)]
        };
        painter.add(egui::Shape::convex_polygon(points, color, Stroke::NONE));
    }

    let mut x = arrow_rect.right() + 4.0;
    let icon_rect = Rect::from_min_size(egui::pos2(x, rect.center().y - ICON_SIZE / 2.0), vec2(ICON_SIZE, ICON_SIZE));
    icon_image(g.icon, p.muted).paint_at(ui, icon_rect);
    x += ICON_SIZE + 6.0;
    let name = if g.name.is_empty() { "(racine)" } else { g.name };
    let font = if g.selected { FontId::new(15.0, theme::bold_family()) } else { FontId::proportional(15.0) };
    let count_text = g.count.to_string();
    let count_width = 28.0;
    let name_galley = painter.layout(name.to_owned(), font, p.text, rect.right() - x - count_width - 8.0);
    painter.galley(egui::pos2(x, rect.center().y - name_galley.size().y / 2.0), name_galley, p.text);
    if g.count > 0 {
        painter.text(
            egui::pos2(rect.right() - 12.0, rect.center().y),
            Align2::RIGHT_CENTER,
            count_text,
            FontId::proportional(13.0),
            p.muted,
        );
    }
    GroupRowResponse { row: row.on_hover_cursor(CursorIcon::PointingHand), toggled }
}

/// Le logo de l'application (le même cadenas que l'icône de la fenêtre).
/// La texture est créée une seule fois puis gardée dans la mémoire d'egui.
pub fn app_logo(ui: &mut egui::Ui, size: f32) {
    let id = egui::Id::unique("logo_gest_mdp");
    let texture = ui.ctx().data_mut(|d| d.get_temp::<egui::TextureHandle>(id)).unwrap_or_else(|| {
        let icon = crate::icon::app_icon(128);
        let image = egui::ColorImage::from_rgba_unmultiplied([icon.width as usize, icon.height as usize], &icon.rgba);
        let texture = ui.ctx().load_texture("logo", image, egui::TextureOptions::LINEAR);
        ui.ctx().data_mut(|d| d.insert_temp(id, texture.clone()));
        texture
    });
    ui.add(egui::Image::new(&texture).fit_to_exact_size(vec2(size, size)));
}

// ---------------------------------------------------------------------------
// Icônes (SVG Lucide, voir ui/icons.rs)
// ---------------------------------------------------------------------------

/// Taille d'une icône, en points (proche de la hauteur du texte).
pub const ICON_SIZE: f32 = 16.0;

/// L'image d'une icône, teinte de `color`.
fn icon_image(icon: Icon, color: Color32) -> egui::Image<'static> {
    egui::Image::new(icon.source()).tint(color).fit_to_exact_size(vec2(ICON_SIZE, ICON_SIZE))
}

/// Icône seule, non cliquable (devant une valeur, dans une notification).
pub fn icon(ui: &mut egui::Ui, icon: Icon, color: Color32) -> Response {
    ui.add(icon_image(icon, color))
}

/// Le prochain widget ajouté est-il survolé ? (lu dans l'image précédente :
/// la couleur d'une icône doit être choisie avant de la dessiner).
fn next_is_hovered(ui: &egui::Ui) -> bool {
    let id = ui.next_auto_id();
    ui.ctx().read_response(id).is_some_and(|r| r.hovered())
}

/// Bouton-icône sans cadre : discret, bleu au survol. `tooltip` est le nom
/// de l'action (voir `icons::tooltip` pour y ajouter un raccourci).
pub fn icon_button(ui: &mut egui::Ui, icon: Icon, tooltip: &str) -> Response {
    let p = theme::palette(ui);
    let color = if next_is_hovered(ui) { p.secondary } else { p.muted };
    ui.add(egui::Button::image(icon_image(icon, color)).frame(false))
        .on_hover_text(tooltip)
        .on_hover_cursor(CursorIcon::PointingHand)
}

/// Bouton-icône de l'action principale (fond violet plein).
pub fn primary_icon_button(ui: &mut egui::Ui, icon: Icon, tooltip: &str) -> Response {
    let p = theme::palette(ui);
    ui.add(egui::Button::image(icon_image(icon, p.on_accent)).fill(p.accent).stroke(Stroke::NONE))
        .on_hover_text(tooltip)
        .on_hover_cursor(CursorIcon::PointingHand)
}

/// Bouton-icône d'une action destructrice (icône rouge, cadre discret). La
/// confirmation qui suit garde ses mots.
pub fn danger_icon_button(ui: &mut egui::Ui, icon: Icon, tooltip: &str) -> Response {
    let p = theme::palette(ui);
    ui.add(egui::Button::image(icon_image(icon, p.danger)).fill(Color32::TRANSPARENT).stroke(Stroke::new(1.0, p.border)))
        .on_hover_text(tooltip)
        .on_hover_cursor(CursorIcon::PointingHand)
}

/// Bouton œil : « Afficher … » quand c'est masqué, « Masquer … » sinon.
pub fn show_hide_button(ui: &mut egui::Ui, shown: bool, what: &str) -> Response {
    if shown {
        icon_button(ui, Icon::Hide, &format!("Masquer {what}"))
    } else {
        icon_button(ui, Icon::Show, &format!("Afficher {what}"))
    }
}

/// Icône d'un message d'erreur : la même que celle des notifications
/// d'erreur (une icône veut toujours dire la même chose).
pub const ERROR_LINE_ICON: Icon = Icon::Error;

/// Message d'erreur : icône d'erreur et texte, en rouge.
pub fn error_line(ui: &mut egui::Ui, text: &str) {
    let p = theme::palette(ui);
    ui.horizontal_wrapped(|ui| {
        icon(ui, ERROR_LINE_ICON, p.danger);
        ui.label(RichText::new(text).color(p.danger));
    });
}

/// Bouton-icône qui ouvre un menu (« ⋯ » d'un groupe, Options).
pub fn icon_menu(ui: &mut egui::Ui, icon: Icon, tooltip: &str, add_contents: impl FnOnce(&mut egui::Ui)) -> Response {
    let p = theme::palette(ui);
    let color = if next_is_hovered(ui) { p.secondary } else { p.muted };
    ui.menu_image_button(icon_image(icon, color), add_contents)
        .response
        .on_hover_text(tooltip)
        .on_hover_cursor(CursorIcon::PointingHand)
}

/// Bouton (ou ligne de menu) icône + mot. `color` colore les deux (rouge pour
/// « Supprimer le groupe… ») ; par défaut, icône discrète et texte normal.
pub fn menu_item(ui: &mut egui::Ui, icon: Icon, text: &str, color: Option<Color32>) -> Response {
    let p = theme::palette(ui);
    let text = match color {
        Some(c) => RichText::new(text).color(c),
        None => RichText::new(text),
    };
    ui.add(egui::Button::image_and_text(icon_image(icon, color.unwrap_or(p.muted)), text))
}

// ---------------------------------------------------------------------------
// Boutons
// ---------------------------------------------------------------------------

/// Bouton de l'action principale (violet plein).
pub fn primary_button(ui: &mut egui::Ui, text: &str) -> Response {
    let p = theme::palette(ui);
    ui.add(
        egui::Button::new(RichText::new(text).color(p.on_accent).family(theme::bold_family()))
            .fill(p.accent)
            .stroke(Stroke::NONE),
    )
}

/// Bouton qui CONFIRME une action destructrice (fond rouge plein).
pub fn danger_filled_button(ui: &mut egui::Ui, text: &str) -> Response {
    let p = theme::palette(ui);
    let fg = if ui.visuals().dark_mode { p.base } else { Color32::WHITE };
    ui.add(
        egui::Button::new(RichText::new(text).color(fg).family(theme::bold_family()))
            .fill(p.danger)
            .stroke(Stroke::NONE),
    )
}

/// Bouton d'une action destructrice (texte rouge, sans fond).
pub fn danger_button(ui: &mut egui::Ui, text: &str) -> Response {
    let p = theme::palette(ui);
    ui.add(egui::Button::new(RichText::new(text).color(p.danger)).fill(Color32::TRANSPARENT).stroke(Stroke::new(1.0, p.border)))
}


/// Jauge de robustesse : 4 segments, colorés selon l'appréciation, et le
/// libellé (« fort, ≈ 92 bits »).
pub fn strength_meter(ui: &mut egui::Ui, bits: f64) {
    let p = theme::palette(ui);
    let label = crate::generator::strength_label(bits);
    let (filled, color) = match label {
        "faible" => (1, p.danger),
        "moyen" => (2, p.warning),
        "fort" => (3, p.secondary),
        _ => (4, p.secondary),
    };
    ui.horizontal(|ui| {
        let (rect, _) = ui.allocate_exact_size(vec2(120.0, 6.0), Sense::hover());
        let gap = 4.0;
        let w = (rect.width() - 3.0 * gap) / 4.0;
        for i in 0..4 {
            let seg = Rect::from_min_size(rect.left_top() + vec2(i as f32 * (w + gap), 0.0), vec2(w, rect.height()));
            let fill = if bits > 0.0 && i < filled { color } else { p.border };
            ui.painter().rect_filled(seg, CornerRadius::same(3), fill);
        }
        let text = if bits > 0.0 { format!("{label}, ≈ {bits:.0} bits") } else { "vide".to_owned() };
        ui.label(RichText::new(text).size(13.0).color(p.muted));
    });
}

/// Petite action écrite, sans cadre (lien « Créer une nouvelle base ») : le texte
/// devient violet au survol.
pub fn text_action(ui: &mut egui::Ui, text: &str, tooltip: &str) -> Response {
    let p = theme::palette(ui);
    let id = ui.next_auto_id();
    let hovered = ui.ctx().read_response(id).is_some_and(|r| r.hovered());
    let color = if hovered { p.accent } else { p.muted };
    ui.add(egui::Button::new(RichText::new(text).size(13.5).color(color)).frame(false))
        .on_hover_text(tooltip)
        .on_hover_cursor(CursorIcon::PointingHand)
}

/// Petit libellé discret au-dessus d'une valeur.
pub fn field_label(ui: &mut egui::Ui, text: &str) {
    let p = theme::palette(ui);
    ui.label(RichText::new(text).size(13.0).color(p.muted));
}

/// Titre de section dans la barre latérale ou une liste.
pub fn section_title(ui: &mut egui::Ui, text: &str) {
    let p = theme::palette(ui);
    ui.label(RichText::new(text).family(FontFamily::Name("gras".into())).size(13.0).color(p.muted));
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Simule un clic de souris au centre du widget dessiné par `add`, sur
    /// plusieurs images d'egui, et dit si `clicked()` l'a vu.
    fn clicks(add: impl Fn(&mut egui::Ui) -> Response) -> bool {
        let ctx = egui::Context::default();
        theme::install(&ctx);
        let mut rect = Rect::NOTHING;
        let mut clicked = false;
        let frame = |events: Vec<egui::Event>, rect: &mut Rect, clicked: &mut bool| {
            let input = egui::RawInput { events, ..Default::default() };
            let mut output = ctx.run_ui(input, |ui| {
                let r = add(ui);
                *rect = r.rect;
                *clicked |= r.clicked();
            });
            output.textures_delta.clear();
        };
        frame(vec![], &mut rect, &mut clicked);
        frame(vec![], &mut rect, &mut clicked);
        let pos = rect.center();
        let button = |pressed| egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: Default::default(),
        };
        frame(vec![egui::Event::PointerMoved(pos)], &mut rect, &mut clicked);
        frame(vec![button(true)], &mut rect, &mut clicked);
        frame(vec![button(false)], &mut rect, &mut clicked);
        clicked
    }

    #[test]
    fn error_line_uses_the_error_toast_icon() {
        assert_eq!(ERROR_LINE_ICON, crate::ui::toast::ToastKind::Error.icon());
    }

    /// Un lecteur d'écran annonce le nom de l'action (le bouton n'a pas de mot).
    #[test]
    fn icon_buttons_have_an_accessible_name() {
        let ctx = egui::Context::default();
        theme::install(&ctx);
        ctx.enable_accesskit();
        let mut labels = vec![];
        for _ in 0..2 {
            let mut out = ctx.run_ui(Default::default(), |ui| {
                icon_button(ui, Icon::Lock, "Verrouiller (Ctrl+L)");
                primary_icon_button(ui, Icon::Plus, "Nouvelle entrée");
                danger_icon_button(ui, Icon::Trash, "Supprimer");
                icon_menu(ui, Icon::More, "Menu du groupe", |ui| { ui.label("x"); });
            });
            out.textures_delta.clear();
            if let Some(update) = out.platform_output.accesskit_update.take() {
                labels = update.nodes.iter().filter_map(|(_, n)| n.label().map(str::to_owned)).collect();
            }
        }
        for name in ["Verrouiller (Ctrl+L)", "Nouvelle entrée", "Supprimer", "Menu du groupe"] {
            assert!(labels.iter().any(|l| l == name), "{name} absent de {labels:?}");
        }
    }

    #[test]
    fn icon_buttons_can_be_clicked() {
        assert!(clicks(|ui| ui.button("Témoin")), "le témoin texte doit être cliquable");
        assert!(clicks(|ui| icon_button(ui, Icon::Lock, "Verrouiller")), "icon_button");
        assert!(clicks(|ui| primary_icon_button(ui, Icon::Plus, "Nouvelle entrée")), "primary_icon_button");
        assert!(clicks(|ui| danger_icon_button(ui, Icon::Trash, "Supprimer")), "danger_icon_button");
        assert!(clicks(|ui| icon_menu(ui, Icon::More, "Menu", |ui| { ui.label("x"); })), "icon_menu");
    }
    use crate::ui::theme::{DARK, LIGHT, contrast};

    #[test]
    fn characters_are_classified() {
        assert_eq!(char_kind('a'), CharKind::Letter);
        assert_eq!(char_kind('É'), CharKind::Letter);
        assert_eq!(char_kind('0'), CharKind::Digit);
        assert_eq!(char_kind('O'), CharKind::Letter, "la lettre O n'est pas le chiffre 0");
        assert_eq!(char_kind('#'), CharKind::Symbol);
        assert_eq!(char_kind(' '), CharKind::Symbol);
    }

    #[test]
    fn password_job_has_one_section_per_character_with_its_color() {
        let job = password_job("a1#", FontId::monospace(14.0), &DARK);
        assert_eq!(job.text, "a1#");
        let colors: Vec<Color32> = job.sections.iter().map(|s| s.format.color).collect();
        assert_eq!(colors, [DARK.text, DARK.accent, DARK.secondary]);
    }

    #[test]
    fn initials() {
        assert_eq!(initial("banque"), 'B');
        assert_eq!(initial("  @mail"), 'M');
        assert_eq!(initial("école"), 'É');
        assert_eq!(initial("2FA"), '2');
        assert_eq!(initial(""), '?');
        assert_eq!(initial("***"), '?');
    }

    #[test]
    fn tile_color_is_stable_and_in_range() {
        assert_eq!(tile_index("Banque"), tile_index("banque"), "insensible à la casse");
        assert_eq!(tile_index("Banque"), tile_index("Banque"));
        for title in ["", "a", "Exemple", "Wifi maison", "Très long titre d'entrée"] {
            assert!(tile_index(title) < TILES_DARK.len());
        }
        // Des titres différents n'ont pas tous la même teinte.
        let distinct: std::collections::HashSet<usize> =
            ["Banque", "Mail", "Wifi", "Forum", "Impôts", "Travail"].iter().map(|t| tile_index(t)).collect();
        assert!(distinct.len() >= 3);
    }

    #[test]
    fn tile_letters_are_readable() {
        for (tiles, p) in [(&TILES_DARK, &DARK), (&TILES_LIGHT, &LIGHT)] {
            for tile in tiles {
                let c = contrast(p.text, *tile);
                assert!(c >= 4.5, "pastille {tile:?} : contraste {c:.2}");
            }
        }
    }
}
