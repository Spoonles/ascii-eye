//! The selected eye with its colours and the background as a short text that people can send to each other:
//! "EYE1" and base32 letters. The text comes from strangers, so every value in it is checked.

use crate::settings::{FLOWS, KINDS, MAX_COLORS, Settings, defaults};

const PREFIX: &str = "EYE1";
const LETTERS: &[u8; 32] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZ234567";
const MAX_INPUT: usize = 10_000;
const MAX_LETTERS: usize = 400;

pub fn make(s: &Settings) -> String {
    let mut data = vec![s.kind as u8];
    add_color(&mut data, s.background);
    for p in s.parts() {
        // one byte: gradient, how it moves, number of colours; a plain colour needs nothing else
        if p.gradient {
            data.push(0x80 | (p.flow as u8) << 4 | p.colors.len() as u8);
            data.push(p.speed as u8);
            p.colors.iter().for_each(|&c| add_color(&mut data, c));
        } else {
            data.push(0);
            add_color(&mut data, p.solid);
        }
    }
    let sum = sum(&data);
    data.extend(sum);

    let mut text = PREFIX.to_string();
    let (mut bits, mut buffer) = (0, 0u32);
    for b in data {
        buffer = (buffer << 8 | b as u32) & 0xFFFF;
        bits += 8;
        while bits >= 5 {
            bits -= 5;
            text.push(LETTERS[(buffer >> bits & 31) as usize] as char);
        }
    }
    if bits > 0 {
        text.push(LETTERS[(buffer << (5 - bits) & 31) as usize] as char);
    }
    text
}

/// Finds a code anywhere in the text and applies it. A wrong code changes nothing.
pub fn apply(s: &mut Settings, text: &str) -> bool {
    let text: String = text.chars().take(MAX_INPUT).map(|c| c.to_ascii_uppercase()).collect();
    text.match_indices(PREFIX).any(|(at, _)| read(s, &decode(&text.as_bytes()[at + PREFIX.len()..])).is_some())
}

fn decode(text: &[u8]) -> Vec<u8> {
    let mut data = Vec::new();
    let (mut bits, mut buffer) = (0, 0u32);
    for v in text.iter().take(MAX_LETTERS).map_while(|c| LETTERS.iter().position(|l| l == c)) {
        buffer = (buffer << 5 | v as u32) & 0xFFFF;
        bits += 5;
        if bits >= 8 {
            bits -= 8;
            data.push((buffer >> bits) as u8);
        }
    }
    data
}

fn read(s: &mut Settings, data: &[u8]) -> Option<()> {
    let (mut data, check) = data.split_last_chunk::<2>()?;
    if sum(data) != *check {
        return None;
    }
    let kind = *KINDS.get(take(&mut data)? as usize)?;
    let background = take_color(&mut data)?;
    let mut parts = defaults(kind);
    for p in &mut parts {
        let head = take(&mut data)?;
        p.gradient = head >= 0x80;
        if !p.gradient {
            if head != 0 {
                return None;
            }
            p.solid = take_color(&mut data)?;
            continue;
        }
        p.flow = *FLOWS.get((head >> 4 & 7) as usize)?;
        let count = (head & 15) as usize;
        if !(1..=MAX_COLORS).contains(&count) {
            return None;
        }
        p.speed = (take(&mut data)? as i32).clamp(1, 10);
        p.colors = (0..count).map(|_| take_color(&mut data)).collect::<Option<_>>()?;
    }
    if !data.is_empty() {
        return None;
    }
    s.kind = kind;
    s.background = background;
    *s.parts_mut() = parts;
    Some(())
}

fn take(data: &mut &[u8]) -> Option<u8> {
    data.split_off_first().copied()
}

fn take_color(data: &mut &[u8]) -> Option<i32> {
    let (c, rest) = data.split_first_chunk::<3>()?;
    *data = rest;
    Some(i32::from_be_bytes([0, c[0], c[1], c[2]]))
}

fn add_color(data: &mut Vec<u8>, rgb: i32) {
    data.extend(&rgb.to_be_bytes()[1..]);
}

/// Fletcher checksum: notices typos and lost letters.
fn sum(data: &[u8]) -> [u8; 2] {
    let (mut a, mut b) = (1u32, 0u32);
    for &d in data {
        a = (a + d as u32) % 255;
        b = (b + a) % 255;
    }
    [b as u8, a as u8]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::{Kind, Style};
    use common::random::Random;

    #[test]
    fn there_and_back() {
        for kind in KINDS {
            let mut s = Settings::new();
            (s.kind, s.background) = (kind, 0x123456);
            s.parts_mut()[1] = Style { gradient: false, solid: 0xABCDEF, ..s.parts()[1].clone() };
            let code = make(&s);
            let mut other = Settings::new();
            assert!(apply(&mut other, &format!("look: {} !", code.to_lowercase())));
            assert!(other.kind == kind && other.background == s.background && other.parts() == s.parts());
            assert_eq!(make(&other), code);
        }
    }

    #[test]
    fn wrong_codes_change_nothing() {
        let code = make(&Settings::new());
        let mut random = Random::new(1);
        let mut s = Settings::new();
        s.kind = Kind::Galaxy;
        let before = s.format();
        for i in 0..code.len() {
            let mut bad = code.clone().into_bytes();
            bad[i] = if bad[i] == b'A' { b'B' } else { b'A' };
            if i + 1 < code.len() {
                assert!(!apply(&mut s, std::str::from_utf8(&bad).unwrap()), "{i}");
            }
            assert!(!apply(&mut s, &code[..i]));
        }
        for _ in 0..20_000 {
            let n = random.below(420);
            let text: String = (0..n).map(|_| LETTERS[random.below(32) as usize] as char).collect();
            assert!(!apply(&mut s, &format!("EYE1EYE1{text}€")));
        }
        assert_eq!(s.format(), before);
    }
}
