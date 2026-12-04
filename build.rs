//! Script exécuté par Cargo avant la compilation.
//!
//! Sous Windows, il intègre au .exe une ressource contenant l'icône
//! (`assets/gest_mdp.ico`) et les informations de version : l'Explorateur,
//! le menu Démarrer et « Propriétés > Détails » affichent alors le cadenas
//! et « Gest MDP » avec son numéro de version au lieu de l'icône par défaut.

fn main() {
    println!("cargo:rerun-if-changed=assets/gest_mdp.ico");

    // `cfg!(windows)` dirait si le *script* tourne sous Windows ; c'est la
    // cible de la compilation qui compte.
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        #[cfg(windows)]
        {
            let mut res = winresource::WindowsResource::new();
            res.set_icon("assets/gest_mdp.ico")
                .set("ProductName", "Gest MDP")
                .set("FileDescription", "Gest MDP - gestionnaire de mots de passe KeePass")
                .set("LegalCopyright", "Projet de découverte en Rust");
            res.compile().expect("impossible d'intégrer l'icône au .exe (rc.exe du SDK Windows introuvable ?)");
        }
    }
}
