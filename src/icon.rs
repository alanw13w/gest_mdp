//! Icône de l'application (fenêtre et barre des tâches), dessinée par le
//! code : pas de fichier image à embarquer ni de dépendance en plus.
//!
//! Un cadenas laiton sur un carré ardoise aux coins arrondis. Chaque pixel est
//! échantillonné 4 × 4 fois pour lisser les bords (anticrénelage).

use eframe::egui::IconData;

/// Couleurs de l'identité visuelle (voir ui/theme.rs) : cadenas laiton
/// sur fond ardoise.
const BACKGROUND: [u8; 3] = [0x1F, 0x31, 0x34];
const LOCK: [u8; 3] = [0xD9, 0xAE, 0x52];

/// Ce qui se trouve au point (x, y), coordonnées de 0 à 1 (y vers le bas).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Paint {
    Transparent,
    Background,
    Lock,
}

fn paint_at(x: f32, y: f32) -> Paint {
    if !in_rounded_rect(x, y, 0.0, 0.0, 1.0, 1.0, 0.2) {
        return Paint::Transparent;
    }
    // Trou de la serrure : un rond et une fente, couleur du fond.
    let keyhole = dist(x, y, 0.5, 0.6) < 0.06 || (x - 0.5).abs() < 0.025 && (0.6..0.72).contains(&y);
    // Corps du cadenas.
    let body = in_rounded_rect(x, y, 0.24, 0.45, 0.76, 0.84, 0.06);
    // Anse : un anneau, moitié haute seulement.
    let d = dist(x, y, 0.5, 0.45);
    let shackle = y <= 0.47 && (0.13..0.21).contains(&d);

    if (body && !keyhole) || shackle { Paint::Lock } else { Paint::Background }
}

fn dist(x: f32, y: f32, cx: f32, cy: f32) -> f32 {
    ((x - cx).powi(2) + (y - cy).powi(2)).sqrt()
}

/// Le point est-il dans le rectangle (x0, y0)-(x1, y1) aux coins de rayon r ?
fn in_rounded_rect(x: f32, y: f32, x0: f32, y0: f32, x1: f32, y1: f32, r: f32) -> bool {
    // Distance au rectangle intérieur (réduit de r de chaque côté).
    let dx = (x0 + r - x).max(x - (x1 - r)).max(0.0);
    let dy = (y0 + r - y).max(y - (y1 - r)).max(0.0);
    x >= x0 && x <= x1 && y >= y0 && y <= y1 && dx * dx + dy * dy <= r * r
}

/// Icône de `size` × `size` pixels, au format RGBA attendu par eframe.
pub fn app_icon(size: u32) -> IconData {
    const SAMPLES: u32 = 4; // 4 × 4 échantillons par pixel
    let mut rgba = Vec::with_capacity((size * size * 4) as usize);

    for py in 0..size {
        for px in 0..size {
            // Proportion de chaque peinture dans le pixel.
            let (mut lock, mut background) = (0u32, 0u32);
            for sy in 0..SAMPLES {
                for sx in 0..SAMPLES {
                    let x = (px as f32 + (sx as f32 + 0.5) / SAMPLES as f32) / size as f32;
                    let y = (py as f32 + (sy as f32 + 0.5) / SAMPLES as f32) / size as f32;
                    match paint_at(x, y) {
                        Paint::Lock => lock += 1,
                        Paint::Background => background += 1,
                        Paint::Transparent => {}
                    }
                }
            }
            let covered = lock + background;
            if covered == 0 {
                rgba.extend_from_slice(&[0, 0, 0, 0]);
                continue;
            }
            // Mélange fond / cadenas selon leur proportion, opacité selon la
            // part couverte (bords arrondis lissés).
            for c in 0..3 {
                let mixed = (LOCK[c] as u32 * lock + BACKGROUND[c] as u32 * background) / covered;
                rgba.push(mixed as u8);
            }
            rgba.push((255 * covered / (SAMPLES * SAMPLES)) as u8);
        }
    }

    IconData { rgba, width: size, height: size }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pixel(icon: &IconData, x: u32, y: u32) -> [u8; 4] {
        let i = ((y * icon.width + x) * 4) as usize;
        icon.rgba[i..i + 4].try_into().unwrap()
    }

    #[test]
    fn icon_has_the_requested_size() {
        let icon = app_icon(64);
        assert_eq!((icon.width, icon.height), (64, 64));
        assert_eq!(icon.rgba.len(), 64 * 64 * 4);
    }

    #[test]
    fn corners_are_transparent_and_shapes_have_the_right_colors() {
        let icon = app_icon(64);
        assert_eq!(pixel(&icon, 0, 0)[3], 0, "coin arrondi transparent");
        assert_eq!(pixel(&icon, 63, 63)[3], 0);

        let [r, g, b, a] = pixel(&icon, 5, 32); // bord gauche : fond bleu
        assert_eq!(([r, g, b], a), (BACKGROUND, 255));

        let [r, g, b, _] = pixel(&icon, 20, 50); // corps du cadenas : blanc
        assert_eq!([r, g, b], LOCK);

        let [r, g, b, _] = pixel(&icon, 32, 38); // trou de la serrure : bleu
        assert_eq!([r, g, b], BACKGROUND);
    }

    #[test]
    fn shapes_in_normalized_coordinates() {
        assert_eq!(paint_at(0.01, 0.01), Paint::Transparent);
        assert_eq!(paint_at(0.5, 0.95), Paint::Background);
        assert_eq!(paint_at(0.3, 0.8), Paint::Lock); // corps
        assert_eq!(paint_at(0.5, 0.28), Paint::Lock); // haut de l'anse
        assert_eq!(paint_at(0.5, 0.45), Paint::Background); // dans l'anse
    }
}
