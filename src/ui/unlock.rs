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

use eframe::egui;

const FORM_WIDTH: f32 = 380.0;

/// `busy` : texte affiché pendant qu'une ouverture / création tourne en
/// arrière-plan (« Ouverture… ») ; le formulaire est alors désactivé.
pub fn show(ui: &mut egui::Ui, form: &mut UnlockForm, recent: &RecentFiles, busy: Option<&str>) -> Option<UnlockAction> {
    let mut submitted = false;
    let mut forget = None;

    ui.add_enabled_ui(busy.is_none(), |ui| ui.vertical_centered(|ui| {
        ui.add_space(40.0);
        ui.heading("Gest MDP");
        ui.add_space(16.0);

        // Onglets Ouvrir / Créer
        ui.horizontal(|ui| {
            // Centre approximativement les deux onglets.
            ui.add_space((ui.available_width() - 220.0).max(0.0) / 2.0);
            let mut mode = form.mode;
            ui.selectable_value(&mut mode, Mode::Open, "Ouvrir une base");
            ui.selectable_value(&mut mode, Mode::Create, "Nouvelle base");
            form.set_mode(mode);
        });
        ui.add_space(16.0);

        ui.allocate_ui(egui::vec2(FORM_WIDTH, 0.0), |ui| {
            ui.vertical(|ui| {
                if form.mode == Mode::Open && !recent.is_empty() {
                    forget = recent_list(ui, form, recent);
                    ui.add_space(8.0);
                }
                file_row(ui, form);
                ui.add_space(8.0);
                submitted |= password_fields(ui, form);
                ui.add_space(8.0);

                if let Some(error) = &form.error {
                    ui.colored_label(ui.visuals().error_fg_color, format!("⚠ {error}"));
                    ui.add_space(8.0);
                }

                if let Some(text) = busy {
                    // Le déchiffrement (Argon2) tourne dans un autre thread :
                    // la fenêtre reste fluide et on montre qu'on travaille.
                    ui.horizontal(|ui| {
                        ui.spinner();
                        ui.label(text);
                    });
                } else {
                    let label = match form.mode {
                        Mode::Open => "Déverrouiller",
                        Mode::Create => "Créer la base",
                    };
                    submitted |= ui.button(label).clicked();
                }
            });
        });
    }));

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

/// Liste « Bases récentes » : un clic sélectionne la base, ✕ la retire de
/// la liste (renvoie alors son chemin). Les fichiers disparus sont grisés.
fn recent_list(ui: &mut egui::Ui, form: &mut UnlockForm, recent: &RecentFiles) -> Option<PathBuf> {
    let mut forget = None;
    ui.label("Bases récentes :");

    for path in recent.iter() {
        ui.horizontal(|ui| {
            if ui.small_button("✕").on_hover_text("Retirer de la liste").clicked() {
                forget = Some(path.to_owned());
            }

            let name = path
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_else(|| path.display().to_string());

            if path.exists() {
                let selected = form.path.as_deref().is_some_and(|p| same_path(p, path));
                let response = ui
                    .selectable_label(selected, name)
                    .on_hover_text(path.display().to_string());
                if response.clicked() {
                    form.set_path(path.to_owned());
                }
            } else {
                ui.add_enabled(false, egui::Label::new(format!("{name} — introuvable")))
                    .on_disabled_hover_text(path.display().to_string());
            }
        });
    }
    forget
}

/// Ligne « Fichier : … [Choisir…] ».
fn file_row(ui: &mut egui::Ui, form: &mut UnlockForm) {
    ui.label("Fichier :");
    ui.horizontal(|ui| {
        // Bouton d'abord : le chemin prend ensuite toute la largeur restante,
        // aligné à gauche et tronqué s'il est trop long.
        if ui.button("Choisir…").clicked() {
            let dialog = rfd::FileDialog::new().add_filter("Base KeePass", &["kdbx"]);
            let picked = match form.mode {
                Mode::Open => dialog.set_title("Ouvrir une base").pick_file(),
                Mode::Create => dialog
                    .set_title("Créer une base")
                    .set_file_name("MaBase.kdbx")
                    .save_file(),
            };
            if let Some(path) = picked {
                form.set_path(path);
            }
        }

        let shown = form
            .path
            .as_ref()
            .map(|p| p.display().to_string())
            .unwrap_or_else(|| "aucun fichier choisi".to_owned());
        ui.add(egui::Label::new(shown).truncate());
    });
}

/// Champs mot de passe (+ confirmation en création). Renvoie `true` si
/// l'utilisateur a validé avec la touche Entrée.
fn password_fields(ui: &mut egui::Ui, form: &mut UnlockForm) -> bool {
    let hidden = !form.show_password;

    ui.label("Mot de passe maître :");
    let response = ui.add(
        egui::TextEdit::singleline(&mut *form.password)
            .password(hidden)
            .desired_width(FORM_WIDTH),
    );
    if form.focus_password {
        response.request_focus();
        form.focus_password = false;
    }
    let mut last = response;

    if form.mode == Mode::Create {
        ui.label("Confirmation :");
        last = ui.add(
            egui::TextEdit::singleline(&mut *form.confirm)
                .password(hidden)
                .desired_width(FORM_WIDTH),
        );
    }

    ui.checkbox(&mut form.show_password, "Afficher le mot de passe");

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
