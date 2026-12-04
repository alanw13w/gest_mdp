//! Écran de déverrouillage : choisir un fichier .kdbx et saisir le mot de passe maître,
//! ou créer une nouvelle base.
//!
//! La logique (validation, construction de l'action) est dans `UnlockForm`, sans
//! aucune dépendance à egui : elle est testée en bas de ce fichier. La fonction
//! `show` ne fait que dessiner et appeler cette logique.

use std::ffi::OsString;
use std::path::{Path, PathBuf};

use zeroize::Zeroizing;

use crate::recent::{RecentFiles, same_path};

/// Ouvrir une base existante ou en créer une nouvelle.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    #[default]
    Open,
    Create,
}

#[derive(Default)]
pub struct UnlockForm {
    pub mode: Mode,
    pub path: Option<PathBuf>,
    pub password: Zeroizing<String>,
    /// Confirmation du mot de passe (mode création uniquement).
    pub confirm: Zeroizing<String>,
    pub show_password: bool,
    /// Message d'erreur affiché sous le formulaire.
    pub error: Option<String>,
    /// Donner le focus au champ mot de passe à la prochaine image.
    focus_password: bool,
}

/// Pas de `#[derive(Debug)]` : l'afficher révélerait le mot de passe.
pub enum UnlockAction {
    Open { path: PathBuf, password: Zeroizing<String> },
    Create { path: PathBuf, password: Zeroizing<String> },
    /// Retirer une base de la liste des bases récentes.
    Forget(PathBuf),
}

impl UnlockForm {
    /// Formulaire d'ouverture avec `path` déjà choisi (typiquement la
    /// dernière base utilisée) : il ne reste qu'à taper le mot de passe.
    pub fn preselected(path: Option<&Path>) -> Self {
        let mut form = Self::default();
        if let Some(path) = path {
            form.set_path(path.to_owned());
        }
        form
    }

    /// Change de mode en repartant d'un formulaire vierge.
    pub fn set_mode(&mut self, mode: Mode) {
        if self.mode != mode {
            *self = Self { mode, ..Default::default() };
        }
    }

    /// Mémorise le fichier choisi et place le curseur dans le mot de passe.
    pub fn set_path(&mut self, path: PathBuf) {
        self.path = Some(match self.mode {
            Mode::Open => path,
            Mode::Create => ensure_kdbx_extension(path),
        });
        self.error = None;
        self.focus_password = true;
    }

    /// Valide le formulaire et construit l'action à exécuter.
    ///
    /// En cas de succès, les mots de passe sont *déplacés* dans l'action :
    /// les champs du formulaire se retrouvent vides.
    pub fn submit(&mut self) -> Result<UnlockAction, String> {
        let path = self.path.clone().ok_or("Choisissez d'abord un fichier.")?;

        if self.mode == Mode::Create {
            validate_new_password(&self.password, &self.confirm)?;
        }

        let password = std::mem::take(&mut self.password);
        self.confirm = Zeroizing::default();
        self.error = None;

        Ok(match self.mode {
            Mode::Open => UnlockAction::Open { path, password },
            Mode::Create => UnlockAction::Create { path, password },
        })
    }

    /// Affiche une erreur après une tentative ratée et vide les mots de passe.
    pub fn fail(&mut self, message: String) {
        self.error = Some(message);
        self.password = Zeroizing::default();
        self.confirm = Zeroizing::default();
        self.focus_password = true;
    }
}

/// Règles du mot de passe maître d'une nouvelle base.
pub fn validate_new_password(password: &str, confirm: &str) -> Result<(), String> {
    if password.is_empty() {
        return Err("Le mot de passe maître ne peut pas être vide.".into());
    }
    if password != confirm {
        return Err("Les deux mots de passe ne correspondent pas.".into());
    }
    Ok(())
}

/// Ajoute `.kdbx` si le nom choisi n'a pas déjà cette extension.
/// `Perso` -> `Perso.kdbx` ; `Perso.KDBX` reste tel quel.
pub fn ensure_kdbx_extension(path: PathBuf) -> PathBuf {
    let has_ext = path
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("kdbx"));
    if has_ext {
        path
    } else {
        let mut s = OsString::from(path);
        s.push(".kdbx");
        PathBuf::from(s)
    }
}

// ---------------------------------------------------------------------------
// Dessin (egui)
// ---------------------------------------------------------------------------

use eframe::egui::{self, RichText};

use super::{theme, widgets};

/// Largeur de la carte centrale.
const CARD_WIDTH: f32 = 440.0;

/// `busy` : texte affiché pendant qu'une ouverture / création tourne en
/// arrière-plan (« Ouverture… ») ; le formulaire est alors désactivé.
pub fn show(ui: &mut egui::Ui, form: &mut UnlockForm, recent: &RecentFiles, busy: Option<&str>) -> Option<UnlockAction> {
    let mut submitted = false;
    let mut forget = None;
    let p = theme::palette(ui);

    ui.add_enabled_ui(busy.is_none(), |ui| {
        egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            ui.vertical_centered(|ui| {
                ui.add_space((ui.available_height() * 0.08).clamp(24.0, 80.0));
                widgets::app_logo(ui, 64.0);
                ui.add_space(8.0);
                ui.label(RichText::new("Gest MDP").text_style(theme::title_style()));
                let subtitle = match form.mode {
                    Mode::Open => "Ouvrez votre base de mots de passe KeePass.",
                    Mode::Create => "Créez une nouvelle base KeePass (.kdbx).",
                };
                ui.label(RichText::new(subtitle).color(p.muted));
                ui.add_space(20.0);

                // La carte : tout le formulaire.
                ui.allocate_ui(egui::vec2(CARD_WIDTH, 0.0), |ui| {
                    egui::Frame::new()
                        .fill(p.surface)
                        .stroke(egui::Stroke::new(1.0, p.border))
                        .corner_radius(egui::CornerRadius::same(14))
                        .inner_margin(egui::Margin::same(22))
                        .show(ui, |ui| {
                            ui.set_width(CARD_WIDTH - 44.0);
                            ui.with_layout(egui::Layout::top_down(egui::Align::Min), |ui| {
                                match form.mode {
                                    Mode::Open => forget = open_section(ui, form, recent),
                                    Mode::Create => create_section(ui, form),
                                }
                                ui.add_space(14.0);
                                submitted |= password_fields(ui, form);

                                if let Some(error) = &form.error {
                                    ui.add_space(6.0);
                                    ui.colored_label(p.danger, format!("⚠ {error}"));
                                }
                                ui.add_space(14.0);

                                if let Some(text) = busy {
                                    // Le déchiffrement (Argon2) tourne dans un autre
                                    // thread : la fenêtre reste fluide.
                                    ui.horizontal(|ui| {
                                        ui.spinner();
                                        ui.label(text);
                                    });
                                } else {
                                    let label = match form.mode {
                                        Mode::Open => "Déverrouiller",
                                        Mode::Create => "Créer la base",
                                    };
                                    let button = egui::Button::new(
                                        RichText::new(label).color(p.on_accent).family(theme::bold_family()),
                                    )
                                    .fill(p.accent);
                                    // add_sized : toute la largeur, texte centré.
                                    submitted |= ui.add_sized([ui.available_width(), 38.0], button).clicked();
                                }
                            });
                        });
                });

                // Passer d'un mode à l'autre.
                ui.add_space(12.0);
                let (question, link, mode) = match form.mode {
                    Mode::Open => ("Pas encore de base ?", "Créer une nouvelle base", Mode::Create),
                    Mode::Create => ("Vous avez déjà une base ?", "Ouvrir une base existante", Mode::Open),
                };
                ui.horizontal(|ui| {
                    let width = 340.0;
                    ui.add_space((ui.available_width() - width).max(0.0) / 2.0);
                    ui.label(RichText::new(question).color(p.muted));
                    if widgets::text_action(ui, link, link).clicked() {
                        form.set_mode(mode);
                    }
                });
            });
        });
    });

    if busy.is_some() {
        return None;
    }
    if let Some(path) = forget {
        return Some(UnlockAction::Forget(path));
    }
    if !submitted {
        return None;
    }
    match form.submit() {
        Ok(action) => Some(action),
        Err(message) => {
            form.error = Some(message);
            None
        }
    }
}

/// Mode « ouvrir » : bases récentes (un clic choisit, ✕ retire de la liste)
/// et lien pour choisir un autre fichier. Renvoie la base à oublier.
fn open_section(ui: &mut egui::Ui, form: &mut UnlockForm, recent: &RecentFiles) -> Option<PathBuf> {
    let p = theme::palette(ui);
    let mut forget = None;

    if !recent.is_empty() {
        widgets::section_title(ui, "Bases récentes");
        ui.add_space(4.0);
        ui.spacing_mut().item_spacing.y = 2.0;
        for path in recent.iter() {
            let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            let exists = path.exists();
            let folder = if exists {
                path.parent().map(|d| d.display().to_string()).unwrap_or_default()
            } else {
                "Fichier introuvable (déplacé ou supprimé)".to_owned()
            };
            ui.horizontal(|ui| {
                let width = ui.available_width() - 30.0;
                ui.allocate_ui(egui::vec2(width, 52.0), |ui| {
                    ui.add_enabled_ui(exists, |ui| {
                        let selected = form.path.as_deref().is_some_and(|f| same_path(f, path));
                        let row = widgets::entry_row(ui, &name, &folder, None, selected);
                        if row.on_hover_text(path.display().to_string()).clicked() {
                            form.set_path(path.to_owned());
                        }
                    });
                });
                if widgets::glyph_button(ui, "✕", "Retirer de la liste (le fichier n'est pas supprimé)").clicked() {
                    forget = Some(path.to_owned());
                }
            });
        }
        ui.spacing_mut().item_spacing.y = 7.0;
        ui.add_space(6.0);
    }

    // Fichier choisi hors de la liste.
    let outside = form.path.as_deref().filter(|f| !recent.iter().any(|r| same_path(r, f)));
    if let Some(path) = outside {
        widgets::field_label(ui, "Fichier");
        ui.add(egui::Label::new(path.display().to_string()).truncate());
    }
    let label = if recent.is_empty() { "Choisir un fichier .kdbx…" } else { "Ouvrir un autre fichier…" };
    if recent.is_empty() {
        if ui.button(label).clicked() {
            pick_file(form);
        }
    } else if widgets::text_action(ui, label, "Parcourir les dossiers").clicked() {
        pick_file(form);
    }
    if form.path.is_none() && !recent.is_empty() {
        ui.label(RichText::new("Choisissez une base ci-dessus.").size(13.0).color(p.muted));
    }
    forget
}

/// Mode « créer » : emplacement du nouveau fichier.
fn create_section(ui: &mut egui::Ui, form: &mut UnlockForm) {
    let p = theme::palette(ui);
    widgets::field_label(ui, "Emplacement");
    ui.horizontal(|ui| {
        if ui.button("Choisir…").clicked() {
            pick_file(form);
        }
        match &form.path {
            Some(path) => ui.add(egui::Label::new(path.display().to_string()).truncate()),
            None => ui.label(RichText::new("Aucun emplacement choisi").color(p.muted)),
        };
    });
}

/// Boîte de dialogue Windows : ouvrir un fichier, ou choisir où créer la base.
fn pick_file(form: &mut UnlockForm) {
    let dialog = rfd::FileDialog::new().add_filter("Base KeePass", &["kdbx"]);
    let picked = match form.mode {
        Mode::Open => dialog.set_title("Ouvrir une base").pick_file(),
        Mode::Create => dialog.set_title("Créer une base").set_file_name("MaBase.kdbx").save_file(),
    };
    if let Some(path) = picked {
        form.set_path(path);
    }
}

/// Champs mot de passe (+ confirmation et jauge en création). Renvoie
/// `true` si l'utilisateur a validé avec la touche Entrée.
fn password_fields(ui: &mut egui::Ui, form: &mut UnlockForm) -> bool {
    let hidden = !form.show_password;
    let margin = egui::vec2(10.0, 8.0);

    ui.horizontal(|ui| {
        widgets::field_label(ui, "Mot de passe maître");
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let toggle = if form.show_password { "Masquer" } else { "Afficher" };
            if widgets::text_action(ui, toggle, "Afficher ou masquer le mot de passe").clicked() {
                form.show_password = !form.show_password;
            }
        });
    });
    let response = ui.add(
        egui::TextEdit::singleline(&mut *form.password)
            .password(hidden)
            .margin(margin)
            .desired_width(f32::INFINITY),
    );
    if form.focus_password {
        response.request_focus();
        form.focus_password = false;
    }
    let mut last = response;

    if form.mode == Mode::Create {
        widgets::strength_meter(ui, crate::generator::estimate_entropy(&form.password));
        ui.add_space(6.0);
        widgets::field_label(ui, "Confirmation");
        last = ui.add(
            egui::TextEdit::singleline(&mut *form.confirm)
                .password(hidden)
                .margin(margin)
                .desired_width(f32::INFINITY),
        );
    }

    last.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn form(mode: Mode, path: Option<&str>, password: &str, confirm: &str) -> UnlockForm {
        UnlockForm {
            mode,
            path: path.map(PathBuf::from),
            password: Zeroizing::new(password.to_owned()),
            confirm: Zeroizing::new(confirm.to_owned()),
            ..Default::default()
        }
    }

    #[test]
    fn kdbx_extension_is_added_only_when_missing() {
        assert_eq!(ensure_kdbx_extension("Perso".into()), PathBuf::from("Perso.kdbx"));
        assert_eq!(ensure_kdbx_extension("Perso.kdbx".into()), PathBuf::from("Perso.kdbx"));
        assert_eq!(ensure_kdbx_extension("Perso.KDBX".into()), PathBuf::from("Perso.KDBX"));
        assert_eq!(ensure_kdbx_extension("notes.txt".into()), PathBuf::from("notes.txt.kdbx"));
    }

    #[test]
    fn new_password_rules() {
        assert!(validate_new_password("", "").is_err());
        assert!(validate_new_password("abc", "abd").is_err());
        assert!(validate_new_password("abc", "abc").is_ok());
    }

    #[test]
    fn submit_without_file_is_refused() {
        let mut f = form(Mode::Open, None, "mdp", "");
        assert!(f.submit().is_err());
        // Le mot de passe saisi n'est pas perdu : l'utilisateur peut corriger.
        assert_eq!(f.password.as_str(), "mdp");
    }

    #[test]
    fn submit_open_moves_password_into_action() {
        let mut f = form(Mode::Open, Some("a.kdbx"), "mdp", "");
        let Ok(UnlockAction::Open { path, password }) = f.submit() else {
            panic!("action Open attendue");
        };
        assert_eq!(path, PathBuf::from("a.kdbx"));
        assert_eq!(password.as_str(), "mdp");
        assert!(f.password.is_empty());
    }

    #[test]
    fn submit_create_checks_confirmation() {
        let mut f = form(Mode::Create, Some("a.kdbx"), "mdp", "autre");
        assert!(f.submit().is_err());

        let mut f = form(Mode::Create, Some("a.kdbx"), "mdp", "mdp");
        assert!(matches!(f.submit(), Ok(UnlockAction::Create { .. })));
        assert!(f.password.is_empty() && f.confirm.is_empty());
    }

    #[test]
    fn create_mode_adds_extension_to_chosen_path() {
        let mut f = UnlockForm::default();
        f.set_mode(Mode::Create);
        f.set_path("Perso".into());
        assert_eq!(f.path, Some(PathBuf::from("Perso.kdbx")));
    }

    #[test]
    fn changing_mode_resets_form() {
        let mut f = form(Mode::Open, Some("a.kdbx"), "mdp", "");
        f.error = Some("x".into());
        f.set_mode(Mode::Create);
        assert_eq!(f.mode, Mode::Create);
        assert!(f.path.is_none() && f.password.is_empty() && f.error.is_none());
    }

    #[test]
    fn preselected_form_has_path_and_focuses_password() {
        let f = UnlockForm::preselected(Some(Path::new("a.kdbx")));
        assert_eq!(f.mode, Mode::Open);
        assert_eq!(f.path, Some(PathBuf::from("a.kdbx")));
        assert!(f.focus_password);

        let f = UnlockForm::preselected(None);
        assert!(f.path.is_none() && !f.focus_password);
    }

    #[test]
    fn fail_shows_error_and_clears_passwords() {
        let mut f = form(Mode::Create, Some("a.kdbx"), "mdp", "mdp");
        f.fail("mot de passe incorrect".into());
        assert_eq!(f.error.as_deref(), Some("mot de passe incorrect"));
        assert!(f.password.is_empty() && f.confirm.is_empty());
    }
}
