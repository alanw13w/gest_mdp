//! Générateur de mots de passe.

pub struct GeneratorOptions {
    pub length: usize,
    pub lowercase: bool,
    pub uppercase: bool,
    pub digits: bool,
    pub symbols: bool,
}

impl Default for GeneratorOptions {
    fn default() -> Self {
        Self {
            length: 20,
            lowercase: true,
            uppercase: true,
            digits: true,
            symbols: true,
        }
    }
}

/// Génère un mot de passe aléatoire selon les options.
pub fn generate(options: &GeneratorOptions) -> String {
    let _ = options;
    todo!("génération pas encore implémentée")
}
