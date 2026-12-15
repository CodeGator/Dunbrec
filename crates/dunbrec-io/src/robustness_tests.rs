//! The readers of other people's files, given thousands of damaged ones: they
//! may refuse any of them, and must not panic. The damage is the same on every
//! run, so a failure can be had again.

use std::cell::Cell;

use dunbrec_core::build_netlist;

use crate::{dbr, kicad, spice};

/// Pieces that have caused trouble, or are likely to.
const PIECES: &[&str] = &[
    " ",
    "\n",
    "\n+",
    "(",
    ")",
    "\"",
    "=",
    "a=1",
    "-",
    "0",
    "1",
    "999999999999",
    "-2147483648",
    "4294967295",
    "1e99999999999",
    "1e308k",
    "nan",
    "inf",
    "\u{e9}",
    "\u{3a9}",
    "\0",
    ",",
    ":",
    ".subckt",
    ".ends",
    ".model",
    ".end",
    "X1 ",
    "K1 L1 L1 1",
    "{",
    "}",
    "[",
    "]",
    "*",
    ";",
    "\\",
    "at",
    "xy",
    "symbol",
    "wire",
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
    let mut numbers = Numbers(0x2545_f491_4f6c_dd1d);
    let original: Vec<char> = seed.chars().collect();
    read(seed);
    for _ in 0..count {
        let mut text = original.clone();
        for _ in 0..=numbers.below(4) {
            let at = numbers.below(text.len() + 1);
            let length = numbers.below(12).min(text.len() - at);
            match numbers.below(4) {
                // Take some out.
                0 => {
                    text.drain(at..at + length);
                }
                // Put a piece in, over what is there or beside it.
                1 => {
                    let piece = PIECES[numbers.below(PIECES.len())];
                    text.splice(at..at + length, piece.chars());
                }
                2 => {
                    let piece = PIECES[numbers.below(PIECES.len())];
                    text.splice(at..at, piece.chars());
                }
                // Repeat some elsewhere.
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

const NETLIST: &str = "everything\n\
    V1 in 0 SIN(0 1 1k)\n\
    V2 a 0 PULSE(0 5 1u 10n 10n 0.5m 1m)\n\
    V3 b 0 PWL(0 0 1m 5)\n\
    I1 0 c DC 2m\n\
    R1 in a 4k7 ; comment\n\
    C1 a 0 1u IC=2.5\n\
    L1 a 0 1m\n\
    L2 b 0 4m\n\
    K1 L1 L2 0.99\n\
    D1 a 0 DX\n\
    Q1 c b 0 QX\n\
    M1 c b 0 0 MX W=1u L=1u\n\
    E1 d 0 a 0 10\n\
    F1 e 0 V1 3\n\
    .subckt half in out r=1\n\
    R1 in out 1k\n\
    + \n\
    .ends\n\
    X1 in out half r=2\n\
    .model DX D(IS=1e-14)\n\
    .model QX NPN(BF=200)\n\
    .model MX NMOS(VTO=2)\n\
    .control\n\
    run\n\
    .endc\n\
    .tran 1u 1m\n\
    .end\n";

const KICAD: &str = "(kicad_sch (version 20231120)
    (lib_symbols (symbol \"Device:R\"
        (symbol \"R_1_1\"
            (pin passive line (at 0 3.81 270) (number \"1\") (name \"~\"))
            (pin passive line (at 0 -3.81 90) (number \"2\") (name \"~\")))))
    (symbol (lib_id \"Device:R\") (at 10.16 10.16 0) (unit 1)
        (property \"Reference\" \"R1\") (property \"Value\" \"1k\"))
    (symbol (lib_id \"Device:R\") (at 20.32 10.16 90) (mirror x)
        (property \"Reference\" \"R2\") (property \"Value\" \"2k2\"))
    (wire (pts (xy 10.16 6.35) (xy 20.32 6.35)))
    (junction (at 12.7 6.35))
    (label \"OUT\" (at 12.7 6.35 0)))";

#[test]
fn damaged_spice_netlists_do_no_harm() {
    let read_so_far = Cell::new(0);
    damaged(NETLIST, 4000, |text| {
        if let Ok(read) = spice::import(text) {
            // Drawing takes far longer than reading: one in fifty is drawn.
            read_so_far.set(read_so_far.get() + 1);
            if read_so_far.get() % 50 != 1 {
                return;
            }
            let drawn = read.to_schematic();
            assert!(drawn.check().is_ok(), "{text}");
            build_netlist(&drawn);
        }
    });
}

#[test]
fn damaged_model_files_make_parts_or_say_why_not() {
    let subckts = |text: &str| {
        for (name, _) in spice::subcircuit_names(text) {
            if let Ok(part) = spice::import_subcircuit(text, Some(&name)) {
                assert!(part.check().is_ok(), "{text}");
                // Its pins can be laid out whatever they are called.
                assert_eq!(part.pins().len(), part.ports.len());
            }
        }
    };
    damaged(NETLIST, 4000, subckts);
}

#[test]
fn damaged_kicad_schematics_do_no_harm() {
    damaged(KICAD, 4000, |text| {
        if let Ok(read) = kicad::import(text) {
            let drawn = read.to_schematic();
            assert!(drawn.check().is_ok(), "{text}");
            build_netlist(&drawn);
        }
    });
}

#[test]
fn damaged_circuit_files_do_no_harm() {
    let whole = spice::import(NETLIST).unwrap().to_schematic();
    let seed = dbr::to_string(&whole).unwrap();
    damaged(&seed, 1500, |text| {
        if let Ok(mut read) = dbr::from_str(text) {
            build_netlist(&read);
            // What loads can be added to and saved.
            read.add_component(
                dunbrec_core::ComponentKind::Ground,
                dunbrec_core::Point::new(0, 0),
            );
            dbr::to_string(&read).unwrap();
        }
    });
}
