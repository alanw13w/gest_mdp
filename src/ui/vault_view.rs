//! Vue principale d'une base ouverte :
//!
//! ```text
//! | 🔒 base.kdbx ●    [ Rechercher…        ]   Enregistrer  Verrouiller  ☰ |
//! | Groupes (arbre)  | Entrées du groupe     | Détail / Éditeur            |
//! ```
//!
//! La sélection (groupe, entrée) est mémorisée par identifiant dans
//! `VaultViewState` ; sa logique est testée en bas du fichier. Les
//! modifications ne sont jamais faites ici : on renvoie une `VaultAction`
//! que `app.rs` exécute.

use chrono::{Local, NaiveDateTime, TimeZone, Utc};
use eframe::egui::{self, RichText};
use zeroize::Zeroizing;

use super::dialogs::{self, Dialog, DialogResult};
use super::entry_editor::{self, EditTarget, EditorOutcome, EntryEditor};
use super::icons::{self, Icon};
use super::{theme, widgets};
use crate::generator::GeneratorOptions;
use crate::vault::{EntryDetails, EntryFields, EntryId, GroupId, GroupNode, Vault};

#[derive(Default)]
pub struct VaultViewState {
    /// Groupe affiché (None = la racine).
    selected_group: Option<GroupId>,
    /// Entrée dont on affiche le détail.
    selected_entry: Option<EntryId>,
    /// Mot de passe de l'entrée sélectionnée affiché en clair ?
    show_password: bool,
    /// Texte de recherche ; non vide = on affiche les résultats de tous les
    /// groupes au lieu des entrées du groupe sélectionné.
    search: String,
    /// Éditeur ouvert (nouvelle entrée ou modification). Tant qu'il est
    /// ouvert, le reste de la vue est désactivé.
    editor: Option<EntryEditor>,
    /// Fenêtre modale ouverte (nom de groupe, confirmation…).
    dialog: Option<Dialog>,
    /// État d'affichage de la fenêtre modale (erreur, focus).
    dialog_ui: dialogs::DialogUi,
    /// Réglages du générateur de mots de passe, gardés d'une entrée à l'autre.
    generator: GeneratorOptions,
    /// Fenêtre d'aide « Raccourcis clavier » ouverte ?
    show_shortcuts: bool,
    /// Ancienne version dépliée dans l'historique (rang, la plus récente = 0).
    history_version: Option<usize>,
    /// Mot de passe de cette ancienne version affiché en clair ?
    history_password: bool,
    /// Conversion KDBX 3 -> KDBX 4 déjà proposée après une modification ?
    /// (Une fois par séance : refusée, elle n'est pas reposée à chaque
    /// modification ; le bandeau et « Enregistrer » restent là pour convertir.)
    conversion_offered: bool,
}

/// Raccourcis clavier de la vue principale.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Shortcut {
    Save,
    Lock,
    NewEntry,
    CopyPassword,
    CopyUsername,
    Help,
}

/// Effet d'un raccourci, à appliquer par `show` (qui a accès à la base).
/// Pas de `Debug` : `VaultAction` peut contenir un secret.
pub enum ShortcutEffect {
    Action(VaultAction),
    NewEntry(GroupId),
    Copy { entry: EntryId, password: bool },
    ToggleHelp,
}

/// Liste affichée dans la fenêtre d'aide (et reprise dans le README).
pub const SHORTCUTS: &[(&str, &str)] = &[
    ("Ctrl+S", "Enregistrer la base"),
    ("Ctrl+L", "Verrouiller la base"),
    ("Ctrl+F", "Rechercher (Échap pour effacer)"),
    ("Ctrl+N", "Nouvelle entrée dans le groupe affiché"),
    ("Ctrl+C", "Copier le mot de passe de l'entrée sélectionnée"),
    ("Ctrl+B", "Copier le nom d'utilisateur de l'entrée sélectionnée"),
    ("F1", "Afficher / masquer cette aide"),
];

impl VaultViewState {
    /// Groupe affiché, la racine par défaut.
    pub fn current_group(&self, root: GroupId) -> GroupId {
        self.selected_group.unwrap_or(root)
    }

    /// Changer de groupe désélectionne l'entrée (elle n'est plus visible).
    pub fn select_group(&mut self, group: GroupId) {
        if self.selected_group != Some(group) {
            self.selected_group = Some(group);
            self.selected_entry = None;
            self.show_password = false;
            self.close_history_version();
        }
    }

    /// Changer d'entrée re-masque le mot de passe.
    pub fn select_entry(&mut self, entry: EntryId) {
        if self.selected_entry != Some(entry) {
            self.selected_entry = Some(entry);
            self.show_password = false;
            self.close_history_version();
        }
    }

    /// Déplie une ancienne version (ou la replie si elle l'était déjà).
    /// Son mot de passe est toujours masqué au départ.
    pub fn toggle_history_version(&mut self, rank: usize) {
        self.history_version = if self.history_version == Some(rank) { None } else { Some(rank) };
        self.history_password = false;
    }

    /// Replie l'ancienne version dépliée et re-masque son mot de passe.
    fn close_history_version(&mut self) {
        self.history_version = None;
        self.history_password = false;
    }

    #[cfg(test)]
    pub fn selected_entry(&self) -> Option<EntryId> {
        self.selected_entry
    }

    /// Une recherche est active dès qu'il y a autre chose que des espaces.
    pub fn is_searching(&self) -> bool {
        !self.search.trim().is_empty()
    }

    pub fn clear_search(&mut self) {
        self.search.clear();
    }

    pub fn is_editing(&self) -> bool {
        self.editor.is_some()
    }

    #[cfg(test)]
    pub fn open_editor(&mut self, editor: EntryEditor) {
        self.editor = Some(editor);
    }

    /// Une entrée est-elle ouverte dans l'éditeur avec des changements pas
    /// encore validés ? (Éditeur ouvert sans rien toucher : non.)
    pub fn has_pending_entry(&self) -> bool {
        self.editor.as_ref().is_some_and(EntryEditor::has_changes)
    }

    /// Valide l'entrée en cours d'édition comme le bouton « Valider »,
    /// pour l'enregistrer avant de verrouiller / fermer.
    /// `Ok(None)` : rien à valider ; `Err` : validation refusée (message).
    pub fn submit_pending_entry(&mut self) -> Result<Option<VaultAction>, String> {
        let Some(editor) = self.editor.as_mut().filter(|e| e.has_changes()) else {
            return Ok(None);
        };
        match editor.submit() {
            Some(EditorOutcome::Save(target, fields)) => Ok(Some(VaultAction::SaveEntry(target, fields))),
            // Affiché après « Impossible d'enregistrer : ».
            _ => {
                let reason = editor.error().unwrap_or("Validation refusée.").trim_end_matches('.').to_lowercase();
                Err(format!("{reason} (entrée en cours de modification)."))
            }
        }
    }

    /// Les raccourcis de la vue (Ctrl+F…) ne sont actifs que si aucun
    /// éditeur ni dialogue n'est ouvert.
    pub fn shortcuts_enabled(&self) -> bool {
        self.editor.is_none() && self.dialog.is_none()
    }

    /// Ce que fait un raccourci dans l'état actuel (logique pure, testée).
    /// `None` : le raccourci ne fait rien ici (pas d'entrée sélectionnée,
    /// éditeur ou dialogue ouvert…).
    pub fn shortcut_effect(&self, shortcut: Shortcut, root: GroupId) -> Option<ShortcutEffect> {
        if !self.shortcuts_enabled() {
            return None;
        }
        Some(match shortcut {
            Shortcut::Save => ShortcutEffect::Action(VaultAction::Save),
            Shortcut::Lock => ShortcutEffect::Action(VaultAction::Lock),
            Shortcut::NewEntry => ShortcutEffect::NewEntry(self.current_group(root)),
            Shortcut::CopyPassword => ShortcutEffect::Copy { entry: self.selected_entry?, password: true },
            Shortcut::CopyUsername => ShortcutEffect::Copy { entry: self.selected_entry?, password: false },
            Shortcut::Help => ShortcutEffect::ToggleHelp,
        })
    }

    fn open_dialog(&mut self, dialog: Dialog) {
        self.dialog = Some(dialog);
        self.dialog_ui = dialogs::DialogUi::default();
    }

    /// Ouvre la confirmation de conversion en KDBX 4 (base KDBX 3 seulement).
    fn ask_conversion(&mut self, vault: &Vault) {
        let Some(format) = vault.old_format() else { return };
        let backup = vault.conversion_backup_path();
        let backup_name = backup.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        self.open_dialog(Dialog::ConvertToKdbx4 { format, backup_name });
    }

    /// Une modification n'a pas pu être enregistrée car la base est en
    /// KDBX 3 : propose la conversion, la première fois seulement.
    pub fn offer_conversion_once(&mut self, vault: &Vault) {
        if !self.conversion_offered {
            self.conversion_offered = true;
            self.ask_conversion(vault);
        }
    }

    /// Une base KDBX 3 ne s'enregistre pas telle quelle : « Enregistrer »
    /// (bouton ou Ctrl+S) demande d'abord la confirmation de la conversion.
    fn intercept_save(&mut self, action: Option<VaultAction>, vault: &Vault) -> Option<VaultAction> {
        if matches!(action, Some(VaultAction::Save)) && vault.old_format().is_some() {
            self.ask_conversion(vault);
            return None;
        }
        action
    }

    // --- Appelées par app.rs après l'exécution d'une action ---------------

    /// Une entrée vient d'être créée ou modifiée : on ferme l'éditeur et on
    /// la sélectionne.
    pub fn entry_saved(&mut self, id: EntryId) {
        self.editor = None;
        self.select_entry(id);
        // L'historique a pris une version de plus : les rangs ont changé.
        self.close_history_version();
    }

    /// Une entrée vient d'être supprimée (ou mise à la corbeille).
    pub fn entry_deleted(&mut self, id: EntryId) {
        if self.selected_entry == Some(id) {
            self.selected_entry = None;
            self.show_password = false;
        }
    }

    /// Un groupe vient d'être supprimé : s'il était affiché, on revient à
    /// la racine.
    pub fn group_deleted(&mut self, id: GroupId) {
        if self.selected_group == Some(id) {
            self.selected_group = None;
            self.selected_entry = None;
        }
    }

    /// Oublie la sélection d'un groupe ou d'une entrée qui n'existe plus
    /// (sous-groupe d'un groupe supprimé, corbeille vidée…). Appelée après
    /// chaque modification de la base.
    pub fn forget_missing(&mut self, group_exists: impl Fn(GroupId) -> bool, entry_exists: impl Fn(EntryId) -> bool) {
        if self.selected_group.is_some_and(|g| !group_exists(g)) {
            self.selected_group = None;
            self.selected_entry = None;
        }
        if self.selected_entry.is_some_and(|e| !entry_exists(e)) {
            self.selected_entry = None;
            self.show_password = false;
        }
    }
}

/// Identifiant du champ de recherche (pour lui donner le focus avec Ctrl+F).
fn search_field_id() -> egui::Id {
    egui::Id::unique("champ_recherche")
}

/// Ce que l'utilisateur demande ; exécuté par `app.rs`.
pub enum VaultAction {
    Save,
    Lock,
    CopyToClipboard(Zeroizing<String>),
    SaveEntry(EditTarget, EntryFields),
    /// Remettre les champs d'une ancienne version (`date` : pour le message).
    RestoreVersion { id: EntryId, fields: EntryFields, date: String },
    DeleteEntry(EntryId),
    AddGroup { parent: GroupId, name: String },
    RenameGroup { id: GroupId, name: String },
    DeleteGroup(GroupId),
    EmptyRecycleBin,
    /// Convertir une base KDBX 3 en KDBX 4 et l'enregistrer (confirmé).
    ConvertToKdbx4,
}

/// Texte affiché à la place d'un mot de passe masqué. Longueur fixe :
/// on ne révèle pas la longueur du vrai mot de passe.
pub const MASK: &str = "••••••••";

pub fn show(ui: &mut egui::Ui, state: &mut VaultViewState, vault: &Vault) -> Option<VaultAction> {
    let mut action = None;
    let editing = state.is_editing();
    let root = vault.root_id();
    let bin = vault.recycle_bin();

    // Raccourcis clavier (désactivés pendant l'édition et dans les dialogues).
    if let Some(effect) = read_shortcut(ui, state).and_then(|s| state.shortcut_effect(s, root)) {
        match effect {
            ShortcutEffect::Action(a) => action = Some(a),
            ShortcutEffect::NewEntry(group) => state.editor = Some(EntryEditor::new_entry(group)),
            ShortcutEffect::Copy { entry, password } => {
                if let Some(d) = vault.entry_details(entry) {
                    let secret = if password { d.password.clone() } else { Zeroizing::new(d.username.clone()) };
                    action = Some(VaultAction::CopyToClipboard(secret));
                }
            }
            ShortcutEffect::ToggleHelp => state.show_shortcuts = !state.show_shortcuts,
        }
    }
    shortcuts_window(ui, &mut state.show_shortcuts);
    let p = theme::palette(ui);
    let ctx = TreeContext { root, bin, vault };

    // --- Barre du haut : la base, la recherche au centre, les actions ------
    egui::Panel::top("barre")
        .frame(egui::Frame::new().fill(p.sidebar).inner_margin(egui::Margin::symmetric(16, 10)))
        .show(ui, |ui| {
            ui.add_enabled_ui(!editing, |ui| {
                ui.horizontal(|ui| {
                    if let Some(a) = top_bar(ui, state, vault) {
                        action = Some(a);
                    }
                });
            });
        });

    // --- Bandeau : base KDBX 3, convertie en KDBX 4 au premier enregistrement
    if let Some(format) = vault.old_format() {
        egui::Panel::top("ancien_format")
            .frame(egui::Frame::new().fill(p.accent_soft).inner_margin(egui::Margin::symmetric(16, 8)))
            .show(ui, |ui| {
                ui.add_enabled_ui(!editing, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(format!("Base au format {format}")).family(theme::bold_family()));
                        ui.label("— Gest MDP l'enregistrera au format KDBX 4 et gardera une copie de l'original.");
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui.button("Convertir maintenant…").clicked() {
                                state.ask_conversion(vault);
                            }
                        });
                    });
                });
            });
    }

    // --- Barre latérale : les groupes ---------------------------------------
    egui::Panel::left("groupes")
        .resizable(true)
        .default_size(230.0)
        .min_size(170.0)
        .frame(egui::Frame::new().fill(p.sidebar).inner_margin(egui::Margin::symmetric(10, 14)))
        .show(ui, |ui| {
            ui.add_enabled_ui(!editing, |ui| {
                ui.horizontal(|ui| {
                    ui.add_space(6.0);
                    widgets::section_title(ui, "Groupes");
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let parent = state.current_group(root);
                        if widgets::icon_button(ui, Icon::Plus, "Nouveau groupe dans le groupe affiché").clicked() {
                            state.open_dialog(Dialog::NewGroup { parent, name: String::new() });
                        }
                    });
                });
                ui.add_space(4.0);
                egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = 2.0;
                    group_tree(ui, &vault.group_tree(), 0, state, &ctx);
                });
            });
        });

    // --- À droite : détail de l'entrée, ou éditeur ---------------------------
    egui::Panel::right("detail")
        .resizable(true)
        .default_size(380.0)
        .min_size(320.0)
        // Marge droite plus large : la barre de défilement ne masque rien.
        .frame(egui::Frame::new().fill(p.base).inner_margin(egui::Margin { left: 20, right: 28, top: 18, bottom: 18 }))
        .show(ui, |ui| {
            egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
                if let Some(editor) = &mut state.editor {
                    match entry_editor::show(ui, editor, &mut state.generator) {
                        Some(EditorOutcome::Save(target, fields)) => {
                            action = Some(VaultAction::SaveEntry(target, fields));
                        }
                        Some(EditorOutcome::Cancel) => state.editor = None,
                        None => {}
                    }
                    return;
                }
                let selected = state.selected_entry.and_then(|id| Some((id, vault.entry_details(id)?)));
                match selected {
                    Some((id, details)) => {
                        if let Some(a) = entry_details(ui, state, vault, id, &details) {
                            action = Some(a);
                        }
                    }
                    None => empty_state(ui, "Aucune entrée sélectionnée", "Choisissez une entrée dans la liste pour voir son mot de passe."),
                }
            });
        });

    // --- Au centre : les entrées du groupe ou les résultats ------------------
    egui::CentralPanel::default()
        .frame(egui::Frame::new().fill(p.base).inner_margin(egui::Margin::symmetric(20, 18)))
        .show(ui, |ui| {
            ui.add_enabled_ui(!editing, |ui| entry_list(ui, state, &ctx));
        });

    action = state.intercept_save(action, vault);

    if let Some(dialog) = &mut state.dialog {
        match dialogs::show(ui, dialog, &mut state.dialog_ui) {
            DialogResult::Pending => {}
            DialogResult::Cancelled => state.dialog = None,
            DialogResult::Confirmed(a) => {
                state.dialog = None;
                action = Some(a);
            }
        }
    }

    action
}

/// Le site d'une entrée n'est cliquable que s'il s'agit d'une adresse web.
/// Une base peut venir de quelqu'un d'autre : un chemin (`\\serveur\partage`,
/// `C:\…`) ou un autre protocole (`file:`, `cmd:`…) est affiché comme simple
/// texte, pour ne jamais être ouvert par un clic. Les espaces, antislashs et
/// caractères de contrôle, que le navigateur réinterpréterait, sont refusés.
pub fn is_web_link(url: &str) -> bool {
    let lower = url.to_ascii_lowercase();
    (lower.starts_with("http://") || lower.starts_with("https://"))
        && !url.chars().any(|c| c.is_whitespace() || c.is_control() || c == '\\')
}

/// Lit le raccourci clavier pressé dans cette image, s'il y en a un.
fn read_shortcut(ui: &mut egui::Ui, state: &VaultViewState) -> Option<Shortcut> {
    if !state.shortcuts_enabled() {
        return None;
    }
    // Si un champ de texte a le focus, Ctrl+C / Ctrl+B doivent garder leur
    // sens habituel dans ce champ (copier le texte sélectionné…).
    let typing = ui.ctx().egui_wants_keyboard_input();
    let cmd = egui::Modifiers::COMMAND;
    ui.input_mut(|i| {
        // Particularité : la couche fenêtre (egui-winit) transforme Ctrl+C en
        // un événement `Copy` et NE transmet PAS la touche C elle-même.
        let copy_event = i.events.iter().position(|e| matches!(e, egui::Event::Copy));
        if i.consume_key(cmd, egui::Key::S) {
            Some(Shortcut::Save)
        } else if i.consume_key(cmd, egui::Key::L) {
            Some(Shortcut::Lock)
        } else if i.consume_key(cmd, egui::Key::N) {
            Some(Shortcut::NewEntry)
        } else if i.consume_key(egui::Modifiers::NONE, egui::Key::F1) {
            Some(Shortcut::Help)
        } else if let (false, Some(index)) = (typing, copy_event) {
            i.events.remove(index);
            Some(Shortcut::CopyPassword)
        } else if !typing && i.consume_key(cmd, egui::Key::B) {
            Some(Shortcut::CopyUsername)
        } else {
            None
        }
    })
}

/// Fenêtre d'aide listant les raccourcis clavier.
fn shortcuts_window(ui: &mut egui::Ui, open: &mut bool) {
    egui::Window::new("Raccourcis clavier")
        .open(open)
        .collapsible(false)
        .resizable(false)
        .show(ui.ctx(), |ui| {
            egui::Grid::new("raccourcis").num_columns(2).spacing([16.0, 6.0]).striped(true).show(ui, |ui| {
                for (keys, what) in SHORTCUTS {
                    ui.monospace(*keys);
                    ui.label(*what);
                    ui.end_row();
                }
            });
        });
}

/// Barre du haut : nom de la base (et point violet si modifiée), recherche
/// au centre, actions à droite (icônes), menu Options pour le reste.
fn top_bar(ui: &mut egui::Ui, state: &mut VaultViewState, vault: &Vault) -> Option<VaultAction> {
    let p = theme::palette(ui);
    let mut action = None;

    widgets::app_logo(ui, 24.0);
    let name = vault.path().file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    ui.label(RichText::new(name).family(theme::bold_family()).size(16.0))
        .on_hover_text(vault.path().display().to_string());
    if vault.is_dirty() {
        ui.label(RichText::new("●").color(p.accent)).on_hover_text("Modifications non enregistrées");
    }

    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
        widgets::icon_menu(ui, Icon::Settings, "Options", |ui| {
            if widgets::menu_item(ui, Icon::Keyboard, &icons::tooltip("Raccourcis clavier", Some("F1")), None).clicked() {
                state.show_shortcuts = !state.show_shortcuts;
                ui.close();
            }
            ui.separator();
            widgets::field_label(ui, "Thème");
            // Choix écrits plutôt que les emoji d'egui (💻 🌙 🌞).
            let current = ui.ctx().options(|o| o.theme_preference);
            for (pref, label) in [
                (egui::ThemePreference::System, "Comme le système"),
                (egui::ThemePreference::Light, "Clair"),
                (egui::ThemePreference::Dark, "Sombre"),
            ] {
                if ui.radio(current == pref, label).clicked() {
                    ui.ctx().set_theme(pref);
                }
            }
            ui.separator();
            widgets::field_label(ui, &crate::app::version_text());
        });
        if widgets::icon_button(ui, Icon::Lock, &icons::tooltip("Verrouiller", Some("Ctrl+L"))).clicked() {
            action = Some(VaultAction::Lock);
        }
        // Violet plein quand il reste quelque chose à enregistrer.
        let save_tip = icons::tooltip("Enregistrer", Some("Ctrl+S"));
        let save = if vault.is_dirty() {
            widgets::primary_icon_button(ui, Icon::Save, &save_tip)
        } else {
            widgets::icon_button(ui, Icon::Save, &save_tip)
        };
        if save.clicked() {
            action = Some(VaultAction::Save);
        }
        ui.add_space(16.0);
        // La recherche prend la place restante, au centre.
        search_field(ui, state);
    });
    action
}

/// Champ de recherche. Ctrl+F y place le curseur, Échap l'efface.
fn search_field(ui: &mut egui::Ui, state: &mut VaultViewState) {
    let id = search_field_id();
    // Pendant l'édition ou dans un dialogue, Ctrl+F ne doit pas voler le
    // curseur au champ en cours de saisie.
    if state.shortcuts_enabled() && ui.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, egui::Key::F)) {
        ui.memory_mut(|m| m.request_focus(id));
    }
    if state.is_searching() && widgets::icon_button(ui, Icon::Close, "Effacer la recherche").clicked() {
        state.clear_search();
    }
    // Disposition de droite à gauche : le champ d'abord, la loupe à sa gauche.
    let width = (ui.available_width() - widgets::ICON_SIZE - 8.0).min(460.0);
    let response = ui
        .add(
            egui::TextEdit::singleline(&mut state.search)
                .id(id)
                .hint_text("Rechercher")
                .margin(egui::vec2(10.0, 6.0))
                .desired_width(width),
        )
        .on_hover_text(icons::tooltip("Rechercher dans toutes les entrées", Some("Ctrl+F")));
    let p = theme::palette(ui);
    widgets::icon(ui, Icon::Search, p.muted);
    if response.has_focus() && ui.input(|i| i.key_pressed(egui::Key::Escape)) {
        state.clear_search();
    }
}

/// Informations communes à tout l'arbre.
struct TreeContext<'a> {
    root: GroupId,
    bin: Option<GroupId>,
    vault: &'a Vault,
}

/// Arbre des groupes, dessiné récursivement. Les groupes ayant des
/// sous-groupes se replient avec la flèche (ouverts par défaut, état
/// mémorisé). Clic droit : menu du groupe.
fn group_tree(ui: &mut egui::Ui, node: &GroupNode, depth: usize, state: &mut VaultViewState, ctx: &TreeContext<'_>) {
    let open_id = egui::Id::unique(("groupe_ouvert", node.id));
    let has_children = !node.children.is_empty();
    let open = has_children && ui.ctx().data_mut(|d| *d.get_persisted_mut_or(open_id, true));

    let row = widgets::group_row(
        ui,
        widgets::GroupRow {
            name: &node.name,
            count: node.entry_count,
            depth,
            selected: state.current_group(ctx.root) == node.id,
            icon: if Some(node.id) == ctx.bin { Icon::Trash } else { Icon::Folder },
            expanded: has_children.then_some(open),
        },
    );
    if row.toggled {
        ui.ctx().data_mut(|d| *d.get_persisted_mut_or(open_id, true) = !open);
    } else if row.row.clicked() {
        state.select_group(node.id);
        state.clear_search();
    }
    row.row.context_menu(|ui| group_menu(ui, node.id, &node.name, state, ctx));

    if open {
        for child in &node.children {
            group_tree(ui, child, depth + 1, state, ctx);
        }
    }
}

/// Menu d'un groupe (clic droit dans l'arbre, ou bouton ⋯ de la liste).
fn group_menu(ui: &mut egui::Ui, id: GroupId, name: &str, state: &mut VaultViewState, ctx: &TreeContext<'_>) {
    if widgets::menu_item(ui, Icon::FolderPlus, "Nouveau sous-groupe…", None).clicked() {
        state.open_dialog(Dialog::NewGroup { parent: id, name: String::new() });
        ui.close();
    }
    if widgets::menu_item(ui, Icon::Edit, "Renommer…", None).clicked() {
        state.open_dialog(Dialog::RenameGroup { id, name: name.to_owned() });
        ui.close();
    }
    if Some(id) == ctx.bin && widgets::menu_item(ui, Icon::Trash, "Vider la corbeille…", None).clicked() {
        state.open_dialog(Dialog::EmptyRecycleBin);
        ui.close();
    }
    if id != ctx.root {
        ui.separator();
        let p = theme::palette(ui);
        if widgets::menu_item(ui, Icon::Trash, "Supprimer le groupe…", Some(p.danger)).clicked() {
            let permanent = ctx.vault.group_deletion_is_permanent(id);
            state.open_dialog(Dialog::DeleteGroup { id, name: name.to_owned(), permanent });
            ui.close();
        }
    }
}

/// Liste centrale : en-tête (groupe ou recherche), puis une ligne par entrée.
fn entry_list(ui: &mut egui::Ui, state: &mut VaultViewState, ctx: &TreeContext<'_>) {
    let p = theme::palette(ui);
    let vault = ctx.vault;

    if state.is_searching() {
        let results = vault.search(&state.search);
        ui.label(RichText::new("Résultats").text_style(theme::title_style()));
        ui.label(RichText::new(entry_count_text(results.len())).color(p.muted));
        ui.add_space(10.0);
        if results.is_empty() {
            let detail = format!("Aucun titre, utilisateur ni site ne contient « {} ».", state.search.trim());
            empty_state(ui, "Aucune entrée trouvée", &detail);
            return;
        }
        egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 2.0;
            for r in &results {
                let e = &r.entry;
                let selected = state.selected_entry == Some(e.id);
                if widgets::entry_row(ui, &e.title, &e.username, Some(&r.group_name), selected).clicked() {
                    state.select_entry(e.id);
                }
            }
        });
        return;
    }

    let group = state.current_group(ctx.root);
    let name = vault.group_name(group).unwrap_or_default();
    let entries = vault.entries_in(group);
    // Boutons placés d'abord (à droite), puis le titre dans la place qui
    // reste : un nom long est raccourci (« … », complet au survol) au lieu
    // de passer sous les boutons.
    ui.horizontal(|ui| {
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Min), |ui| {
            widgets::icon_menu(ui, Icon::More, "Menu du groupe", |ui| group_menu(ui, group, &name, state, ctx));
            if widgets::primary_icon_button(ui, Icon::Plus, &icons::tooltip("Nouvelle entrée", Some("Ctrl+N"))).clicked() {
                state.editor = Some(EntryEditor::new_entry(group));
            }
            ui.with_layout(egui::Layout::top_down(egui::Align::Min), |ui| {
                let shown = if name.is_empty() { "(racine)" } else { name.as_str() };
                ui.add(egui::Label::new(RichText::new(shown).text_style(theme::title_style())).truncate());
                ui.label(RichText::new(entry_count_text(entries.len())).color(p.muted));
            });
        });
    });
    ui.add_space(10.0);

    if entries.is_empty() {
        empty_state(ui, "Ce groupe est vide", "Ajoutez une entrée avec le bouton +, ou choisissez un autre groupe.");
        return;
    }
    egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
        ui.spacing_mut().item_spacing.y = 2.0;
        for e in &entries {
            let selected = state.selected_entry == Some(e.id);
            if widgets::entry_row(ui, &e.title, &e.username, None, selected).clicked() {
                state.select_entry(e.id);
            }
        }
    });
}

/// « 1 entrée », « 3 entrées », « Aucune entrée ».
fn entry_count_text(n: usize) -> String {
    match n {
        0 => "Aucune entrée".to_owned(),
        1 => "1 entrée".to_owned(),
        n => format!("{n} entrées"),
    }
}

/// Message centré quand il n'y a rien à afficher.
fn empty_state(ui: &mut egui::Ui, title: &str, detail: &str) {
    let p = theme::palette(ui);
    ui.add_space(40.0);
    ui.vertical_centered(|ui| {
        ui.label(RichText::new(title).family(theme::bold_family()).size(16.0));
        ui.add_space(2.0);
        ui.label(RichText::new(detail).color(p.muted));
    });
}

/// Panneau de détail d'une entrée : en-tête, puis une carte par champ.
fn entry_details(
    ui: &mut egui::Ui,
    state: &mut VaultViewState,
    vault: &Vault,
    id: EntryId,
    d: &EntryDetails,
) -> Option<VaultAction> {
    let p = theme::palette(ui);
    let mut action = None;

    // En-tête : pastille, titre, groupe.
    ui.horizontal(|ui| {
        widgets::tile(ui, &d.title, 48.0);
        ui.vertical(|ui| {
            let title = if d.title.is_empty() { "(sans titre)" } else { d.title.as_str() };
            ui.add(egui::Label::new(RichText::new(title).text_style(theme::title_style())).wrap());
            if let Some(group) = vault.entry_group(id).and_then(|g| vault.group_name(g)) {
                ui.label(RichText::new(format!("Dans {group}")).color(p.muted));
            }
        });
    });
    ui.add_space(10.0);
    ui.horizontal(|ui| {
        if widgets::icon_button(ui, Icon::Edit, "Modifier").clicked() {
            state.editor = Some(EntryEditor::edit(id, d));
        }
        if widgets::danger_icon_button(ui, Icon::Trash, "Supprimer").clicked() {
            let permanent = vault.entry_group(id).is_some_and(|g| vault.deletes_permanently(g));
            state.open_dialog(Dialog::DeleteEntry { id, title: d.title.clone(), permanent });
        }
    });
    ui.add_space(14.0);

    // Les champs, regroupés dans une carte.
    egui::Frame::new()
        .fill(p.surface)
        .stroke(egui::Stroke::new(1.0, p.border))
        .corner_radius(egui::CornerRadius::same(10))
        .inner_margin(egui::Margin::same(14))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());

            field(ui, Icon::User, "Utilisateur", |ui| {
                if !d.username.is_empty()
                    && widgets::icon_button(ui, Icon::Copy, &icons::tooltip("Copier l'utilisateur", Some("Ctrl+B"))).clicked()
                {
                    action = Some(VaultAction::CopyToClipboard(Zeroizing::new(d.username.clone())));
                }
            }, |ui| {
                if d.username.is_empty() {
                    ui.label(RichText::new("Non renseigné").color(p.muted));
                } else {
                    ui.add(egui::Label::new(&d.username).wrap());
                }
            });
            ui.separator();

            // Copie de la valeur : les deux closures ci-dessous ne peuvent pas
            // emprunter `state.show_password` en même temps (l'une le modifie).
            let revealed = state.show_password;
            field(ui, Icon::Password, "Mot de passe", |ui| {
                // Disposition de droite à gauche : « Copier » est le plus à droite.
                if widgets::icon_button(ui, Icon::Copy, &icons::tooltip("Copier le mot de passe", Some("Ctrl+C"))).clicked() {
                    action = Some(VaultAction::CopyToClipboard(d.password.clone()));
                }
                if widgets::show_hide_button(ui, state.show_password, "le mot de passe").clicked() {
                    state.show_password = !state.show_password;
                }
            }, |ui| widgets::password_value(ui, &d.password, revealed));

            if !d.url.is_empty() {
                ui.separator();
                field(ui, Icon::Url, "Site", |_| {}, |ui| {
                    if is_web_link(&d.url) {
                        ui.hyperlink_to(&d.url, &d.url).on_hover_text("Ouvrir dans le navigateur");
                    } else {
                        ui.add(egui::Label::new(&d.url).wrap());
                    }
                });
            }
            if !d.notes.is_empty() {
                ui.separator();
                field(ui, Icon::Notes, "Notes", |_| {}, |ui| {
                    ui.add(egui::Label::new(&d.notes).wrap());
                });
            }
        });

    if let Some(modified) = d.modified {
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            widgets::icon(ui, Icon::Clock, p.muted).on_hover_text("Dernière modification");
            ui.label(RichText::new(format_local(modified)).size(13.0).color(p.muted));
        })
        .response
        .on_hover_text("Dernière modification");
    }

    if let Some(a) = history(ui, state, vault, id, d) {
        action = Some(a);
    }
    action
}

/// Volet « Historique » : anciennes versions de l'entrée, la plus récente
/// en premier, repliées ; une seule dépliée à la fois.
fn history(ui: &mut egui::Ui, state: &mut VaultViewState, vault: &Vault, id: EntryId, d: &EntryDetails) -> Option<VaultAction> {
    let versions = vault.entry_history(id);
    if versions.is_empty() {
        return None;
    }
    let p = theme::palette(ui);
    let current = EntryFields::from(d);
    let mut action = None;

    ui.add_space(14.0);
    let count = versions.len();
    let heading = format!("{count} version{}", if count > 1 { "s" } else { "" });
    // En-tête repliable dessiné à la main : icône « historique » + nombre de
    // versions (CollapsingHeader n'accepte que du texte).
    let id_historique = ui.make_persistent_id("historique");
    egui::collapsing_header::CollapsingState::load_with_default_open(ui.ctx(), id_historique, false)
        .show_header(ui, |ui| {
            widgets::icon(ui, Icon::History, p.muted).on_hover_text("Historique");
            ui.label(RichText::new(heading).family(theme::bold_family()).size(13.5))
                .on_hover_text("Anciennes versions de l'entrée");
        })
        .body(|ui| {
            for (rank, version) in versions.iter().enumerate() {
                let open = state.history_version == Some(rank);
                egui::Frame::new()
                    .fill(if open { p.surface } else { p.base })
                    .stroke(egui::Stroke::new(1.0, p.border))
                    .corner_radius(egui::CornerRadius::same(8))
                    .inner_margin(egui::Margin::symmetric(12, 8))
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        let differences = version.fields.differences(&current);
                        ui.horizontal(|ui| {
                            ui.vertical(|ui| {
                                let date = version.modified.map_or("Date inconnue".to_owned(), format_local);
                                ui.label(date);
                                ui.label(RichText::new(differences_text(&differences)).size(13.0).color(p.muted));
                            });
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if widgets::show_hide_button(ui, open, "cette version").clicked() {
                                    state.toggle_history_version(rank);
                                }
                            });
                        });
                        if open {
                            if let Some(a) = history_version(ui, state, &version.fields, &differences) {
                                action = Some(a);
                            }
                            // Inutile de restaurer une version identique à l'actuelle.
                            if !differences.is_empty() {
                                ui.add_space(8.0);
                                let restore = widgets::primary_icon_button(
                                    ui,
                                    Icon::Restore,
                                    RESTORE_TOOLTIP,
                                );
                                if restore.clicked() {
                                    let date = version.modified.map_or("date inconnue".to_owned(), format_local);
                                    action = Some(VaultAction::RestoreVersion { id, fields: version.fields.clone(), date });
                                }
                            }
                        }
                    });
                ui.add_space(6.0);
            }
        });
    action
}

/// Champs d'une ancienne version dépliée (mot de passe masqué par défaut).
/// Site et notes : montrés s'ils sont remplis, ou s'ils diffèrent de
/// l'entrée actuelle (« Non renseigné » explique alors la différence).
fn history_version(ui: &mut egui::Ui, state: &mut VaultViewState, f: &EntryFields, differences: &[&str]) -> Option<VaultAction> {
    let p = theme::palette(ui);
    let mut action = None;
    ui.add_space(6.0);
    ui.separator();

    let text = |ui: &mut egui::Ui, value: &str| {
        if value.is_empty() {
            ui.label(RichText::new("Non renseigné").color(p.muted));
        } else {
            ui.add(egui::Label::new(value).wrap());
        }
    };
    // Pas d'icône « titre » : ce champ garde son mot.
    ui.horizontal(|ui| widgets::field_label(ui, "Titre"));
    text(ui, &f.title);
    field(ui, Icon::User, "Utilisateur", |_| {}, |ui| text(ui, &f.username));

    let revealed = state.history_password;
    field(ui, Icon::Password, "Mot de passe", |ui| {
        if widgets::icon_button(ui, Icon::Copy, "Copier cet ancien mot de passe").clicked() {
            action = Some(VaultAction::CopyToClipboard(f.password.clone()));
        }
        if widgets::show_hide_button(ui, state.history_password, "le mot de passe").clicked() {
            state.history_password = !state.history_password;
        }
    }, |ui| widgets::password_value(ui, &f.password, revealed));

    if !f.url.is_empty() || differences.contains(&"site") {
        // Jamais cliquable ici : une ancienne adresse n'a pas à être ouverte.
        field(ui, Icon::Url, "Site", |_| {}, |ui| text(ui, &f.url));
    }
    if !f.notes.is_empty() || differences.contains(&"notes") {
        field(ui, Icon::Notes, "Notes", |_| {}, |ui| text(ui, &f.notes));
    }
    action
}

/// Résumé d'une ancienne version par rapport à l'entrée actuelle :
/// « Mot de passe différent », « Titre et notes différents »…
pub fn differences_text(differences: &[&str]) -> String {
    let (last, first) = match differences {
        [] => return "Identique à l'entrée actuelle".to_owned(),
        [only] => return capitalize(&format!("{only} différent")),
        [first @ .., last] => (last, first),
    };
    capitalize(&format!("{} et {last} différents", first.join(", ")))
}

fn capitalize(text: &str) -> String {
    let mut chars = text.chars();
    chars.next().map(|c| c.to_uppercase().chain(chars).collect()).unwrap_or_default()
}

/// Un champ de la carte, sur une ligne : icône du champ (son nom au
/// survol), valeur, boutons à droite.
/// Info-bulle du bouton « Restaurer » d'une ancienne version.
const RESTORE_TOOLTIP: &str = "Restaurer cette version : remet ces champs dans l'entrée. La version actuelle est d'abord gardée dans l'historique.";

fn field(
    ui: &mut egui::Ui,
    icon: Icon,
    label: &str,
    buttons: impl FnOnce(&mut egui::Ui),
    value: impl FnOnce(&mut egui::Ui),
) {
    let p = theme::palette(ui);
    ui.horizontal(|ui| {
        widgets::icon(ui, icon, p.muted).on_hover_text(label);
        ui.add_space(4.0);
        // Boutons d'abord (à droite), la valeur prend la place qui reste.
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            buttons(ui);
            ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                // Une valeur longue (adresse d'un site) passe à la ligne au
                // lieu de déborder de la carte.
                ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Wrap);
                value(ui);
            });
        });
    });
}

/// Les dates KeePass sont en UTC : on les affiche en heure locale.
fn format_local(utc: NaiveDateTime) -> String {
    Utc.from_utc_datetime(&utc)
        .with_timezone(&Local)
        .format("%d.%m.%Y à %H:%M")
        .to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn restore_tooltip_has_no_run_of_spaces() {
        assert!(!RESTORE_TOOLTIP.contains("  "), "{RESTORE_TOOLTIP:?}");
    }

    /// Une adresse longue reste dans la carte : elle passe à la ligne.
    #[test]
    fn long_url_wraps_inside_its_field() {
        let ctx = egui::Context::default();
        let url = "https://connexion.exemple.ch/compte/identification/etape-deux?retour=tableau-de-bord&langue=fr";
        let mut width = 0.0;
        let mut link = egui::Rect::NOTHING;
        let mut out = ctx.run_ui(Default::default(), |ui| {
            ui.allocate_ui(egui::vec2(220.0, 400.0), |ui| {
                width = ui.max_rect().right();
                field(ui, Icon::Url, "Site", |_| {}, |ui| {
                    link = ui.hyperlink_to(url, url).rect;
                });
            });
        });
        out.textures_delta.clear();
        assert!(link.right() <= width + 1.0, "lien {link:?}, bord {width}");
    }

    fn fixture(name: &str) -> Vault {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/donnees").join(name);
        Vault::open(&path, "test").unwrap()
    }

    #[test]
    fn conversion_is_offered_only_once() {
        let vault = fixture("keepassxc.kdbx"); // KDBX 3.1, lecture seule ici
        let mut state = VaultViewState::default();
        state.offer_conversion_once(&vault);
        assert!(matches!(state.dialog, Some(Dialog::ConvertToKdbx4 { .. })));

        state.dialog = None; // l'utilisateur refuse
        state.offer_conversion_once(&vault);
        assert!(state.dialog.is_none(), "pas reposée à chaque modification");
    }

    #[test]
    fn only_web_addresses_are_clickable() {
        for ok in ["https://exemple.ch", "http://exemple.ch/a?b=c", "HTTPS://Exemple.ch"] {
            assert!(is_web_link(ok), "{ok}");
        }
        for refused in [
            r"\\serveur\partage\page.html",
            r"C:\Windows\System32\calc.exe",
            "file:///C:/Windows/System32/calc.exe",
            "cmd://calc.exe",
            "javascript:alert(1)",
            "exemple.ch",
            r"http://\\serveur\partage",
            "https://exemple.ch --autre-argument",
            "https://exemple.ch\n",
            "",
        ] {
            assert!(!is_web_link(refused), "{refused:?}");
        }
    }

    #[test]
    fn differences_are_summarized_in_french() {
        assert_eq!(differences_text(&[]), "Identique à l'entrée actuelle");
        assert_eq!(differences_text(&["mot de passe"]), "Mot de passe différent");
        assert_eq!(differences_text(&["titre", "notes"]), "Titre et notes différents");
        assert_eq!(
            differences_text(&["titre", "utilisateur", "mot de passe"]),
            "Titre, utilisateur et mot de passe différents"
        );
    }

    #[test]
    fn saving_a_kdbx3_database_asks_for_conversion_first() {
        let vault = fixture("keepassxc.kdbx");
        let mut state = VaultViewState::default();

        assert!(state.intercept_save(Some(VaultAction::Save), &vault).is_none());
        let Some(Dialog::ConvertToKdbx4 { format, backup_name }) = &state.dialog else {
            panic!("la confirmation de conversion doit être ouverte");
        };
        assert_eq!(format, "KDBX 3.1");
        assert_eq!(backup_name, "keepassxc (KDBX 3).kdbx");
        assert!(!state.shortcuts_enabled(), "Ctrl+S ne relance rien pendant la question");
    }

    #[test]
    fn saving_a_kdbx4_database_is_not_intercepted() {
        let vault = fixture("keepassxc4.kdbx");
        let mut state = VaultViewState::default();
        assert!(matches!(state.intercept_save(Some(VaultAction::Save), &vault), Some(VaultAction::Save)));
        assert!(matches!(state.intercept_save(Some(VaultAction::Lock), &fixture("keepassxc.kdbx")), Some(VaultAction::Lock)));
        assert!(state.dialog.is_none());
    }

    #[test]
    fn root_is_the_default_group() {
        let root = GroupId::new();
        let state = VaultViewState::default();
        assert_eq!(state.current_group(root), root);
        assert_eq!(state.selected_entry(), None);
    }

    #[test]
    fn selecting_another_group_clears_entry_and_hides_password() {
        let mut state = VaultViewState::default();
        let (g1, g2, e) = (GroupId::new(), GroupId::new(), EntryId::new());

        state.select_group(g1);
        state.select_entry(e);
        state.show_password = true;

        state.select_group(g1); // même groupe : rien ne change
        assert_eq!(state.selected_entry(), Some(e));
        assert!(state.show_password);

        state.select_group(g2);
        assert_eq!(state.current_group(GroupId::new()), g2);
        assert_eq!(state.selected_entry(), None);
        assert!(!state.show_password);
    }

    #[test]
    fn selecting_another_entry_hides_password() {
        let mut state = VaultViewState::default();
        let (e1, e2) = (EntryId::new(), EntryId::new());

        state.select_entry(e1);
        state.show_password = true;
        state.select_entry(e1);
        assert!(state.show_password, "re-cliquer la même entrée ne masque pas");

        state.select_entry(e2);
        assert_eq!(state.selected_entry(), Some(e2));
        assert!(!state.show_password);
    }

    #[test]
    fn search_is_active_only_with_real_text() {
        let mut state = VaultViewState::default();
        assert!(!state.is_searching());

        state.search = "   ".into();
        assert!(!state.is_searching(), "des espaces ne lancent pas de recherche");

        state.search = "mail".into();
        assert!(state.is_searching());

        state.clear_search();
        assert!(!state.is_searching() && state.search.is_empty());
    }

    #[test]
    fn saving_an_entry_closes_editor_and_selects_it() {
        let mut state = VaultViewState::default();
        state.open_editor(EntryEditor::new_entry(GroupId::new()));
        assert!(state.is_editing());

        let id = EntryId::new();
        state.entry_saved(id);
        assert!(!state.is_editing());
        assert_eq!(state.selected_entry(), Some(id));
    }

    #[test]
    fn only_a_changed_editor_is_a_pending_entry() {
        let mut state = VaultViewState::default();
        assert!(!state.has_pending_entry(), "pas d'éditeur");
        assert!(matches!(state.submit_pending_entry(), Ok(None)));

        state.editor = Some(EntryEditor::new_entry(GroupId::new()));
        assert!(!state.has_pending_entry(), "éditeur ouvert, rien tapé");
        assert!(matches!(state.submit_pending_entry(), Ok(None)));

        state.editor.as_mut().unwrap().fields.title = "Banque".into();
        assert!(state.has_pending_entry());
    }

    #[test]
    fn pending_entry_is_submitted_like_the_validate_button() {
        let group = GroupId::new();
        let mut state = VaultViewState::default();
        state.open_editor(EntryEditor::new_entry(group));
        state.editor.as_mut().unwrap().fields.title = "Banque".into();

        let Ok(Some(VaultAction::SaveEntry(target, fields))) = state.submit_pending_entry() else {
            panic!("SaveEntry attendu");
        };
        assert_eq!(target, EditTarget::New(group));
        assert_eq!(fields.title, "Banque");
    }

    #[test]
    fn pending_entry_without_title_is_refused_with_a_reason() {
        let mut state = VaultViewState::default();
        state.open_editor(EntryEditor::new_entry(GroupId::new()));
        state.editor.as_mut().unwrap().fields.username = "bob".into();

        let Err(message) = state.submit_pending_entry() else {
            panic!("validation refusée attendue");
        };
        assert_eq!(message, "le titre est obligatoire (entrée en cours de modification).");
        assert!(state.is_editing(), "l'éditeur reste ouvert");
    }

    #[test]
    fn one_history_version_open_at_a_time_with_password_hidden() {
        let mut state = VaultViewState::default();
        state.select_entry(EntryId::new());

        state.toggle_history_version(1);
        assert_eq!(state.history_version, Some(1));
        state.history_password = true;

        state.toggle_history_version(0);
        assert_eq!(state.history_version, Some(0), "une seule version dépliée");
        assert!(!state.history_password, "mot de passe re-masqué");

        state.toggle_history_version(0);
        assert_eq!(state.history_version, None, "second clic : repliée");
    }

    #[test]
    fn history_version_is_closed_when_the_entry_changes() {
        let mut state = VaultViewState::default();
        let id = EntryId::new();
        state.select_entry(id);

        state.toggle_history_version(0);
        state.history_password = true;
        state.select_entry(EntryId::new());
        assert_eq!(state.history_version, None, "autre entrée");
        assert!(!state.history_password);

        state.toggle_history_version(0);
        state.select_group(GroupId::new());
        assert_eq!(state.history_version, None, "autre groupe");

        state.select_entry(id);
        state.toggle_history_version(2);
        state.entry_saved(id);
        assert_eq!(state.history_version, None, "entrée modifiée : les rangs ont changé");
    }

    #[test]
    fn deleting_the_selected_entry_clears_selection() {
        let mut state = VaultViewState::default();
        let (e1, e2) = (EntryId::new(), EntryId::new());
        state.select_entry(e1);

        state.entry_deleted(e2); // une autre entrée : sélection inchangée
        assert_eq!(state.selected_entry(), Some(e1));

        state.entry_deleted(e1);
        assert_eq!(state.selected_entry(), None);
    }

    #[test]
    fn shortcut_effects_depend_on_the_state() {
        let mut state = VaultViewState::default();
        let (root, group, entry) = (GroupId::new(), GroupId::new(), EntryId::new());

        assert!(matches!(state.shortcut_effect(Shortcut::Save, root), Some(ShortcutEffect::Action(VaultAction::Save))));
        assert!(matches!(state.shortcut_effect(Shortcut::Lock, root), Some(ShortcutEffect::Action(VaultAction::Lock))));
        assert!(matches!(state.shortcut_effect(Shortcut::Help, root), Some(ShortcutEffect::ToggleHelp)));

        // Nouvelle entrée : dans le groupe affiché (la racine par défaut).
        assert!(matches!(state.shortcut_effect(Shortcut::NewEntry, root), Some(ShortcutEffect::NewEntry(g)) if g == root));
        state.select_group(group);
        assert!(matches!(state.shortcut_effect(Shortcut::NewEntry, root), Some(ShortcutEffect::NewEntry(g)) if g == group));

        // Copier : seulement avec une entrée sélectionnée.
        assert!(state.shortcut_effect(Shortcut::CopyPassword, root).is_none());
        state.select_entry(entry);
        assert!(matches!(
            state.shortcut_effect(Shortcut::CopyPassword, root),
            Some(ShortcutEffect::Copy { entry: e, password: true }) if e == entry
        ));
        assert!(matches!(
            state.shortcut_effect(Shortcut::CopyUsername, root),
            Some(ShortcutEffect::Copy { entry: e, password: false }) if e == entry
        ));

        // Pendant l'édition : aucun raccourci.
        state.editor = Some(EntryEditor::new_entry(root));
        assert!(state.shortcut_effect(Shortcut::Save, root).is_none());
    }

    #[test]
    fn help_lists_every_shortcut() {
        let keys: Vec<&str> = SHORTCUTS.iter().map(|(k, _)| *k).collect();
        for k in ["Ctrl+S", "Ctrl+L", "Ctrl+F", "Ctrl+N", "Ctrl+C", "Ctrl+B", "F1"] {
            assert!(keys.contains(&k), "{k} absent de l'aide");
        }
    }

    #[test]
    fn shortcuts_are_disabled_while_editing_or_in_a_dialog() {
        let mut state = VaultViewState::default();
        assert!(state.shortcuts_enabled());

        state.editor = Some(EntryEditor::new_entry(GroupId::new()));
        assert!(!state.shortcuts_enabled());
        state.editor = None;

        state.open_dialog(Dialog::EmptyRecycleBin);
        assert!(!state.shortcuts_enabled());
    }

    #[test]
    fn selection_of_vanished_group_or_entry_is_forgotten() {
        let mut state = VaultViewState::default();
        let (root, sub, e) = (GroupId::new(), GroupId::new(), EntryId::new());
        state.select_group(sub);
        state.select_entry(e);

        // Tout existe encore : rien ne change.
        state.forget_missing(|_| true, |_| true);
        assert_eq!((state.current_group(root), state.selected_entry()), (sub, Some(e)));

        // Le sous-groupe a disparu (ex. corbeille vidée) : retour à la racine.
        state.forget_missing(|g| g != sub, |_| true);
        assert_eq!(state.current_group(root), root);
        assert_eq!(state.selected_entry(), None);

        // Seule l'entrée a disparu : le groupe reste sélectionné.
        state.select_group(sub);
        state.select_entry(e);
        state.forget_missing(|_| true, |id| id != e);
        assert_eq!((state.current_group(root), state.selected_entry()), (sub, None));
    }

    #[test]
    fn deleting_the_displayed_group_goes_back_to_root() {
        let mut state = VaultViewState::default();
        let (root, g) = (GroupId::new(), GroupId::new());
        state.select_group(g);
        state.select_entry(EntryId::new());

        state.group_deleted(g);
        assert_eq!(state.current_group(root), root);
        assert_eq!(state.selected_entry(), None);
    }
}
