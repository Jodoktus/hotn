//! A 5x7 pixel font made in code: A-Z, 0-9, common punctuation and Polish letters, drawn as capitals.
use crate::gfx::TEX_SIZE as S;
use std::sync::OnceLock;

/// Texture layer that [`crate::mesh::Ui`] uses for plain colour. It has to be all white.
pub const WHITE: u32 = 0;
/// Texture layer that [`crate::mesh::Ui`] uses for text.
pub const FONT: u32 = 1;
/// Texture layer with a round, soft glow, for [`Frame::glow`](crate::gfx::Frame::glow) and other sprites.
pub const HALO: u32 = 2;
/// Your own textures start at this layer.
pub const COUNT: usize = 3;

/// Width of a letter with the gap after it, in pixels.
pub const GLYPH_W: usize = 6;
/// Height of a letter, with room for marks above and below.
pub const GLYPH_H: usize = 11;
/// How many letters are next to each other in the font texture.
pub const GLYPH_COLS: usize = S / GLYPH_W;

/// The layers that come with hotn, in order. [`crate::gfx::Gfx::load_textures`] puts them before yours. For
/// [`crate::gfx::Gfx::set_textures`], append your own.
pub fn textures() -> Vec<Vec<u8>> {
    vec![vec![255; S * S * 4], font(), halo()]
}

const LETTERS: &[(char, [u8; 7])] = &[
    ('A', [0x0E, 0x11, 0x11, 0x1F, 0x11, 0x11, 0x11]), ('B', [0x1E, 0x11, 0x11, 0x1E, 0x11, 0x11, 0x1E]),
    ('C', [0x0E, 0x11, 0x10, 0x10, 0x10, 0x11, 0x0E]), ('D', [0x1E, 0x11, 0x11, 0x11, 0x11, 0x11, 0x1E]),
    ('E', [0x1F, 0x10, 0x10, 0x1E, 0x10, 0x10, 0x1F]), ('F', [0x1F, 0x10, 0x10, 0x1E, 0x10, 0x10, 0x10]),
    ('G', [0x0E, 0x11, 0x10, 0x17, 0x11, 0x11, 0x0F]), ('H', [0x11, 0x11, 0x11, 0x1F, 0x11, 0x11, 0x11]),
    ('I', [0x0E, 0x04, 0x04, 0x04, 0x04, 0x04, 0x0E]), ('J', [0x07, 0x02, 0x02, 0x02, 0x02, 0x12, 0x0C]),
    ('K', [0x11, 0x12, 0x14, 0x18, 0x14, 0x12, 0x11]), ('L', [0x10, 0x10, 0x10, 0x10, 0x10, 0x10, 0x1F]),
    ('M', [0x11, 0x1B, 0x15, 0x15, 0x11, 0x11, 0x11]), ('N', [0x11, 0x19, 0x15, 0x13, 0x11, 0x11, 0x11]),
    ('O', [0x0E, 0x11, 0x11, 0x11, 0x11, 0x11, 0x0E]), ('P', [0x1E, 0x11, 0x11, 0x1E, 0x10, 0x10, 0x10]),
    ('Q', [0x0E, 0x11, 0x11, 0x11, 0x15, 0x12, 0x0D]), ('R', [0x1E, 0x11, 0x11, 0x1E, 0x14, 0x12, 0x11]),
    ('S', [0x0F, 0x10, 0x10, 0x0E, 0x01, 0x01, 0x1E]), ('T', [0x1F, 0x04, 0x04, 0x04, 0x04, 0x04, 0x04]),
    ('U', [0x11, 0x11, 0x11, 0x11, 0x11, 0x11, 0x0E]), ('V', [0x11, 0x11, 0x11, 0x11, 0x11, 0x0A, 0x04]),
    ('W', [0x11, 0x11, 0x11, 0x15, 0x15, 0x15, 0x0A]), ('X', [0x11, 0x11, 0x0A, 0x04, 0x0A, 0x11, 0x11]),
    ('Y', [0x11, 0x11, 0x0A, 0x04, 0x04, 0x04, 0x04]), ('Z', [0x1F, 0x01, 0x02, 0x04, 0x08, 0x10, 0x1F]),
    ('0', [0x0E, 0x11, 0x13, 0x15, 0x19, 0x11, 0x0E]), ('1', [0x04, 0x0C, 0x04, 0x04, 0x04, 0x04, 0x0E]),
    ('2', [0x0E, 0x11, 0x01, 0x02, 0x04, 0x08, 0x1F]), ('3', [0x1F, 0x02, 0x04, 0x02, 0x01, 0x11, 0x0E]),
    ('4', [0x02, 0x06, 0x0A, 0x12, 0x1F, 0x02, 0x02]), ('5', [0x1F, 0x10, 0x1E, 0x01, 0x01, 0x11, 0x0E]),
    ('6', [0x06, 0x08, 0x10, 0x1E, 0x11, 0x11, 0x0E]), ('7', [0x1F, 0x01, 0x02, 0x04, 0x08, 0x08, 0x08]),
    ('8', [0x0E, 0x11, 0x11, 0x0E, 0x11, 0x11, 0x0E]), ('9', [0x0E, 0x11, 0x11, 0x0F, 0x01, 0x02, 0x0C]),
    ('.', [0, 0, 0, 0, 0, 0x0C, 0x0C]), (',', [0, 0, 0, 0, 0x0C, 0x04, 0x08]), ('!', [4, 4, 4, 4, 4, 0, 4]),
    ('?', [0x0E, 0x11, 0x01, 0x02, 0x04, 0, 0x04]), (':', [0, 0x0C, 0x0C, 0, 0x0C, 0x0C, 0]),
    (';', [0, 0x0C, 0x0C, 0, 0x0C, 0x04, 0x08]), ('-', [0, 0, 0, 0x1F, 0, 0, 0]), ('_', [0, 0, 0, 0, 0, 0, 0x1F]),
    ('+', [0, 4, 4, 0x1F, 4, 4, 0]), ('/', [0, 1, 2, 4, 8, 0x10, 0]), ('\\', [0, 0x10, 8, 4, 2, 1, 0]),
    ('(', [2, 4, 8, 8, 8, 4, 2]), (')', [8, 4, 2, 2, 2, 4, 8]), ('[', [0x0E, 8, 8, 8, 8, 8, 0x0E]),
    (']', [0x0E, 2, 2, 2, 2, 2, 0x0E]), ('<', [2, 4, 8, 0x10, 8, 4, 2]), ('>', [8, 4, 2, 1, 2, 4, 8]),
    ('=', [0, 0, 0x1F, 0, 0x1F, 0, 0]), ('\'', [4, 4, 8, 0, 0, 0, 0]), ('"', [0x0A, 0x0A, 0x0A, 0, 0, 0, 0]),
    ('%', [0x18, 0x19, 2, 4, 8, 0x13, 3]), ('*', [0, 4, 0x15, 0x0E, 0x15, 4, 0]), ('#', [0x0A, 0x0A, 0x1F, 0x0A, 0x1F, 0x0A, 0x0A]),
    ('|', [4; 7]), ('~', [0, 0, 8, 0x15, 2, 0, 0]), ('&', [0x0C, 0x12, 0x14, 8, 0x15, 0x12, 0x0D]),
    ('^', [4, 0x0A, 0x11, 0, 0, 0, 0]), ('$', [4, 0x0F, 0x14, 0x0E, 5, 0x1E, 4]), ('@', [0x0E, 0x11, 1, 0x0D, 0x15, 0x15, 0x0E]),
    ('█', [0x1F; 7]), ('▒', [0x15, 0x0A, 0x15, 0x0A, 0x15, 0x0A, 0x15]),
    ('Ą', [0; 7]), ('Ć', [0; 7]), ('Ę', [0; 7]), ('Ł', [0; 7]), ('Ń', [0; 7]), ('Ó', [0; 7]), ('Ś', [0; 7]),
    ('Ź', [0; 7]), ('Ż', [0; 7]),
];

/// Where a character sits in the font texture. Lower case is drawn as capitals.
pub fn glyph(c: char) -> Option<(usize, usize)> {
    let c = match c {
        '–' | '—' => '-',
        '’' | '‘' | '`' => '\'',
        '“' | '”' | '„' => '"',
        c => c.to_uppercase().next().unwrap_or(c),
    };
    if c == ' ' {
        return None;
    }
    let i = LETTERS.iter().position(|l| l.0 == c).or_else(|| LETTERS.iter().position(|l| l.0 == '?'))?;
    Some((i % GLYPH_COLS * GLYPH_W, i / GLYPH_COLS * GLYPH_H))
}

/// The same as `glyph` for the characters up to Polish, as the left and top edge in a texture that goes from 0 to 1.
pub(crate) fn corners() -> &'static [Option<(f32, f32)>; 0x180] {
    static ALL: OnceLock<[Option<(f32, f32)>; 0x180]> = OnceLock::new();
    ALL.get_or_init(|| std::array::from_fn(|c| char::from_u32(c as u32).and_then(corner)))
}

pub(crate) fn corner(c: char) -> Option<(f32, f32)> {
    glyph(c).map(|(u, v)| (u as f32 / S as f32, v as f32 / S as f32))
}

fn halo() -> Vec<u8> {
    crate::texture::paint(|x, y| {
        let middle = S as f32 / 2.0 - 0.5;
        let v = (1.0 - (x as f32 - middle).hypot(y as f32 - middle) / (middle + 0.5)).max(0.0);
        [255, 255, 255, (v * v * v * 255.0) as u8]
    })
}

/// The font as a texture layer.
fn font() -> Vec<u8> {
    let mut out = vec![0; S * S * 4];
    let mut dot = |x: usize, y: usize| out[(y * S + x) * 4..][..4].fill(255);
    for (ch, rows) in LETTERS {
        let (x0, y0) = glyph(*ch).unwrap();
        let base = "ACELNOSZZ".chars().zip("ĄĆĘŁŃÓŚŹŻ".chars()).find(|(_, p)| p == ch).map(|b| b.0);
        let rows = match base {
            Some(b) => LETTERS.iter().find(|l| l.0 == b).unwrap().1,
            None => *rows,
        };
        for (y, r) in rows.iter().enumerate() {
            for x in 0..5 {
                if r & (0x10 >> x) != 0 {
                    dot(x0 + x, y0 + 2 + y);
                }
            }
        }
        let marks: &[(usize, usize)] = match ch {
            'Ą' | 'Ę' => &[(3, 9), (4, 10)],
            'Ć' | 'Ń' | 'Ó' | 'Ś' | 'Ź' => &[(3, 0), (2, 1)],
            'Ż' => &[(2, 0)],
            'Ł' => &[(1, 6), (2, 5), (3, 4)],
            _ => &[],
        };
        for (x, y) in marks {
            dot(x0 + x, y0 + y);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_texture_has_the_right_size() {
        let t = textures();
        assert_eq!(t.len(), COUNT);
        assert!(t.iter().all(|t| t.len() == S * S * 4));
    }

    #[test]
    fn font_fits_and_covers_polish() {
        for c in "ABCXYZ0189ąćęłńóśźż.,!?".chars() {
            let (x, y) = glyph(c).unwrap();
            assert!(x + GLYPH_W <= S && y + GLYPH_H <= S);
        }
        assert_ne!(glyph('Ł'), glyph('?'));
        assert_eq!(glyph(' '), None);
    }
}
