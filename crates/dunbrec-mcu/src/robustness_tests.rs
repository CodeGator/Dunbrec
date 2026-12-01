//! The readers of other people's files, given thousands of damaged ones: they
//! may refuse any of them, and must not panic. The damage is the same on every
//! run, so a failure can be had again.

use crate::{asm_text, hex, programs};

/// Pieces that have caused trouble, or are likely to.
const PIECES: &[&str] = &[
    " ",
    "\n",
    ":",
    ",",
    "(",
    ")",
    "-",
    "+",
    "~",
    "$",
    "'",
    "\"",
    ";",
    "0",
    "F",
    "0x",
    "9999999999999999999999",
    "-9223372036854775808",
    "1<<63",
    "/0",
    "\u{e9}",
    "\0",
    ".org",
    ".equ",
    ".def",
    ".db",
    ".dw",
    "low(",
    "abs(",
    "rjmp",
    "ldi r16,",
    "PC",
    "=",
];

/// A repeatable stream of numbers (xorshift).
struct Numbers(u64);

impl Numbers {
    fn below(&mut self, limit: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % limit.max(1) as u64) as usize
    }
}

/// `count` damaged copies of `seed`, each given to `read`.
fn damaged(seed: &str, count: usize, read: impl Fn(&str)) {
    let mut numbers = Numbers(0x9e37_79b9_7f4a_7c15);
    let original: Vec<char> = seed.chars().collect();
    read(seed);
    for _ in 0..count {
        let mut text = original.clone();
        for _ in 0..=numbers.below(4) {
            let at = numbers.below(text.len() + 1);
            let length = numbers.below(12).min(text.len() - at);
            match numbers.below(4) {
                0 => {
                    text.drain(at..at + length);
                }
                1 => {
                    let piece = PIECES[numbers.below(PIECES.len())];
                    text.splice(at..at + length, piece.chars());
                }
                2 => {
                    let piece = PIECES[numbers.below(PIECES.len())];
                    text.splice(at..at, piece.chars());
                }
                _ => {
                    let part: Vec<char> = text[at..at + length].to_vec();
                    let to = numbers.below(text.len() + 1);
                    text.splice(to..to, part);
                }
            }
        }
        read(&text.into_iter().collect::<String>());
    }
}

const SOURCE: &str = "; everything\n\
    .equ LED = 5\n\
    .def temp = r16\n\
    .org 0\n\
    start: ldi temp, (1<<LED) | 0x01\n\
    \tout DDRB, temp\n\
    \tldi ZH, high(table*2)\n\
    \tldi ZL, low(table*2)\n\
    loop: lpm temp, Z+\n\
    \tcpi temp, 'A'\n\
    \tbrne loop\n\
    \tsts 0x0100, temp\n\
    \trjmp PC-1\n\
    table: .db \"text\", 0, -1\n\
    .dw 1000 * 3 % 7, ~0\n";

#[test]
fn damaged_assembly_does_no_harm() {
    assert!(asm_text::assemble(SOURCE).is_ok());
    damaged(SOURCE, 6000, |text| {
        let _ = asm_text::assemble(text);
    });
}

#[test]
fn damaged_hex_files_do_no_harm() {
    let image = programs::builtin("blink").unwrap();
    damaged(&hex::write(&image), 6000, |text| {
        let _ = hex::parse(text);
    });
}
