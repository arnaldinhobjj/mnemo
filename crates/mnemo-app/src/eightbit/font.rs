//! Two pixel fonts for 8-bit videos: 5 × 7 for titles and captions, 3 × 5 for small labels.
//! Capitals only, like the small screens they come from; accents are drawn above the letter.

/// A letter: its rows from the top, each row's pixels as bits (the leftmost is the highest).
type Glyph<const H: usize> = (char, [u8; H]);

/// 5 pixels wide, 7 high.
#[rustfmt::skip]
const BIG: [Glyph<7>; 69] = [
    ('A', [0b01110, 0b10001, 0b10001, 0b11111, 0b10001, 0b10001, 0b10001]),
    ('B', [0b11110, 0b10001, 0b10001, 0b11110, 0b10001, 0b10001, 0b11110]),
    ('C', [0b01111, 0b10000, 0b10000, 0b10000, 0b10000, 0b10000, 0b01111]),
    ('D', [0b11110, 0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b11110]),
    ('E', [0b11111, 0b10000, 0b10000, 0b11110, 0b10000, 0b10000, 0b11111]),
    ('F', [0b11111, 0b10000, 0b10000, 0b11110, 0b10000, 0b10000, 0b10000]),
    ('G', [0b01111, 0b10000, 0b10000, 0b10011, 0b10001, 0b10001, 0b01111]),
    ('H', [0b10001, 0b10001, 0b10001, 0b11111, 0b10001, 0b10001, 0b10001]),
    ('I', [0b11111, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b11111]),
    ('J', [0b00111, 0b00010, 0b00010, 0b00010, 0b00010, 0b10010, 0b01100]),
    ('K', [0b10001, 0b10010, 0b10100, 0b11000, 0b10100, 0b10010, 0b10001]),
    ('L', [0b10000, 0b10000, 0b10000, 0b10000, 0b10000, 0b10000, 0b11111]),
    ('M', [0b10001, 0b11011, 0b10101, 0b10101, 0b10001, 0b10001, 0b10001]),
    ('N', [0b10001, 0b11001, 0b10101, 0b10101, 0b10011, 0b10001, 0b10001]),
    ('O', [0b01110, 0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b01110]),
    ('P', [0b11110, 0b10001, 0b10001, 0b11110, 0b10000, 0b10000, 0b10000]),
    ('Q', [0b01110, 0b10001, 0b10001, 0b10001, 0b10101, 0b10010, 0b01101]),
    ('R', [0b11110, 0b10001, 0b10001, 0b11110, 0b10100, 0b10010, 0b10001]),
    ('S', [0b01111, 0b10000, 0b10000, 0b01110, 0b00001, 0b00001, 0b11110]),
    ('T', [0b11111, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100]),
    ('U', [0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b01110]),
    ('V', [0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b01010, 0b00100]),
    ('W', [0b10001, 0b10001, 0b10001, 0b10101, 0b10101, 0b11011, 0b10001]),
    ('X', [0b10001, 0b10001, 0b01010, 0b00100, 0b01010, 0b10001, 0b10001]),
    ('Y', [0b10001, 0b10001, 0b01010, 0b00100, 0b00100, 0b00100, 0b00100]),
    ('Z', [0b11111, 0b00001, 0b00010, 0b00100, 0b01000, 0b10000, 0b11111]),
    ('0', [0b01110, 0b10001, 0b10011, 0b10101, 0b11001, 0b10001, 0b01110]),
    ('1', [0b00100, 0b01100, 0b00100, 0b00100, 0b00100, 0b00100, 0b01110]),
    ('2', [0b01110, 0b10001, 0b00001, 0b00010, 0b00100, 0b01000, 0b11111]),
    ('3', [0b11110, 0b00001, 0b00001, 0b01110, 0b00001, 0b00001, 0b11110]),
    ('4', [0b00010, 0b00110, 0b01010, 0b10010, 0b11111, 0b00010, 0b00010]),
    ('5', [0b11111, 0b10000, 0b11110, 0b00001, 0b00001, 0b10001, 0b01110]),
    ('6', [0b01110, 0b10000, 0b10000, 0b11110, 0b10001, 0b10001, 0b01110]),
    ('7', [0b11111, 0b00001, 0b00010, 0b00100, 0b01000, 0b01000, 0b01000]),
    ('8', [0b01110, 0b10001, 0b10001, 0b01110, 0b10001, 0b10001, 0b01110]),
    ('9', [0b01110, 0b10001, 0b10001, 0b01111, 0b00001, 0b00001, 0b01110]),
    ('.', [0b00000, 0b00000, 0b00000, 0b00000, 0b00000, 0b01100, 0b01100]),
    (',', [0b00000, 0b00000, 0b00000, 0b00000, 0b00100, 0b00100, 0b01000]),
    (':', [0b00000, 0b00100, 0b00100, 0b00000, 0b00100, 0b00100, 0b00000]),
    (';', [0b00000, 0b00100, 0b00100, 0b00000, 0b00100, 0b00100, 0b01000]),
    ('!', [0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b00000, 0b00100]),
    ('?', [0b01110, 0b10001, 0b00001, 0b00010, 0b00100, 0b00000, 0b00100]),
    ('\'', [0b00100, 0b00100, 0b01000, 0b00000, 0b00000, 0b00000, 0b00000]),
    ('"', [0b01010, 0b01010, 0b00000, 0b00000, 0b00000, 0b00000, 0b00000]),
    ('-', [0b00000, 0b00000, 0b00000, 0b01110, 0b00000, 0b00000, 0b00000]),
    ('+', [0b00000, 0b00100, 0b00100, 0b11111, 0b00100, 0b00100, 0b00000]),
    ('=', [0b00000, 0b00000, 0b11111, 0b00000, 0b11111, 0b00000, 0b00000]),
    ('/', [0b00001, 0b00010, 0b00010, 0b00100, 0b01000, 0b01000, 0b10000]),
    ('(', [0b00010, 0b00100, 0b01000, 0b01000, 0b01000, 0b00100, 0b00010]),
    (')', [0b01000, 0b00100, 0b00010, 0b00010, 0b00010, 0b00100, 0b01000]),
    ('%', [0b11001, 0b11001, 0b00010, 0b00100, 0b01000, 0b10011, 0b10011]),
    ('&', [0b01100, 0b10010, 0b10100, 0b01000, 0b10101, 0b10010, 0b01101]),
    ('*', [0b00000, 0b10101, 0b01110, 0b11111, 0b01110, 0b10101, 0b00000]),
    ('<', [0b00010, 0b00100, 0b01000, 0b10000, 0b01000, 0b00100, 0b00010]),
    ('>', [0b01000, 0b00100, 0b00010, 0b00001, 0b00010, 0b00100, 0b01000]),
    ('°', [0b01100, 0b10010, 0b01100, 0b00000, 0b00000, 0b00000, 0b00000]),
    ('→', [0b00000, 0b00100, 0b00010, 0b11111, 0b00010, 0b00100, 0b00000]),
    ('←', [0b00000, 0b00100, 0b01000, 0b11111, 0b01000, 0b00100, 0b00000]),
    ('×', [0b00000, 0b10001, 0b01010, 0b00100, 0b01010, 0b10001, 0b00000]),
    ('÷', [0b00000, 0b00100, 0b00000, 0b11111, 0b00000, 0b00100, 0b00000]),
    ('~', [0b00000, 0b00000, 0b01001, 0b10110, 0b00000, 0b00000, 0b00000]),
    ('^', [0b00100, 0b01010, 0b10001, 0b00000, 0b00000, 0b00000, 0b00000]),
    ('#', [0b01010, 0b01010, 0b11111, 0b01010, 0b11111, 0b01010, 0b01010]),
    ('$', [0b00100, 0b01111, 0b10100, 0b01110, 0b00101, 0b11110, 0b00100]),
    ('£', [0b00110, 0b01001, 0b01000, 0b11100, 0b01000, 0b01000, 0b11111]),
    ('€', [0b00111, 0b01000, 0b11110, 0b01000, 0b11110, 0b01000, 0b00111]),
    ('²', [0b11000, 0b00100, 0b01000, 0b11100, 0b00000, 0b00000, 0b00000]),
    ('³', [0b11000, 0b01100, 0b00100, 0b11000, 0b00000, 0b00000, 0b00000]),
    ('_', [0b00000, 0b00000, 0b00000, 0b00000, 0b00000, 0b00000, 0b11111]),
];

/// 3 pixels wide, 5 high.
#[rustfmt::skip]
const SMALL: [Glyph<5>; 69] = [
    ('A', [0b010, 0b101, 0b111, 0b101, 0b101]),
    ('B', [0b110, 0b101, 0b110, 0b101, 0b110]),
    ('C', [0b011, 0b100, 0b100, 0b100, 0b011]),
    ('D', [0b110, 0b101, 0b101, 0b101, 0b110]),
    ('E', [0b111, 0b100, 0b110, 0b100, 0b111]),
    ('F', [0b111, 0b100, 0b110, 0b100, 0b100]),
    ('G', [0b011, 0b100, 0b101, 0b101, 0b011]),
    ('H', [0b101, 0b101, 0b111, 0b101, 0b101]),
    ('I', [0b111, 0b010, 0b010, 0b010, 0b111]),
    ('J', [0b001, 0b001, 0b001, 0b101, 0b010]),
    ('K', [0b101, 0b101, 0b110, 0b101, 0b101]),
    ('L', [0b100, 0b100, 0b100, 0b100, 0b111]),
    ('M', [0b101, 0b111, 0b111, 0b101, 0b101]),
    ('N', [0b110, 0b101, 0b101, 0b101, 0b101]),
    ('O', [0b111, 0b101, 0b101, 0b101, 0b111]),
    ('P', [0b110, 0b101, 0b110, 0b100, 0b100]),
    ('Q', [0b010, 0b101, 0b101, 0b110, 0b011]),
    ('R', [0b110, 0b101, 0b110, 0b101, 0b101]),
    ('S', [0b011, 0b100, 0b010, 0b001, 0b110]),
    ('T', [0b111, 0b010, 0b010, 0b010, 0b010]),
    ('U', [0b101, 0b101, 0b101, 0b101, 0b111]),
    ('V', [0b101, 0b101, 0b101, 0b101, 0b010]),
    ('W', [0b101, 0b101, 0b111, 0b111, 0b101]),
    ('X', [0b101, 0b101, 0b010, 0b101, 0b101]),
    ('Y', [0b101, 0b101, 0b010, 0b010, 0b010]),
    ('Z', [0b111, 0b001, 0b010, 0b100, 0b111]),
    ('0', [0b111, 0b101, 0b101, 0b101, 0b111]),
    ('1', [0b010, 0b110, 0b010, 0b010, 0b111]),
    ('2', [0b110, 0b001, 0b010, 0b100, 0b111]),
    ('3', [0b110, 0b001, 0b010, 0b001, 0b110]),
    ('4', [0b101, 0b101, 0b111, 0b001, 0b001]),
    ('5', [0b111, 0b100, 0b110, 0b001, 0b110]),
    ('6', [0b011, 0b100, 0b111, 0b101, 0b111]),
    ('7', [0b111, 0b001, 0b010, 0b010, 0b010]),
    ('8', [0b111, 0b101, 0b111, 0b101, 0b111]),
    ('9', [0b111, 0b101, 0b111, 0b001, 0b110]),
    ('.', [0b000, 0b000, 0b000, 0b000, 0b010]),
    (',', [0b000, 0b000, 0b000, 0b010, 0b100]),
    (':', [0b000, 0b010, 0b000, 0b010, 0b000]),
    (';', [0b000, 0b010, 0b000, 0b010, 0b100]),
    ('!', [0b010, 0b010, 0b010, 0b000, 0b010]),
    ('?', [0b110, 0b001, 0b010, 0b000, 0b010]),
    ('\'', [0b010, 0b010, 0b000, 0b000, 0b000]),
    ('"', [0b101, 0b101, 0b000, 0b000, 0b000]),
    ('-', [0b000, 0b000, 0b111, 0b000, 0b000]),
    ('+', [0b000, 0b010, 0b111, 0b010, 0b000]),
    ('=', [0b000, 0b111, 0b000, 0b111, 0b000]),
    ('/', [0b001, 0b001, 0b010, 0b100, 0b100]),
    ('(', [0b001, 0b010, 0b010, 0b010, 0b001]),
    (')', [0b100, 0b010, 0b010, 0b010, 0b100]),
    ('%', [0b101, 0b001, 0b010, 0b100, 0b101]),
    ('&', [0b010, 0b101, 0b010, 0b101, 0b011]),
    ('*', [0b101, 0b010, 0b111, 0b010, 0b101]),
    ('<', [0b001, 0b010, 0b100, 0b010, 0b001]),
    ('>', [0b100, 0b010, 0b001, 0b010, 0b100]),
    ('°', [0b110, 0b110, 0b000, 0b000, 0b000]),
    ('→', [0b010, 0b001, 0b111, 0b001, 0b010]),
    ('←', [0b010, 0b100, 0b111, 0b100, 0b010]),
    ('×', [0b000, 0b101, 0b010, 0b101, 0b000]),
    ('÷', [0b010, 0b000, 0b111, 0b000, 0b010]),
    ('~', [0b000, 0b011, 0b110, 0b000, 0b000]),
    ('^', [0b010, 0b101, 0b000, 0b000, 0b000]),
    ('#', [0b101, 0b111, 0b101, 0b111, 0b101]),
    ('$', [0b011, 0b110, 0b010, 0b011, 0b110]),
    ('£', [0b011, 0b010, 0b111, 0b010, 0b111]),
    ('€', [0b011, 0b110, 0b100, 0b110, 0b011]),
    ('²', [0b110, 0b010, 0b011, 0b000, 0b000]),
    ('³', [0b110, 0b011, 0b110, 0b000, 0b000]),
    ('_', [0b000, 0b000, 0b000, 0b000, 0b111]),
];

/// Which of the two fonts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Font {
    Big,
    Small,
}

/// A mark drawn on a letter.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Accent {
    Acute,
    Grave,
    Hat,
    Tilde,
    Dots,
    Ring,
    Cedilla,
}

impl Font {
    pub fn width(self) -> i32 {
        match self {
            Font::Big => 5,
            Font::Small => 3,
        }
    }

    pub fn height(self) -> i32 {
        match self {
            Font::Big => 7,
            Font::Small => 5,
        }
    }

    /// From one letter to the next.
    pub fn advance(self) -> i32 {
        self.width() + 1
    }

    /// How wide `text` is, in pixels.
    pub fn measure(self, text: &str) -> i32 {
        (letters(text).count() as i32 * self.advance() - 1).max(0)
    }

    fn row(self, c: char, row: i32) -> u8 {
        fn find<const H: usize>(font: &[Glyph<H>], c: char, row: i32) -> Option<u8> {
            let (_, rows) = font.iter().find(|(g, _)| *g == c)?;
            rows.get(usize::try_from(row).ok()?).copied()
        }
        match self {
            Font::Big => find(&BIG, c, row),
            Font::Small => find(&SMALL, c, row),
        }
        .unwrap_or(0)
    }

    /// Calls `dot(x, y)` for every lit pixel of `text`, from its top left corner (accents
    /// sit just above, so `y` can be -2).
    pub fn draw(self, text: &str, mut dot: impl FnMut(i32, i32)) {
        for (i, (c, accent)) in letters(text).enumerate() {
            let x0 = i as i32 * self.advance();
            for y in 0..self.height() {
                let bits = self.row(c, y);
                for x in 0..self.width() {
                    if bits >> (self.width() - 1 - x) & 1 == 1 {
                        dot(x0 + x, y);
                    }
                }
            }
            let m = x0 + self.width() / 2;
            let marks: &[(i32, i32)] = match accent {
                None => &[],
                Some(Accent::Acute) => &[(0, -1), (1, -2)],
                Some(Accent::Grave) => &[(0, -1), (-1, -2)],
                Some(Accent::Hat) => &[(-1, -1), (0, -2), (1, -1)],
                Some(Accent::Tilde) => &[(-1, -1), (0, -2), (1, -1), (2, -2)],
                Some(Accent::Dots) => &[(-1, -2), (1, -2)],
                Some(Accent::Ring) => &[(0, -2), (0, -1)],
                Some(Accent::Cedilla) => &[(0, 7), (-1, 8)],
            };
            for (dx, dy) in marks {
                let dy = if *dy > 0 { dy - 7 + self.height() } else { *dy };
                dot(m + dx, dy);
            }
        }
    }
}

/// The letters of `text` as the fonts have them. Anything they can't draw (another
/// alphabet, an emoji) is left out.
fn letters(text: &str) -> impl Iterator<Item = (char, Option<Accent>)> + '_ {
    text.chars().flat_map(char::to_uppercase).filter_map(plain)
}

/// Whether the fonts can draw most of `text`.
pub fn can_draw(text: &str) -> bool {
    let all = text.chars().filter(|c| c.is_alphanumeric()).count();
    let drawn = letters(text).filter(|(c, _)| c.is_alphanumeric()).count();
    all == 0 || drawn * 10 >= all * 9
}

fn plain(c: char) -> Option<(char, Option<Accent>)> {
    use Accent::*;
    let (c, a) = match c {
        'Á' => ('A', Some(Acute)),
        'À' => ('A', Some(Grave)),
        'Â' => ('A', Some(Hat)),
        'Ã' => ('A', Some(Tilde)),
        'Ä' => ('A', Some(Dots)),
        'Å' => ('A', Some(Ring)),
        'Ç' => ('C', Some(Cedilla)),
        'É' => ('E', Some(Acute)),
        'È' => ('E', Some(Grave)),
        'Ê' => ('E', Some(Hat)),
        'Ë' => ('E', Some(Dots)),
        'Í' => ('I', Some(Acute)),
        'Ì' => ('I', Some(Grave)),
        'Î' => ('I', Some(Hat)),
        'Ï' => ('I', Some(Dots)),
        'Ñ' => ('N', Some(Tilde)),
        'Ó' => ('O', Some(Acute)),
        'Ò' => ('O', Some(Grave)),
        'Ô' => ('O', Some(Hat)),
        'Õ' => ('O', Some(Tilde)),
        'Ö' => ('O', Some(Dots)),
        'Ú' => ('U', Some(Acute)),
        'Ù' => ('U', Some(Grave)),
        'Û' => ('U', Some(Hat)),
        'Ü' => ('U', Some(Dots)),
        '‘' | '’' | '`' => ('\'', None),
        '“' | '”' | '«' | '»' => ('"', None),
        '–' | '—' | '−' | '‑' => ('-', None),
        '·' | '•' => ('.', None),
        '₀'..='₉' => (char::from(b'0' + (c as u32 - '₀' as u32) as u8), None),
        c if c.is_whitespace() => (' ', None),
        c => (c, None),
    };
    (c == ' ' || BIG.iter().any(|(g, _)| *g == c)).then_some((c, a))
}

/// `text` in lines at most `width` pixels wide, broken between words (a word wider than a
/// line keeps its own line).
pub fn wrap(text: &str, font: Font, width: i32) -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();
    for word in text.split_whitespace() {
        match lines.last_mut() {
            Some(l) if font.measure(l) + font.measure(word) + 2 * font.advance() <= width + 1 => {
                l.push(' ');
                l.push_str(word);
            }
            _ => lines.push(word.to_string()),
        }
    }
    lines
}

/// [`wrap`] in as few lines, but of about the same length: no word left alone on the last.
pub fn balance(text: &str, font: Font, width: i32) -> Vec<String> {
    let lines = wrap(text, font, width);
    let mut best = lines.clone();
    for narrower in (font.advance()..width).rev() {
        let next = wrap(text, font, narrower);
        if next.len() > lines.len() || next.iter().any(|l| font.measure(l) > narrower) {
            break;
        }
        best = next;
    }
    best
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn measures_wraps_and_draws() {
        assert_eq!(Font::Big.measure("AB"), 11);
        assert_eq!(Font::Small.measure("ab"), 7);
        let lines = wrap("the cause is tilt, not distance", Font::Big, 100);
        assert_eq!(lines, ["the cause is", "tilt, not", "distance"]);
        assert!(lines.iter().all(|l| Font::Big.measure(l) <= 100));
        let text = "light covers a kilometre in a tiny fraction of time";
        assert_eq!(wrap(text, Font::Big, 290)[1], "time");
        let even = balance(text, Font::Big, 290);
        assert_eq!(even.len(), 2);
        assert!(even[1].len() > 15, "{even:?}");
        let mut n = 0;
        Font::Big.draw("I", |x, y| {
            assert!((0..5).contains(&x) && (0..7).contains(&y));
            n += 1;
        });
        assert_eq!(n, 15);
    }

    #[test]
    fn accents_are_drawn_and_other_alphabets_are_noticed() {
        let mut above = false;
        Font::Big.draw("ã", |_, y| above |= y < 0);
        assert!(above);
        assert!(can_draw("Por que há estações? CO₂ → 3°C"));
        assert!(!can_draw("วิทยาศาสตร์"));
    }
}
