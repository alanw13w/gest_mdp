//! Générateur de mots de passe.
//!
//! Logique pure : aucune dépendance à l'interface. Le hasard vient d'un
//! générateur CRYPTOGRAPHIQUE (`rand::rng()`, réinitialisé régulièrement
//! depuis le système) ; un générateur ordinaire serait prévisible.

use rand::CryptoRng;
use rand::seq::{IndexedRandom, SliceRandom};
use zeroize::Zeroizing;

pub const LOWERCASE: &str = "abcdefghijklmnopqrstuvwxyz";
pub const UPPERCASE: &str = "ABCDEFGHIJKLMNOPQRSTUVWXYZ";
pub const DIGITS: &str = "0123456789";
/// Symboles acceptés partout : pas d'espace, de guillemets, d'apostrophe,
/// d'accent grave ni de barre oblique inverse (souvent refusés ou mal
/// échappés par les sites).
pub const SYMBOLS: &str = "!#$%&()*+,-./:;<=>?@[]^_{|}~";
/// Caractères faciles à confondre à l'œil (0/O, 1/l/I/|).
pub const AMBIGUOUS: &str = "0O1lI|";

/// Longueurs proposées dans l'interface.
pub const MIN_LENGTH: usize = 4;
pub const MAX_LENGTH: usize = 128;

#[derive(Debug, Clone, PartialEq)]
pub struct GeneratorOptions {
    pub length: usize,
    pub lowercase: bool,
    pub uppercase: bool,
    pub digits: bool,
    pub symbols: bool,
    pub exclude_ambiguous: bool,
}

impl Default for GeneratorOptions {
    fn default() -> Self {
        Self {
            length: 20,
            lowercase: true,
            uppercase: true,
            digits: true,
            symbols: true,
            exclude_ambiguous: false,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum GeneratorError {
    #[error("choisissez au moins un type de caractères")]
    NoCharacterClass,
    #[error("longueur trop courte pour contenir un caractère de chaque type choisi")]
    TooShort,
}

impl GeneratorOptions {
    /// Les classes de caractères cochées, sans les caractères ambigus si
    /// demandé. Une classe vidée par ce filtre est ignorée.
    pub fn classes(&self) -> Vec<Vec<char>> {
        [
            (self.lowercase, LOWERCASE),
            (self.uppercase, UPPERCASE),
            (self.digits, DIGITS),
            (self.symbols, SYMBOLS),
        ]
        .into_iter()
        .filter(|(selected, _)| *selected)
        .map(|(_, chars)| {
            chars
                .chars()
                .filter(|c| !(self.exclude_ambiguous && AMBIGUOUS.contains(*c)))
                .collect::<Vec<char>>()
        })
        .filter(|class| !class.is_empty())
        .collect()
    }

    /// Entropie approximative en bits : longueur × log2(taille de
    /// l'alphabet). C'est la difficulté d'une attaque par force brute
    /// (chaque bit double le nombre d'essais).
    pub fn entropy_bits(&self) -> f64 {
        let alphabet: usize = self.classes().iter().map(Vec::len).sum();
        if alphabet == 0 {
            return 0.0;
        }
        self.length as f64 * (alphabet as f64).log2()
    }
}

/// Appréciation de la robustesse, d'après l'entropie.
pub fn strength_label(bits: f64) -> &'static str {
    match bits {
        b if b < 50.0 => "faible",
        b if b < 80.0 => "moyen",
        b if b < 100.0 => "fort",
        _ => "très fort",
    }
}

/// Génère un mot de passe avec le générateur cryptographique du système.
pub fn generate(options: &GeneratorOptions) -> Result<Zeroizing<String>, GeneratorError> {
    generate_with(options, &mut rand::rng())
}

/// Génère un mot de passe avec le générateur `rng` fourni (les tests
/// passent un générateur initialisé avec une graine fixe).
///
/// Méthode :
///   1. un caractère tiré dans CHAQUE classe cochée (garantie demandée par
///      beaucoup de sites : « au moins un chiffre, une majuscule… ») ;
///   2. le reste tiré dans l'alphabet complet ;
///   3. mélange, pour que ces caractères imposés ne soient pas toujours
///      au début.
pub fn generate_with<R: CryptoRng + ?Sized>(
    options: &GeneratorOptions,
    rng: &mut R,
) -> Result<Zeroizing<String>, GeneratorError> {
    let classes = options.classes();
    if classes.is_empty() {
        return Err(GeneratorError::NoCharacterClass);
    }
    if options.length < classes.len() {
        return Err(GeneratorError::TooShort);
    }
    let alphabet: Vec<char> = classes.concat();

    // Zeroizing : ce tampon contient le futur mot de passe, il est effacé
    // de la mémoire quand on n'en a plus besoin.
    let mut chars: Zeroizing<Vec<char>> = Zeroizing::new(Vec::with_capacity(options.length));
    for class in &classes {
        chars.push(*class.choose(rng).expect("classe non vide"));
    }
    while chars.len() < options.length {
        chars.push(*alphabet.choose(rng).expect("alphabet non vide"));
    }
    chars.shuffle(rng);

    Ok(Zeroizing::new(chars.iter().collect()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use rand::SeedableRng;
    use rand::rngs::StdRng;

    fn rng() -> StdRng {
        StdRng::seed_from_u64(42)
    }

    fn only(lowercase: bool, uppercase: bool, digits: bool, symbols: bool) -> GeneratorOptions {
        GeneratorOptions { length: 16, lowercase, uppercase, digits, symbols, exclude_ambiguous: false }
    }

    #[test]
    fn generated_password_has_requested_length() {
        let mut rng = rng();
        for length in [4, 5, 20, 64, MAX_LENGTH] {
            let options = GeneratorOptions { length, ..Default::default() };
            let password = generate_with(&options, &mut rng).unwrap();
            assert_eq!(password.chars().count(), length);
        }
    }

    #[test]
    fn every_selected_class_is_present() {
        // Même avec la longueur minimale (4 = une par classe), sur beaucoup
        // de tirages.
        let mut rng = rng();
        let options = GeneratorOptions { length: 4, ..Default::default() };
        for _ in 0..500 {
            let p = generate_with(&options, &mut rng).unwrap();
            assert!(p.chars().any(|c| LOWERCASE.contains(c)), "{}", p.as_str());
            assert!(p.chars().any(|c| UPPERCASE.contains(c)), "{}", p.as_str());
            assert!(p.chars().any(|c| DIGITS.contains(c)), "{}", p.as_str());
            assert!(p.chars().any(|c| SYMBOLS.contains(c)), "{}", p.as_str());
        }
    }

    #[test]
    fn unselected_classes_never_appear() {
        let mut rng = rng();
        let options = only(false, false, true, false);
        for _ in 0..100 {
            let p = generate_with(&options, &mut rng).unwrap();
            assert!(p.chars().all(|c| c.is_ascii_digit()), "{}", p.as_str());
        }
    }

    #[test]
    fn ambiguous_characters_can_be_excluded() {
        let mut rng = rng();
        let options = GeneratorOptions { length: MAX_LENGTH, exclude_ambiguous: true, ..Default::default() };
        for _ in 0..50 {
            let p = generate_with(&options, &mut rng).unwrap();
            assert!(!p.chars().any(|c| AMBIGUOUS.contains(c)), "{}", p.as_str());
        }
    }

    #[test]
    fn impossible_options_are_rejected() {
        let mut rng = rng();
        let none = only(false, false, false, false);
        assert_eq!(generate_with(&none, &mut rng).err(), Some(GeneratorError::NoCharacterClass));

        let too_short = GeneratorOptions { length: 3, ..Default::default() }; // 4 classes
        assert_eq!(generate_with(&too_short, &mut rng).err(), Some(GeneratorError::TooShort));
    }

    /// Pas de biais grossier : chaque chiffre sort à peu près aussi souvent
    /// que les autres (10 000 tirages, ~1 000 attendus par chiffre).
    #[test]
    fn characters_are_roughly_uniform() {
        let mut rng = rng();
        let options = GeneratorOptions { length: 100, ..only(false, false, true, false) };
        let mut counts = [0usize; 10];
        for _ in 0..100 {
            for c in generate_with(&options, &mut rng).unwrap().chars() {
                counts[c.to_digit(10).unwrap() as usize] += 1;
            }
        }
        for (digit, count) in counts.iter().enumerate() {
            assert!((850..=1150).contains(count), "chiffre {digit} : {count} fois");
        }
    }

    #[test]
    fn two_passwords_differ() {
        let options = GeneratorOptions::default();
        let a = generate(&options).unwrap();
        let b = generate(&options).unwrap();
        assert_ne!(a.as_str(), b.as_str());
    }

    #[test]
    fn entropy_matches_alphabet_size() {
        // 20 caractères parmi 26+26+10+28 = 90 -> 20 × log2(90) ≈ 129,8 bits
        let bits = GeneratorOptions::default().entropy_bits();
        assert!((bits - 20.0 * 90f64.log2()).abs() < 1e-9);
        assert_eq!(SYMBOLS.chars().count(), 28);

        // Que des chiffres, 4 caractères : 4 × log2(10) ≈ 13,3 bits
        let pin = GeneratorOptions { length: 4, ..only(false, false, true, false) };
        assert!((pin.entropy_bits() - 4.0 * 10f64.log2()).abs() < 1e-9);

        assert_eq!(only(false, false, false, false).entropy_bits(), 0.0);
    }

    #[test]
    fn strength_labels() {
        assert_eq!(strength_label(13.3), "faible");
        assert_eq!(strength_label(60.0), "moyen");
        assert_eq!(strength_label(90.0), "fort");
        assert_eq!(strength_label(129.8), "très fort");
    }

    /// Garde-fou : les textes affichés ne doivent pas contenir de
    /// caractères mal encodés (« Ã© » au lieu de « é »).
    #[test]
    fn labels_are_valid_french() {
        assert!(!strength_label(200.0).contains('Ã'));
        assert!(!GeneratorError::NoCharacterClass.to_string().contains('Ã'));
    }
}
