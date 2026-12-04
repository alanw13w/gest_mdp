//! Icône de l'application (fenêtre et barre des tâches), dessinée par le
//! code : pas de fichier image à embarquer ni de dépendance en plus.
//!
//! Un cadenas violet sur un carré noir aux coins arrondis. Chaque pixel est
//! échantillonné 4 × 4 fois pour lisser les bords (anticrénelage).

use eframe::egui::IconData;

/// Couleurs de l'identité visuelle (voir ui/theme.rs) : cadenas violet
/// sur fond noir.
const BACKGROUND: [u8; 3] = [0x00, 0x00, 0x00];
const LOCK: [u8; 3] = [0x9B, 0x7B, 0xF7];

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

/// Tailles rangées dans `assets/gest_mdp.ico` (Explorateur, menu Démarrer,
/// bureau, assistant d'installation).
#[cfg(test)]
pub const ICO_SIZES: [u32; 6] = [16, 24, 32, 48, 64, 256];

/// Fichier .ico (format Windows) contenant l'icône à chaque taille.
///
/// Chaque image est un bitmap 32 bits (BGRA, lignes de bas en haut, suivi
/// d'un masque « AND » tout à zéro : c'est l'alpha qui fait la transparence).
/// Sert à régénérer `assets/gest_mdp.ico` (test ignoré `export_ico`) ; un
/// test vérifie que le fichier versionné est toujours à jour.
#[cfg(test)]
pub fn ico_file(sizes: &[u32]) -> Vec<u8> {
    let images: Vec<Vec<u8>> = sizes
        .iter()
        .map(|&size| {
            let icon = app_icon(size);
            let mask_row = size.div_ceil(32) * 4; // 1 bit par pixel, lignes de 4 octets
            let mut bmp = Vec::new();
            // BITMAPINFOHEADER : hauteur doublée (image + masque), convention .ico.
            for v in [40, size, size * 2] {
                bmp.extend_from_slice(&v.to_le_bytes());
            }
            bmp.extend_from_slice(&1u16.to_le_bytes()); // plans
            bmp.extend_from_slice(&32u16.to_le_bytes()); // bits par pixel
            bmp.extend_from_slice(&[0; 24]); // pas de compression, tailles et palette par défaut
            for y in (0..size).rev() {
                for x in 0..size {
                    let i = ((y * size + x) * 4) as usize;
                    let [r, g, b, a] = icon.rgba[i..i + 4] else { unreachable!() };
                    bmp.extend_from_slice(&[b, g, r, a]);
                }
            }
            bmp.resize(bmp.len() + (mask_row * size) as usize, 0);
            bmp
        })
        .collect();

    let count = sizes.len() as u16;
    let mut ico = Vec::new();
    for v in [0u16, 1, count] {
        // réservé, type 1 = icône, nombre d'images
        ico.extend_from_slice(&v.to_le_bytes());
    }
    let mut offset = 6 + 16 * sizes.len() as u32;
    for (&size, bmp) in sizes.iter().zip(&images) {
        let side = if size >= 256 { 0 } else { size as u8 }; // 0 veut dire 256
        ico.extend_from_slice(&[side, side, 0, 0]); // largeur, hauteur, palette, réservé
        ico.extend_from_slice(&1u16.to_le_bytes());
        ico.extend_from_slice(&32u16.to_le_bytes());
        ico.extend_from_slice(&(bmp.len() as u32).to_le_bytes());
        ico.extend_from_slice(&offset.to_le_bytes());
        offset += bmp.len() as u32;
    }
    for bmp in images {
        ico.extend_from_slice(&bmp);
    }
    ico
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pixel(icon: &IconData, x: u32, y: u32) -> [u8; 4] {
        let i = ((y * icon.width + x) * 4) as usize;
        icon.rgba[i..i + 4].try_into().unwrap()
    }

    #[test]
    fn logo_is_violet_on_black() {
        assert_eq!(BACKGROUND, [0x00, 0x00, 0x00]);
        assert_eq!(LOCK, [0x9B, 0x7B, 0xF7]);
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

        let [r, g, b, a] = pixel(&icon, 5, 32); // bord gauche : fond noir
        assert_eq!(([r, g, b], a), (BACKGROUND, 255));

        let [r, g, b, _] = pixel(&icon, 20, 50); // corps du cadenas : violet
        assert_eq!([r, g, b], LOCK);

        let [r, g, b, _] = pixel(&icon, 32, 38); // trou de la serrure : noir
        assert_eq!([r, g, b], BACKGROUND);
    }

    fn u16_at(data: &[u8], i: usize) -> u16 {
        u16::from_le_bytes([data[i], data[i + 1]])
    }

    fn u32_at(data: &[u8], i: usize) -> u32 {
        u32::from_le_bytes(data[i..i + 4].try_into().unwrap())
    }

    #[test]
    fn ico_file_lists_every_size_with_its_bitmap() {
        let ico = ico_file(&[16, 256]);
        assert_eq!((u16_at(&ico, 0), u16_at(&ico, 2), u16_at(&ico, 4)), (0, 1, 2));

        // Entrée 16 px, puis 256 px (écrit 0).
        assert_eq!(&ico[6..8], &[16, 16]);
        assert_eq!(&ico[22..24], &[0, 0]);

        for (entry, size) in [(6, 16u32), (22, 256)] {
            let (len, offset) = (u32_at(&ico, entry + 8) as usize, u32_at(&ico, entry + 12) as usize);
            let bmp = &ico[offset..offset + len];
            assert_eq!(u32_at(bmp, 4), size, "largeur");
            assert_eq!(u32_at(bmp, 8), size * 2, "hauteur doublée");
            assert_eq!(u16_at(bmp, 14), 32, "32 bits");
            let mask = size.div_ceil(32) * 4 * size;
            assert_eq!(len as u32, 40 + size * size * 4 + mask);
        }
        let last = (u32_at(&ico, 22 + 12) + u32_at(&ico, 22 + 8)) as usize;
        assert_eq!(last, ico.len(), "rien après la dernière image");
    }

    #[test]
    fn ico_pixels_are_bgra_bottom_up() {
        let size = 32;
        let icon = app_icon(size);
        let ico = ico_file(&[size]);
        let pixels = u32_at(&ico, 18) as usize + 40;
        // Premier pixel du fichier = coin bas gauche de l'image.
        let [r, g, b, a] = pixel(&icon, 0, size - 1);
        assert_eq!(&ico[pixels..pixels + 4], &[b, g, r, a]);
        // Un pixel du cadenas, ligne 20 depuis le haut.
        let (x, y) = (10, 20);
        let [r, g, b, a] = pixel(&icon, x, y);
        let i = pixels + (((size - 1 - y) * size + x) * 4) as usize;
        assert_eq!(&ico[i..i + 4], &[b, g, r, a]);
    }

    fn ico_path() -> std::path::PathBuf {
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/gest_mdp.ico")
    }

    /// Si l'icône change, régénérer le fichier :
    /// cargo test -- --ignored export_ico
    #[test]
    #[ignore]
    fn export_ico() {
        std::fs::write(ico_path(), ico_file(&ICO_SIZES)).unwrap();
    }

    #[test]
    fn versioned_ico_matches_the_drawn_icon() {
        let on_disk = std::fs::read(ico_path()).expect("assets/gest_mdp.ico manquant : cargo test -- --ignored export_ico");
        assert!(on_disk == ico_file(&ICO_SIZES), "assets/gest_mdp.ico périmé : cargo test -- --ignored export_ico");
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
