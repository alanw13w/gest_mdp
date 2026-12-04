//! État global de l'application et aiguillage entre les écrans.
//!
//! Principe : les modules `ui::*` dessinent et renvoient des *actions* ;
//! c'est ici, et seulement ici, que ces actions modifient l'état
//! (ouvrir la base, sauvegarder, copier…). L'UI ne touche jamais au disque.

use std::path::PathBuf;
use std::sync::mpsc;
use std::thread;
use std::time::Instant;

use eframe::egui;
use zeroize::Zeroizing;

use crate::clipboard::{self, CLEAR_AFTER, ClipboardTimer};
use crate::idle::{self, IdleTimer};
use crate::recent::RecentFiles;
use crate::ui::entry_editor::EditTarget;
use crate::ui::vault_view::{VaultAction, VaultViewState};
use crate::ui::toast::{ToastKind, Toasts};
use crate::ui::unsaved::{self, PendingExit};
use crate::ui::{self, unlock::UnlockAction};
use crate::vault::{Deletion, Vault, VaultError};

pub const APP_NAME: &str = "Gest MDP";

/// « Gest MDP 1.0.0 » : version lue dans Cargo.toml à la compilation.
pub fn version_text() -> String {
    format!("{APP_NAME} {}", env!("CARGO_PKG_VERSION"))
}

/// Clé sous laquelle la liste des bases récentes est sauvegardée par eframe
/// (fichier %APPDATA%\Gest MDP\data\app.ron).
const RECENT_KEY: &str = "bases_recentes";
/// Clé du thème choisi (système / clair / sombre). Il était rangé dans la
/// mémoire d'egui, qu'on n'enregistre plus : on le garde à part.
const THEME_KEY: &str = "theme";
/// Clé sous laquelle eframe range la mémoire d'egui (constante privée
/// d'eframe, recopiée ici pour pouvoir l'effacer).
const EGUI_MEMORY_KEY: &str = "egui";

/// Écran affiché.
pub enum Screen {
    /// Aucune base ouverte : choix du fichier + mot de passe maître.
    Locked(ui::unlock::UnlockForm),
    /// Base déverrouillée : arborescence, liste des entrées, édition.
    /// En `Box` : cet état est bien plus gros que le formulaire (éditeur,
    /// dialogues…), et chaque `Screen` prendrait sinon sa taille.
    Unlocked(Box<ui::vault_view::VaultViewState>),
}

pub struct GestMdpApp {
    /// Contexte egui, gardé pour lire le thème au moment d'enregistrer les
    /// réglages (`save` ne le reçoit pas).
    ctx: egui::Context,
    screen: Screen,
    /// Base actuellement ouverte (None tant que verrouillé).
    vault: Option<Vault>,
    /// Bases ouvertes récemment (chemins uniquement), sauvegardées entre
    /// deux lancements.
    recent: RecentFiles,
    /// Notification en cours (« Entrée ajoutée », erreur…), qui s'efface seule.
    toasts: Toasts,
    /// Titre actuellement affiché par la fenêtre.
    window_title: String,
    /// Question « Enregistrer les modifications ? » en cours, avec ce que
    /// l'utilisateur voulait faire (verrouiller ou fermer).
    exit_prompt: Option<PendingExit>,
    /// Échec d'enregistrement à afficher dans cette question.
    exit_prompt_error: Option<String>,
    /// La fermeture a été confirmée : ne plus l'intercepter.
    allow_close: bool,
    /// Effacement automatique du dernier secret copié.
    clipboard: ClipboardTimer,
    /// Verrouillage automatique après une période d'inactivité.
    idle: IdleTimer,
    /// Ouverture / création de base en cours dans un autre thread.
    opening: Option<Opening>,
}

impl GestMdpApp {
    /// Appelé une fois au démarrage : relit la liste des bases récentes et
    /// présélectionne la dernière utilisée.
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        ui::theme::install(&cc.egui_ctx);
        let recent: RecentFiles = cc
            .storage
            .and_then(|storage| eframe::get_value(storage, RECENT_KEY))
            .unwrap_or_default();
        if let Some(theme) = cc.storage.and_then(load_theme) {
            cc.egui_ctx.set_theme(theme);
        }

        Self {
            ctx: cc.egui_ctx.clone(),
            screen: Screen::Locked(locked_form(&recent)),
            vault: None,
            recent,
            toasts: Toasts::default(),
            window_title: APP_NAME.to_owned(),
            exit_prompt: None,
            exit_prompt_error: None,
            allow_close: false,
            clipboard: ClipboardTimer::default(),
            idle: IdleTimer::new(
                idle::timeout_from_env(std::env::var(idle::TIMEOUT_ENV_VAR).ok().as_deref()),
                Instant::now(),
            ),
            opening: None,
        }
    }

    /// Verrouille la base si l'utilisateur n'a rien fait depuis le délai.
    /// S'il reste des modifications non enregistrées, on ne les jette pas :
    /// on pose la question « Enregistrer ? » à la place.
    fn tick_idle(&mut self, ctx: &egui::Context) {
        if self.vault.is_none() || self.exit_prompt.is_some() {
            return;
        }
        let now = Instant::now();
        if !self.idle.expired(now) {
            ctx.request_repaint_after(self.idle.remaining(now));
            return;
        }
        let message = format!(
            "Verrouillée automatiquement après {} d'inactivité",
            idle::format_duration(self.idle.timeout())
        );
        if self.has_unsaved_changes() {
            self.exit_prompt = Some(PendingExit::Lock);
            self.idle.touch(now); // ne pas reposer la question à chaque image
        } else {
            self.lock();
            self.notify(message, ToastKind::Info);
        }
    }

    /// Affiche une notification brève.
    fn notify(&mut self, text: impl Into<String>, kind: ToastKind) {
        self.toasts.show(text, kind, Instant::now());
    }

    /// Base modifiée, OU entrée tapée dans l'éditeur mais pas validée :
    /// verrouiller / fermer poserait la question « Enregistrer ? ».
    fn has_unsaved_changes(&self) -> bool {
        let unsaved = self.unsaved();
        unsaved.entry_in_editor || unsaved.vault
    }

    /// Ce qui serait perdu en verrouillant / fermant maintenant.
    fn unsaved(&self) -> unsaved::Unsaved {
        unsaved::Unsaved {
            entry_in_editor: matches!(&self.screen, Screen::Unlocked(state) if state.has_pending_entry()),
            vault: self.vault.as_ref().is_some_and(Vault::is_dirty),
        }
    }

    /// Verrouille : détruire le Vault efface la clé (mot de passe maître)
    /// de la mémoire. Un secret encore dans le presse-papiers est effacé.
    fn lock(&mut self) {
        self.vault = None;
        self.screen = Screen::Locked(locked_form(&self.recent));
        self.toasts.dismiss();
        self.clear_clipboard_now();
    }

    /// Efface le presse-papiers à l'échéance, et demande à egui de se
    /// réveiller à temps (sinon il ne redessine que sur un événement).
    fn tick_clipboard(&mut self, ctx: &egui::Context) {
        let now = Instant::now();
        if let Some(secret) = self.clipboard.take_due(now)
            && matches!(clipboard::clear_if_unchanged(&secret), Ok(true))
        {
            self.notify("Presse-papiers effacé", ToastKind::Info);
        }
        if let Some(remaining) = self.clipboard.remaining(now) {
            ctx.request_repaint_after(remaining);
        }
    }

    fn clear_clipboard_now(&mut self) {
        if let Some(secret) = self.clipboard.take_now() {
            let _ = clipboard::clear_if_unchanged(&secret);
        }
    }

    /// Intercepte la fermeture de la fenêtre s'il reste des modifications
    /// non enregistrées, et pose la question à la place.
    fn intercept_close(&mut self, ctx: &egui::Context) {
        if ctx.input(|i| i.viewport().close_requested()) && !self.allow_close && self.has_unsaved_changes() {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            self.exit_prompt = Some(PendingExit::Close);
        }
    }

    /// Affiche la question « Enregistrer ? » si elle est en cours, et
    /// exécute la réponse.
    fn exit_prompt_ui(&mut self, ctx: &egui::Context) {
        let Some(pending) = self.exit_prompt else { return };
        let Some(choice) = unsaved::show(ctx, pending, self.unsaved(), self.exit_prompt_error.as_deref()) else {
            return;
        };

        let (vault, screen) = (&mut self.vault, &mut self.screen);
        let save = || match (vault, screen) {
            (Some(vault), Screen::Unlocked(state)) => save_all(vault, state),
            (Some(vault), Screen::Locked(_)) => vault.save().map_err(|e| e.to_string()),
            (None, _) => Ok(()),
        };
        match unsaved::resolve(choice, save) {
            Ok(proceed) => {
                self.exit_prompt = None;
                self.exit_prompt_error = None;
                if proceed {
                    match pending {
                        PendingExit::Lock => self.lock(),
                        PendingExit::Close => {
                            self.allow_close = true;
                            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                        }
                    }
                }
            }
            // Enregistrement raté : la question reste affichée avec l'erreur.
            Err(message) => self.exit_prompt_error = Some(message),
        }
    }
}

/// Formulaire de déverrouillage avec la dernière base utilisée déjà
/// choisie, si son fichier existe encore.
fn locked_form(recent: &RecentFiles) -> ui::unlock::UnlockForm {
    ui::unlock::UnlockForm::preselected(recent.most_recent().filter(|p| p.exists()))
}

/// Ouverture (ou création) d'une base qui tourne dans un autre thread.
///
/// Le déchiffrement passe par Argon2, volontairement lent (c'est ce qui
/// ralentit une attaque par force brute). Fait dans le thread de
/// l'interface, il figerait la fenêtre ; ici il tourne à côté, et le
/// résultat revient par un canal (`mpsc`).
struct Opening {
    result: mpsc::Receiver<Result<Vault, String>>,
    /// Texte affiché pendant l'attente.
    label: &'static str,
}

impl Opening {
    /// Lance l'opération. `notify` est appelé dans le thread à la fin, pour
    /// réveiller l'interface (qui ne redessine que sur un événement).
    fn start(path: PathBuf, password: Zeroizing<String>, create: bool, notify: impl FnOnce() + Send + 'static) -> Self {
        let (tx, rx) = mpsc::channel();
        // `move` : le thread devient propriétaire du chemin et du mot de
        // passe ; `Vault` doit être `Send` pour revenir par le canal.
        thread::spawn(move || {
            let _ = tx.send(open_or_create(path, password, create));
            notify();
        });
        let label = if create { "Création de la base…" } else { "Ouverture de la base…" };
        Self { result: rx, label }
    }

    /// Résultat s'il est arrivé (sans bloquer), `None` sinon.
    fn poll(&self) -> Option<Result<Vault, String>> {
        match self.result.try_recv() {
            Ok(result) => Some(result),
            Err(mpsc::TryRecvError::Empty) => None,
            Err(mpsc::TryRecvError::Disconnected) => Some(Err("L'ouverture a échoué de façon inattendue.".to_owned())),
        }
    }
}

/// Fonction qui réveille l'interface depuis un autre thread.
fn notify_ui(ctx: &egui::Context) -> impl FnOnce() + Send + 'static {
    let ctx = ctx.clone();
    move || ctx.request_repaint()
}

/// Ouvre ou crée une base. Le message d'erreur renvoyé est destiné à être
/// affiché sous le formulaire.
fn open_or_create(path: PathBuf, password: Zeroizing<String>, create: bool) -> Result<Vault, String> {
    if create {
        Vault::create(&path, &password).map_err(|e| format!("Impossible de créer la base : {e}."))
    } else {
        Vault::open(&path, &password).map_err(|e| format!("Impossible d'ouvrir la base : {e}."))
    }
}

/// Titre de la fenêtre : « Perso.kdbx - Gest MDP », précédé de « * » s'il
/// y a des modifications non enregistrées (convention des éditeurs).
/// Sans base ouverte : « Gest MDP ».
fn window_title(file_name: Option<&str>, dirty: bool) -> String {
    match file_name {
        Some(name) => {
            let star = if dirty { "* " } else { "" };
            format!("{star}{name} - {APP_NAME}")
        }
        None => APP_NAME.to_owned(),
    }
}

impl GestMdpApp {
    /// Met le titre de la fenêtre à jour s'il a changé (base ouverte,
    /// modifiée, enregistrée, verrouillée). Calculé à chaque image à partir
    /// de l'état réel : il ne peut pas être désynchronisé.
    fn sync_window_title(&mut self, ctx: &egui::Context) {
        let title = match &self.vault {
            Some(vault) => {
                let name = vault.path().file_name().map(|n| n.to_string_lossy());
                window_title(name.as_deref(), vault.is_dirty())
            }
            None => window_title(None, false),
        };
        if title != self.window_title {
            ctx.send_viewport_cmd(egui::ViewportCommand::Title(title.clone()));
            self.window_title = title;
        }
    }

    fn handle_vault(&mut self, action: VaultAction) {
        match action {
            VaultAction::Save => {
                if let Some(vault) = &mut self.vault {
                    match vault.save() {
                        Ok(()) => self.notify("Enregistré", ToastKind::Saved),
                        Err(e) => self.notify(format!("Erreur : {e}"), ToastKind::Error),
                    }
                }
            }
            VaultAction::ConvertToKdbx4 => {
                if let Some(vault) = &mut self.vault {
                    let result = vault.convert_to_kdbx4();
                    let (text, kind) = match &result {
                        Ok(backup) => conversion_toast(Ok(&backup.file_name().unwrap_or_default().to_string_lossy())),
                        Err(e) => conversion_toast(Err(e.to_string())),
                    };
                    self.notify(text, kind);
                }
            }
            VaultAction::Lock => {
                if self.has_unsaved_changes() {
                    self.exit_prompt = Some(PendingExit::Lock);
                } else {
                    self.lock();
                }
            }
            VaultAction::CopyToClipboard(secret) => {
                match clipboard::copy(&secret) {
                    Ok(()) => {
                        self.clipboard.start(secret, Instant::now());
                        self.notify(format!("Copié — effacé dans {} s", CLEAR_AFTER.as_secs()), ToastKind::Info);
                    }
                    Err(e) => self.notify(format!("Erreur : {e:#}"), ToastKind::Error),
                }
            }
            // Toutes les autres actions modifient la base.
            edit => {
                let (Some(vault), Screen::Unlocked(state)) = (&mut self.vault, &mut self.screen) else {
                    return;
                };
                let (message, kind) = match apply_edit(vault, state, edit) {
                    Ok(message) => {
                        let outcome = save_after_edit(vault);
                        if outcome == SaveOutcome::NeedsConversion {
                            state.offer_conversion_once(vault);
                        }
                        edit_toast(&message, outcome)
                    }
                    Err(e) => (format!("Erreur : {e}"), ToastKind::Error),
                };
                // Une suppression peut faire disparaître un sous-groupe ou une
                // entrée encore sélectionnés : on ne garde pas de sélection orpheline.
                let db = vault.db();
                state.forget_missing(|g| db.group(g).is_some(), |e| db.entry(e).is_some());
                self.notify(message, kind);
            }
        }
    }
}

/// Résultat de l'enregistrement automatique qui suit une modification.
#[derive(Debug, PartialEq)]
enum SaveOutcome {
    /// La modification n'a rien changé : rien à écrire.
    Unchanged,
    /// Écrite sur disque.
    Saved,
    /// Base KDBX 3 : rien n'est écrit avant la conversion en KDBX 4.
    NeedsConversion,
    /// L'écriture a échoué ; la modification reste en mémoire (base marquée
    /// modifiée, la question « Enregistrer ? » protège encore).
    Failed(String),
}

/// Notification après une modification : son texte (le message de la
/// modification, plus la raison si la base n'est pas enregistrée) et sa
/// nature. Une modification enregistrée garde un message court : la coche
/// de la notification dit « enregistré ».
fn edit_toast(message: &str, outcome: SaveOutcome) -> (String, ToastKind) {
    match outcome {
        SaveOutcome::Unchanged => (message.to_owned(), ToastKind::Info),
        SaveOutcome::Saved => (message.to_owned(), ToastKind::Saved),
        SaveOutcome::NeedsConversion => {
            (format!("{message} — non enregistrée : convertir d'abord en KDBX 4"), ToastKind::Warning)
        }
        SaveOutcome::Failed(e) => (format!("{message} — non enregistrée : {e}"), ToastKind::Error),
    }
}

/// Notification après une conversion en KDBX 4 : nom de l'original
/// conservé, ou raison de l'échec.
fn conversion_toast(result: Result<&str, String>) -> (String, ToastKind) {
    match result {
        Ok(backup_name) => (format!("Convertie en KDBX 4 — original : « {backup_name} »"), ToastKind::Saved),
        Err(e) => (format!("Conversion annulée : {e}"), ToastKind::Error),
    }
}

/// Enregistre la base juste après une modification, dans le fil de
/// l'interface (l'enregistrement prend ~0,3 s avec les réglages Argon2 de
/// Gest MDP).
fn save_after_edit(vault: &mut Vault) -> SaveOutcome {
    if !vault.is_dirty() {
        SaveOutcome::Unchanged
    } else if vault.old_format().is_some() {
        SaveOutcome::NeedsConversion
    } else {
        match vault.save() {
            Ok(()) => SaveOutcome::Saved,
            Err(e) => SaveOutcome::Failed(e.to_string()),
        }
    }
}

/// « Enregistrer » dans la question avant verrouillage / fermeture : valide
/// d'abord l'entrée en cours d'édition (comme le bouton Valider), puis
/// enregistre la base. Au premier échec on s'arrête et on renvoie le
/// message : la question reste affichée, rien n'est perdu.
fn save_all(vault: &mut Vault, state: &mut VaultViewState) -> Result<(), String> {
    if let Some(action) = state.submit_pending_entry()? {
        apply_edit(vault, state, action).map_err(|e| e.to_string())?;
    }
    vault.save().map_err(|e| e.to_string())
}

/// Exécute une modification de la base, met à jour la sélection en
/// conséquence et renvoie le message à afficher.
fn apply_edit(vault: &mut Vault, state: &mut VaultViewState, action: VaultAction) -> Result<String, VaultError> {
    // « Entrée » est féminin, « Groupe » masculin : l'accord change.
    let gone = |d: Deletion, feminine: bool| {
        let e = if feminine { "e" } else { "" };
        match d {
            Deletion::MovedToRecycleBin => format!("déplacé{e} dans la corbeille"),
            Deletion::Permanent => format!("supprimé{e} définitivement"),
        }
    };

    Ok(match action {
        VaultAction::SaveEntry(EditTarget::New(group), fields) => {
            let id = vault.add_entry(group, &fields)?;
            state.entry_saved(id);
            "Entrée ajoutée".to_owned()
        }
        VaultAction::SaveEntry(EditTarget::Existing(id), fields) => {
            let changed = vault.update_entry(id, &fields)?;
            state.entry_saved(id);
            if changed { "Entrée modifiée" } else { "Aucune modification" }.to_owned()
        }
        VaultAction::RestoreVersion { id, fields, date } => {
            // Comme une modification : la version actuelle part dans l'historique.
            let changed = vault.update_entry(id, &fields)?;
            state.entry_saved(id);
            if changed {
                format!("Version du {date} restaurée")
            } else {
                "Version identique à l'entrée actuelle".to_owned()
            }
        }
        VaultAction::DeleteEntry(id) => {
            let deletion = vault.delete_entry(id)?;
            state.entry_deleted(id);
            format!("Entrée {}", gone(deletion, true))
        }
        VaultAction::AddGroup { parent, name } => {
            let id = vault.add_group(parent, &name)?;
            state.select_group(id);
            format!("Groupe « {name} » créé")
        }
        VaultAction::RenameGroup { id, name } => {
            vault.rename_group(id, &name)?;
            format!("Groupe renommé en « {name} »")
        }
        VaultAction::DeleteGroup(id) => {
            let deletion = vault.delete_group(id)?;
            state.group_deleted(id);
            format!("Groupe {}", gone(deletion, false))
        }
        VaultAction::EmptyRecycleBin => {
            let count = vault.empty_recycle_bin();
            format!("Corbeille vidée ({count} élément(s) effacé(s))")
        }
        VaultAction::Save | VaultAction::ConvertToKdbx4 | VaultAction::Lock | VaultAction::CopyToClipboard(_) => {
            unreachable!("traitées par handle_vault")
        }
    })
}

impl eframe::App for GestMdpApp {
    /// Appelé avant chaque image, ET même quand la fenêtre est réduite :
    /// c'est là qu'on gère ce qui doit arriver à heure fixe (effacer le
    /// presse-papiers, verrouiller), que la fenêtre soit visible ou non.
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.tick_clipboard(ctx);
        self.tick_idle(ctx);
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.intercept_close(&ctx);
        // Toute action de l'utilisateur (souris, clavier, molette…) repousse
        // le verrouillage automatique. Fait ici et pas dans `logic` : quand
        // la fenêtre est cachée, `logic` revoit les événements de la
        // dernière image affichée.
        if ctx.input(|i| !i.events.is_empty()) {
            self.idle.touch(Instant::now());
        }


        // Écran à afficher à la prochaine image, si on doit en changer.
        // On ne peut pas remplacer `self.screen` pendant le `match`, car
        // `form` / `state` l'empruntent encore.
        let mut next_screen = None;
        let mut vault_action = None;

        match &mut self.screen {
            Screen::Locked(form) => {
                // `form` emprunte `self.screen` ; on ne touche donc ici qu'aux
                // AUTRES champs (opening, vault, recent, toasts) : Rust accepte
                // ces emprunts de champs distincts.

                // 1. Une ouverture lancée en arrière-plan est-elle terminée ?
                if let Some(result) = self.opening.as_ref().and_then(Opening::poll) {
                    self.opening = None;
                    match result {
                        Ok(vault) => {
                            // Retenue seulement après une ouverture réussie.
                            self.recent.push(vault.path());
                            self.vault = Some(vault);
                            self.toasts.dismiss();
                            self.idle.touch(Instant::now());
                            next_screen = Some(Screen::Unlocked(Default::default()));
                        }
                        Err(message) => form.fail(message),
                    }
                }

                // 2. Le formulaire (désactivé pendant une ouverture).
                let recent = &self.recent;
                let busy = self.opening.as_ref().map(|o| o.label);
                let request = egui::CentralPanel::default()
                    .show(ui, |ui| ui::unlock::show(ui, form, recent, busy))
                    .inner;

                // 3. Nouvelle demande : on lance le déchiffrement dans un thread.
                match request {
                    Some(UnlockAction::Forget(path)) => self.recent.remove(&path),
                    Some(UnlockAction::Open { path, password }) => {
                        self.opening = Some(Opening::start(path, password, false, notify_ui(&ctx)));
                    }
                    Some(UnlockAction::Create { path, password }) => {
                        self.opening = Some(Opening::start(path, password, true, notify_ui(&ctx)));
                    }
                    None => {}
                }
            }
            Screen::Unlocked(state) => {
                if let Some(vault) = &self.vault {
                    vault_action = ui::vault_view::show(ui, state, vault);
                }
            }
        }

        if let Some(screen) = next_screen {
            self.screen = screen;
        }
        if let Some(action) = vault_action {
            self.handle_vault(action);
        }

        self.exit_prompt_ui(&ctx);
        ui::toast::show(&ctx, &mut self.toasts);
        self.sync_window_title(&ctx);
    }

    /// Fermeture de l'application : ne pas laisser de secret dans le
    /// presse-papiers.
    fn on_exit(&mut self) {
        self.clear_clipboard_now();
    }

    /// Appelé par eframe à la fermeture (et toutes les 30 s) : on y
    /// sauvegarde la liste des bases récentes et le thème. Jamais de mot de
    /// passe ici.
    fn save(&mut self, storage: &mut dyn eframe::Storage) {
        let theme = self.ctx.options(|o| o.theme_preference);
        store_settings(storage, &self.recent, theme);
    }

    /// La mémoire d'egui n'est PAS enregistrée sur disque : elle contient la
    /// position du curseur de chaque champ de saisie, donc la longueur des
    /// mots de passe tapés (dont le mot de passe maître).
    fn persist_egui_memory(&self) -> bool {
        false
    }
}

/// Écrit les réglages dans le stockage d'eframe (app.ron) et y efface la
/// mémoire d'egui qu'une version précédente avait pu enregistrer.
fn store_settings(storage: &mut dyn eframe::Storage, recent: &RecentFiles, theme: egui::ThemePreference) {
    eframe::set_value(storage, RECENT_KEY, recent);
    eframe::set_value(storage, THEME_KEY, &theme);
    storage.remove_string(EGUI_MEMORY_KEY);
}

/// Thème choisi lors d'un lancement précédent, s'il y en a un.
fn load_theme(storage: &dyn eframe::Storage) -> Option<egui::ThemePreference> {
    eframe::get_value(storage, THEME_KEY)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::toast::ToastKind;

    #[test]
    fn saved_edit_toast_is_short() {
        assert_eq!(edit_toast("Entrée ajoutée", SaveOutcome::Saved), ("Entrée ajoutée".to_owned(), ToastKind::Saved));
    }

    #[test]
    fn conversion_needed_toast_is_a_warning() {
        let (text, kind) = edit_toast("Groupe « A » créé", SaveOutcome::NeedsConversion);
        assert_eq!(kind, ToastKind::Warning);
        assert!(text.contains("non enregistrée") && text.contains("KDBX 4"), "{text}");
    }

    #[test]
    fn failed_save_toast_is_an_error_with_its_reason() {
        let (text, kind) = edit_toast("Entrée modifiée", SaveOutcome::Failed("disque plein".into()));
        assert_eq!((text.as_str(), kind), ("Entrée modifiée — non enregistrée : disque plein", ToastKind::Error));
    }

    #[test]
    fn unchanged_toast_is_info() {
        assert_eq!(edit_toast("Aucune modification", SaveOutcome::Unchanged), ("Aucune modification".to_owned(), ToastKind::Info));
    }

    /// « Conversion annulée : … » ne commence pas par « Erreur » : avant la
    /// 1.2.0 il passait pour une simple information.
    #[test]
    fn failed_conversion_is_an_error_toast() {
        let (text, kind) = conversion_toast(Err("relecture différente".to_owned()));
        assert_eq!((text.as_str(), kind), ("Conversion annulée : relecture différente", ToastKind::Error));
        let (text, kind) = conversion_toast(Ok("base (KDBX 3).kdbx"));
        assert_eq!(kind, ToastKind::Saved);
        assert!(text.contains("KDBX 4") && text.contains("base (KDBX 3).kdbx"), "{text}");
    }

    use crate::ui::entry_editor::EntryEditor;
    use eframe::Storage as _;
    use std::path::Path;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::time::Duration;

    fn fixture() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/donnees/keepassxc.kdbx")
    }

    /// Attend la fin d'une ouverture en arrière-plan (10 s maximum).
    fn wait(opening: &Opening) -> Result<Vault, String> {
        for _ in 0..1000 {
            if let Some(result) = opening.poll() {
                return result;
            }
            thread::sleep(Duration::from_millis(10));
        }
        panic!("l'ouverture n'a pas abouti en 10 s");
    }

    /// Copie de tests/donnees/test.kdbx (KDBX 4) dans un dossier temporaire.
    fn kdbx4_copy(dir: &Path) -> Vault {
        let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/donnees/test.kdbx");
        let path = dir.join("test.kdbx");
        std::fs::copy(source, &path).unwrap();
        Vault::open(&path, "Pa$$w0rd").unwrap()
    }

    fn editing_new_entry(vault: &Vault, title: &str, username: &str) -> VaultViewState {
        let mut state = VaultViewState::default();
        let mut editor = EntryEditor::new_entry(vault.root_id());
        editor.fields.title = title.into();
        editor.fields.username = username.into();
        state.open_editor(editor);
        state
    }

    #[test]
    fn save_all_writes_the_entry_being_edited() {
        let dir = tempfile::tempdir().unwrap();
        let mut vault = kdbx4_copy(dir.path());
        let mut state = editing_new_entry(&vault, "Pas encore validée", "bob");

        assert_eq!(save_all(&mut vault, &mut state), Ok(()));
        assert!(!state.is_editing(), "l'éditeur est fermé, l'entrée sélectionnée");
        assert!(!vault.is_dirty());

        let reopened = Vault::open(vault.path(), "Pa$$w0rd").unwrap();
        let found = reopened.search("Pas encore validée");
        assert_eq!(found.len(), 1, "l'entrée est dans le fichier");
    }

    #[test]
    fn save_all_refuses_an_invalid_entry_and_writes_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let mut vault = kdbx4_copy(dir.path());
        let before = std::fs::read(vault.path()).unwrap();
        let mut state = editing_new_entry(&vault, "", "bob");

        let error = save_all(&mut vault, &mut state).unwrap_err();
        assert!(error.contains("titre est obligatoire"), "{error}");
        assert!(state.is_editing(), "la saisie est gardée");
        assert!(!vault.is_dirty());
        assert_eq!(std::fs::read(vault.path()).unwrap(), before, "fichier intact");
    }

    #[test]
    fn restoring_a_version_keeps_the_current_one_in_history() {
        let dir = tempfile::tempdir().unwrap();
        let mut vault = kdbx4_copy(dir.path());
        let id = vault.search("adobe")[0].entry.id;
        let mut state = VaultViewState::default();

        let mut changed = crate::vault::EntryFields::from(&vault.entry_details(id).unwrap());
        changed.password = Zeroizing::new("nouveau".into());
        vault.update_entry(id, &changed).unwrap();
        let old = vault.entry_history(id).remove(0);
        assert_eq!(old.fields.password.as_str(), "1234");

        let action = VaultAction::RestoreVersion { id, fields: old.fields, date: "01.12.2026 à 09:00".into() };
        let message = apply_edit(&mut vault, &mut state, action).unwrap();
        assert_eq!(message, "Version du 01.12.2026 à 09:00 restaurée");
        assert_eq!(vault.entry_details(id).unwrap().password.as_str(), "1234");

        let passwords: Vec<String> = vault.entry_history(id).iter().map(|v| v.fields.password.to_string()).collect();
        assert_eq!(passwords, ["nouveau", "1234"], "rien n'est perdu");
        assert!(vault.is_dirty());
    }

    #[test]
    fn restoring_an_identical_version_changes_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let mut vault = kdbx4_copy(dir.path());
        let id = vault.search("adobe")[0].entry.id;
        let same = crate::vault::EntryFields::from(&vault.entry_details(id).unwrap());

        let action = VaultAction::RestoreVersion { id, fields: same, date: "hier".into() };
        let message = apply_edit(&mut vault, &mut VaultViewState::default(), action).unwrap();
        assert_eq!(message, "Version identique à l'entrée actuelle");
        assert!(vault.entry_history(id).is_empty());
        assert!(!vault.is_dirty());
    }

    #[test]
    fn save_all_without_editor_just_saves() {
        let dir = tempfile::tempdir().unwrap();
        let mut vault = kdbx4_copy(dir.path());
        vault.add_group(vault.root_id(), "Nouveau").unwrap();
        let mut state = VaultViewState::default();

        assert_eq!(save_all(&mut vault, &mut state), Ok(()));
        assert!(!vault.is_dirty());
    }

    #[test]
    fn save_after_edit_writes_the_change_to_disk() {
        let dir = tempfile::tempdir().unwrap();
        let mut vault = kdbx4_copy(dir.path());
        let id = vault.add_group(vault.root_id(), "Auto").unwrap();

        assert_eq!(save_after_edit(&mut vault), SaveOutcome::Saved);
        assert!(!vault.is_dirty());
        let reopened = Vault::open(vault.path(), "Pa$$w0rd").unwrap();
        assert_eq!(reopened.group_name(id).as_deref(), Some("Auto"));
    }

    #[test]
    fn save_after_edit_writes_nothing_when_nothing_changed() {
        let dir = tempfile::tempdir().unwrap();
        let mut vault = kdbx4_copy(dir.path());
        let before = std::fs::read(vault.path()).unwrap();
        let id = vault.search("adobe")[0].entry.id;
        let same = crate::vault::EntryFields::from(&vault.entry_details(id).unwrap());
        let action = VaultAction::SaveEntry(EditTarget::Existing(id), same);
        apply_edit(&mut vault, &mut VaultViewState::default(), action).unwrap();

        assert_eq!(save_after_edit(&mut vault), SaveOutcome::Unchanged);
        assert_eq!(std::fs::read(vault.path()).unwrap(), before);
    }

    #[test]
    fn save_after_edit_reports_a_failed_write() {
        let dir = tempfile::tempdir().unwrap();
        let mut vault = kdbx4_copy(dir.path());
        // Un dossier à la place du fichier temporaire : l'écriture échoue.
        std::fs::create_dir(dir.path().join("test.kdbx.tmp")).unwrap();
        vault.add_group(vault.root_id(), "Bloqué").unwrap();

        assert!(matches!(save_after_edit(&mut vault), SaveOutcome::Failed(_)));
        assert!(vault.is_dirty(), "la modification reste en mémoire");
    }

    #[test]
    fn save_after_edit_does_not_write_a_kdbx3_database() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("ancienne.kdbx");
        std::fs::copy(fixture(), &path).unwrap();
        let before = std::fs::read(&path).unwrap();
        let mut vault = Vault::open(&path, "test").unwrap();
        vault.add_group(vault.root_id(), "Nouveau").unwrap();

        assert_eq!(save_after_edit(&mut vault), SaveOutcome::NeedsConversion);
        assert!(vault.is_dirty());
        assert_eq!(std::fs::read(&path).unwrap(), before);
    }

    #[test]
    fn background_opening_returns_the_vault_and_wakes_the_ui() {
        let woken = Arc::new(AtomicBool::new(false));
        let flag = Arc::clone(&woken);
        let opening = Opening::start(fixture(), Zeroizing::new("test".into()), false, move || {
            flag.store(true, Ordering::SeqCst);
        });
        assert_eq!(opening.label, "Ouverture de la base…");

        let vault = wait(&opening).expect("base ouverte");
        assert!(vault.group_tree().children.iter().any(|g| g.name == "Internet"));
        assert!(woken.load(Ordering::SeqCst), "l'interface doit être réveillée");
    }

    #[test]
    fn background_opening_reports_wrong_password() {
        let opening = Opening::start(fixture(), Zeroizing::new("faux".into()), false, || {});
        let message = wait(&opening).err().expect("doit échouer");
        assert!(message.contains("mot de passe incorrect"), "{message}");
    }

    /// Stockage en mémoire, à la place du fichier app.ron.
    #[derive(Default)]
    struct FakeStorage(std::collections::HashMap<String, String>);

    impl eframe::Storage for FakeStorage {
        fn get_string(&self, key: &str) -> Option<String> {
            self.0.get(key).cloned()
        }
        fn set_string(&mut self, key: &str, value: String) {
            self.0.insert(key.to_owned(), value);
        }
        fn remove_string(&mut self, key: &str) {
            self.0.remove(key);
        }
        fn flush(&mut self) {}
    }

    /// La mémoire d'egui contient la position du curseur de chaque champ :
    /// pour un mot de passe, c'est sa longueur. Elle ne doit plus rester
    /// dans app.ron, même écrite par une version précédente.
    #[test]
    fn settings_drop_egui_memory_and_keep_theme_and_recent() {
        let mut storage = FakeStorage::default();
        storage.set_string(EGUI_MEMORY_KEY, "(cursor:(index:8))".into());
        let mut recent = RecentFiles::default();
        recent.push(Path::new("C:/bases/perso.kdbx"));

        store_settings(&mut storage, &recent, egui::ThemePreference::Light);

        assert!(storage.get_string(EGUI_MEMORY_KEY).is_none(), "mémoire d'egui effacée");
        assert_eq!(load_theme(&storage), Some(egui::ThemePreference::Light));
        let reloaded: RecentFiles = eframe::get_value(&storage, RECENT_KEY).unwrap();
        assert_eq!(reloaded, recent);
    }

    #[test]
    fn version_comes_from_cargo_toml() {
        assert_eq!(version_text(), "Gest MDP 1.1.0");
    }

    #[test]
    fn window_title_shows_file_and_unsaved_marker() {
        assert_eq!(window_title(None, false), "Gest MDP");
        assert_eq!(window_title(Some("Perso.kdbx"), false), "Perso.kdbx - Gest MDP");
        assert_eq!(window_title(Some("Perso.kdbx"), true), "* Perso.kdbx - Gest MDP");
    }
}
