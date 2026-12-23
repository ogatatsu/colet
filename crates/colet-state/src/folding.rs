//! Letters taken as the same when a column is narrowed: those Everything takes as the same with its
//! settings as they come, so that a word finds the same names in a folder as in the search results.
//! Asked of Everything 1.5 itself, as its documentation tells of case and accents alone. Of what it takes
//! as the same, the Chinese characters written in two ways (`国` and `國`) are told apart here on purpose, and
//! letters rare in names, as those of phonetic scripts, are left as they are.
use std::ops::Range;

use unicode_normalization::char::{decompose_canonical, decompose_compatible, is_combining_mark};

/// A name as it is compared: its letters folded, and where in the name each came from.
#[derive(Default)]
pub(super) struct Compared {
    letters: Vec<char>,
    /// The bytes of the name each letter stands for: one that folds into two gives them the same, and the
    /// marks left out after a letter go with it.
    from: Vec<Range<usize>>,
}

impl Compared {
    pub fn new(name: &str) -> Self {
        let mut folded = Self { letters: Vec::with_capacity(name.len()), from: Vec::with_capacity(name.len()) };
        for (at, c) in name.char_indices() {
            let (before, end) = (folded.letters.len(), at + c.len_utf8());
            fold(c, |letter| folded.letters.push(letter));
            if folded.letters.len() > before {
                folded.from.resize(folded.letters.len(), at..end);
            } else if let Some(last) = folded.from.last().cloned() {
                for from in folded.from.iter_mut().rev().take_while(|from| **from == last) {
                    from.end = end;
                }
            }
        }
        folded
    }

    /// Where the already folded `needle` stands, each time it does, added to `ranges` as bytes of the name:
    /// letters found in part are marked whole.
    pub fn find(&self, needle: &[char], ranges: &mut Vec<Range<usize>>) {
        let mut i = 0;
        while !needle.is_empty() && i + needle.len() <= self.letters.len() {
            if self.letters[i..].starts_with(needle) {
                let last = i + needle.len() - 1;
                ranges.push(self.from[i].start..self.from[last].end);
                i += needle.len();
            } else {
                i += 1;
            }
        }
    }
}

/// The letters `text` is compared by: none, when it holds only marks that are left out.
pub(super) fn folded(text: &str) -> Vec<char> {
    let mut letters = Vec::new();
    text.chars().for_each(|c| fold(c, |letter| letters.push(letter)));
    letters
}

/// Gives `put` each letter `c` is compared as: none for a mark on the letter before it.
fn fold(c: char, mut put: impl FnMut(char)) {
    match c {
        _ if c.is_ascii() => put(c.to_ascii_lowercase()),
        // Neither folds into anything else: most of a Japanese, Chinese or Korean name. Hangul would come
        // apart into its parts.
        '\u{4E00}'..='\u{9FFF}' | '\u{AC00}'..='\u{D7A3}' => put(c),
        // The voiced sound marks on their own, which otherwise come apart into a space and a mark.
        '\u{309B}' | '\u{309C}' => {}
        _ if compatible(c) => decompose_compatible(c, |part| fold_part(part, &mut put)),
        _ => decompose_canonical(c, |part| fold_part(part, &mut put)),
    }
}

/// Whether `c` is taken as what it is another form of, a full-width, raised, circled or joined one. Others,
/// as `㈱`, `㌔` and `Ⅳ`, Everything tells apart from what they are made of.
fn compatible(c: char) -> bool {
    matches!(c,
        '\u{A0}' | 'ª' | '²' | '³' | 'µ' | '¹' | 'º'
        | '\u{132}' | '\u{133}' | '\u{17F}' | '\u{1C4}'..='\u{1CC}' | '\u{1F1}'..='\u{1F3}'
        | '\u{2000}'..='\u{200A}' | '\u{202F}' | '\u{205F}' | '\u{3000}'
        | '\u{2070}'..='\u{209C}' | '\u{2460}'..='\u{2468}' | '\u{24B6}'..='\u{24EA}'
        | '\u{3131}'..='\u{318E}' | '\u{FB00}'..='\u{FB06}' | '\u{FE50}'..='\u{FE6B}' | '\u{FF01}'..='\u{FFE2}' | '\u{FFE4}'..='\u{FFEE}')
}

/// [`fold`], for what a letter came apart into.
fn fold_part(c: char, put: &mut impl FnMut(char)) {
    let same = match c {
        // Marks above the BMP, which pick a form of the character before them, Everything does not leave out.
        '\u{AD}' | '\u{200B}'..='\u{200F}' | '\u{202A}'..='\u{202E}' | '\u{2060}'..='\u{206F}' | '\u{FEFF}' => return,
        _ if c <= '\u{FFFF}' && is_combining_mark(c) => return,
        'ß' | 'ẞ' => "ss",
        'æ' | 'Æ' => "ae",
        'œ' | 'Œ' => "oe",
        'þ' | 'Þ' => "th",
        'ø' | 'Ø' => "o",
        'đ' | 'Đ' | 'ð' | 'Ð' => "d",
        'ħ' | 'Ħ' => "h",
        'ı' => "i",
        'ł' | 'Ł' => "l",
        'ŋ' | 'Ŋ' | 'ŉ' => "n",
        'ŧ' | 'Ŧ' => "t",
        'ƒ' => "f",
        'ς' => "σ",
        '‐'..='―' => "-",
        '‘' | '’' | '‛' | '′' => "'",
        '“'..='‟' | '″' | '〝' | '〞' => "\"",
        '、' | '‚' => ",",
        '。' => ".",
        '〇' => "0",
        '〈' | '«' | '‹' => "<",
        '〉' | '»' | '›' => ">",
        '〔' | '〘' | '〚' => "[",
        '〕' | '〙' | '〛' => "]",
        '⁄' => "/",
        // Hiragana is taken as katakana, and the small ones of each as the full ones.
        'ぁ'..='ゖ' => return put(full_kana(char::from_u32(c as u32 + 0x60).unwrap_or(c))),
        'ァ'..='ヶ' => return put(full_kana(c)),
        _ => return c.to_lowercase().for_each(put),
    };
    same.chars().for_each(put);
}

fn full_kana(c: char) -> char {
    match c {
        'ァ' => 'ア',
        'ィ' => 'イ',
        'ゥ' => 'ウ',
        'ェ' => 'エ',
        'ォ' => 'オ',
        'ッ' => 'ツ',
        'ャ' => 'ヤ',
        'ュ' => 'ユ',
        'ョ' => 'ヨ',
        'ヮ' => 'ワ',
        'ヵ' => 'カ',
        'ヶ' => 'ケ',
        _ => c,
    }
}
