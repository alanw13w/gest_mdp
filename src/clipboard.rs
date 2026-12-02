//! Copie d'un secret dans le presse-papiers système.

use anyhow::Result;

pub fn copy(text: &str) -> Result<()> {
    let mut clipboard = arboard::Clipboard::new()?;
    clipboard.set_text(text.to_owned())?;
    // TODO : effacer automatiquement le presse-papiers après N secondes.
    Ok(())
}
