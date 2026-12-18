//! The sums behind the calculators window: Ohm's law, voltage dividers, LED resistors, time
//! constants, resistor color codes and series or parallel values. Plain functions on numbers in
//! base units (volts, amps, ohms, farads, henries, seconds, hertz), so they can be tested without
//! the window.

use std::f64::consts::TAU;

use thiserror::Error;

/// Why a calculator gave no answer.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum CalcError {
    #[error("{0}")]
    Input(String),
}

fn fail<T>(why: &str) -> Result<T, CalcError> {
    Err(CalcError::Input(why.to_owned()))
}

/// Volts, amps, ohms and watts of one part.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Ohm {
    pub volts: f64,
    pub amps: f64,
    pub ohms: f64,
    pub watts: f64,
}

/// Ohm's law and power from any two of the four. A value left out is `None`.
///
/// # Errors
///
/// Unless exactly two are given, or the two given cannot go together (a zero
/// resistance with a voltage, a negative power).
pub fn ohms_law(
    volts: Option<f64>,
    amps: Option<f64>,
    ohms: Option<f64>,
    watts: Option<f64>,
) -> Result<Ohm, CalcError> {
    let given = [volts, amps, ohms, watts].iter().flatten().count();
    if given != 2 {
        return fail("Fill in exactly two of the four.");
    }
    let (v, i, r, p) = match (volts, amps, ohms, watts) {
        (Some(v), Some(i), None, None) => (v, i, v / i, v * i),
        (Some(v), None, Some(r), None) => (v, v / r, r, v * v / r),
        (Some(v), None, None, Some(p)) => (v, p / v, v * v / p, p),
        (None, Some(i), Some(r), None) => (i * r, i, r, i * i * r),
        (None, Some(i), None, Some(p)) => (p / i, i, p / (i * i), p),
        (None, None, Some(r), Some(p)) => {
            if p < 0.0 || r < 0.0 {
                return fail("Power and resistance cannot be negative here.");
            }
            ((p * r).sqrt(), (p / r).sqrt(), r, p)
        }
        _ => return fail("Fill in exactly two of the four."),
    };
    if [v, i, r, p].iter().any(|x| !x.is_finite()) {
        return fail("Those two values cannot go together (a zero or an infinity is in the way).");
    }
    Ok(Ohm {
        volts: v,
        amps: i,
        ohms: r,
        watts: p,
    })
}

/// A voltage divider's output.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Divider {
    pub out: f64,
    /// The current from the input (A).
    pub amps: f64,
    /// Output over input.
    pub ratio: f64,
}

/// `r1` from the input to the output, `r2` from the output to ground, and a
/// load `load` across `r2` if there is one.
///
/// # Errors
///
/// If a resistance is not above zero.
pub fn divider(vin: f64, r1: f64, r2: f64, load: Option<f64>) -> Result<Divider, CalcError> {
    if r1 <= 0.0 || r2 <= 0.0 || load.is_some_and(|l| l <= 0.0) {
        return fail("Resistances must be above zero.");
    }
    let low = load.map_or(r2, |l| parallel(&[r2, l]));
    let ratio = low / (r1 + low);
    Ok(Divider {
        out: vin * ratio,
        amps: vin / (r1 + low),
        ratio,
    })
}

/// The resistor for an LED.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LedResistor {
    /// The exact value (Ω).
    pub ohms: f64,
    /// The nearest E24 value at or above it (Ω), so the LED gets no more than asked.
    pub standard: f64,
    /// The current with the standard value (A).
    pub amps: f64,
    /// What the standard resistor gives off (W).
    pub watts: f64,
}

/// `supply` and the LED's forward drop `forward` (V), and the current wanted (A).
///
/// # Errors
///
/// If the supply is not above the LED's drop, or a figure is not above zero.
pub fn led_resistor(supply: f64, forward: f64, amps: f64) -> Result<LedResistor, CalcError> {
    if amps <= 0.0 || forward <= 0.0 {
        return fail("The current and the LED's drop must be above zero.");
    }
    if supply <= forward {
        return fail("The supply must be higher than the LED's drop, or no current flows.");
    }
    let ohms = (supply - forward) / amps;
    let standard = e24_at_least(ohms);
    let real = (supply - forward) / standard;
    Ok(LedResistor {
        ohms,
        standard,
        amps: real,
        watts: real * real * standard,
    })
}

const E24: [f64; 24] = [
    1.0, 1.1, 1.2, 1.3, 1.5, 1.6, 1.8, 2.0, 2.2, 2.4, 2.7, 3.0, 3.3, 3.6, 3.9, 4.3, 4.7, 5.1, 5.6,
    6.2, 6.8, 7.5, 8.2, 9.1,
];

/// The E24 value nearest `value`.
pub fn e24_nearest(value: f64) -> f64 {
    e24_pick(value, |a, b| {
        (a / value).ln().abs() < (b / value).ln().abs()
    })
}

/// The smallest E24 value that is not below `value`.
pub fn e24_at_least(value: f64) -> f64 {
    let decade = 10f64.powf(value.log10().floor());
    [decade, decade * 10.0]
        .into_iter()
        .flat_map(|d| E24.map(|e| e * d))
        .find(|&c| c >= value * (1.0 - 1e-9))
        .unwrap_or(decade * 10.0)
}

/// Walk the E24 values of the decade of `value` and the next one, keeping
/// whichever `better` prefers.
fn e24_pick(value: f64, better: impl Fn(f64, f64) -> bool) -> f64 {
    let decade = 10f64.powf(value.log10().floor());
    let mut best = decade;
    for d in [decade, decade * 10.0] {
        for e in E24 {
            let c = e * d;
            if better(c, best) {
                best = c;
            }
        }
    }
    best
}

/// Time constant and cutoff of an RC or RL pair.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TimeConstant {
    /// τ (s).
    pub tau: f64,
    /// The −3 dB frequency (Hz).
    pub cutoff: f64,
    /// Time for a step to go from 10 % to 90 % (s).
    pub rise: f64,
}

fn time_constant(tau: f64) -> Result<TimeConstant, CalcError> {
    if !(tau.is_finite() && tau > 0.0) {
        return fail("Resistance and the capacitance or inductance must be above zero.");
    }
    Ok(TimeConstant {
        tau,
        cutoff: 1.0 / (TAU * tau),
        rise: tau * 9f64.ln(),
    })
}

/// A resistor and a capacitor.
///
/// # Errors
///
/// If either is not above zero.
pub fn rc(ohms: f64, farads: f64) -> Result<TimeConstant, CalcError> {
    time_constant(ohms * farads)
}

/// A resistor and an inductor.
///
/// # Errors
///
/// If either is not above zero.
pub fn rl(ohms: f64, henries: f64) -> Result<TimeConstant, CalcError> {
    if ohms <= 0.0 {
        return fail("Resistance and the capacitance or inductance must be above zero.");
    }
    time_constant(henries / ohms)
}

/// The resistances in series.
pub fn series(values: &[f64]) -> f64 {
    values.iter().sum()
}

/// The resistances in parallel. Zero if one of them is zero.
pub fn parallel(values: &[f64]) -> f64 {
    if values.contains(&0.0) {
        return 0.0;
    }
    1.0 / values.iter().map(|v| 1.0 / v).sum::<f64>()
}

/// The names of the color code's ten digits.
pub const COLORS: [&str; 10] = [
    "black", "brown", "red", "orange", "yellow", "green", "blue", "violet", "grey", "white",
];

/// What the bands of a resistor say.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Bands {
    pub ohms: f64,
    /// ±, as a fraction (0.05 is 5 %).
    pub tolerance: f64,
}

/// The tolerance bands, by color name, with what they mean. A resistor with no tolerance band is
/// [`NO_TOLERANCE`].
pub const TOLERANCES: [(&str, f64); 8] = [
    ("brown", 0.01),
    ("red", 0.02),
    ("green", 0.005),
    ("blue", 0.0025),
    ("violet", 0.001),
    ("grey", 0.0005),
    ("gold", 0.05),
    ("silver", 0.10),
];

/// What a resistor with only three bands is taken to be: ±20 %.
pub const NO_TOLERANCE: f64 = 0.20;

/// Read a four- or five-band resistor. `digits` are the color indexes of the
/// value bands (two or three), `multiplier` the power of ten band: a color
/// index, or −1 for gold (×0.1) and −2 for silver (×0.01).
///
/// # Errors
///
/// If the digits are not two or three, or one is above 9.
pub fn read_bands(digits: &[u8], multiplier: i8, tolerance: f64) -> Result<Bands, CalcError> {
    if !(2..=3).contains(&digits.len()) || digits.iter().any(|&d| d > 9) {
        return fail("A resistor has two or three digit bands.");
    }
    let base = digits.iter().fold(0.0, |acc, &d| acc * 10.0 + f64::from(d));
    Ok(Bands {
        ohms: base * 10f64.powi(i32::from(multiplier)),
        tolerance,
    })
}

/// The bands of `ohms`: `digits` (two or three) digit bands and the multiplier, as `read_bands`
/// takes them. The digits are color indexes 0 to 9; the multiplier is a power of ten from −2
/// (silver) up to 9.
///
/// # Errors
///
/// If `digits` is not two or three, the value is outside 0.1 Ω to a hundred gigaohms, or it does
/// not fit in that many digits.
pub fn bands_for(ohms: f64, digits: usize) -> Result<(Vec<u8>, i8), CalcError> {
    if !(2..=3).contains(&digits) {
        return fail("A resistor has two or three digit bands.");
    }
    if !(ohms.is_finite() && (0.1..1e11).contains(&ohms)) {
        return fail("The color code covers 0.1 Ω up to 99 GΩ.");
    }
    let count = digits as i32;
    // The smallest multiplier is ×0.01, so a small value may have a leading zero.
    let mut exponent = (ohms.log10().floor() as i32 - (count - 1)).max(-2);
    let mut figure = (ohms / 10f64.powi(exponent)).round();
    if figure >= 10f64.powi(count) {
        figure = (figure / 10.0).round();
        exponent += 1;
    }
    if (figure * 10f64.powi(exponent) - ohms).abs() > ohms * 1e-6 {
        return fail(if digits == 2 {
            "That value needs more than two digits."
        } else {
            "That value needs more than three digits."
        });
    }
    if exponent > 9 {
        return fail("The color code covers 0.1 Ω up to 99 GΩ.");
    }
    let mut figure = figure as u32;
    let mut out = vec![0u8; digits];
    for slot in out.iter_mut().rev() {
        *slot = (figure % 10) as u8;
        figure /= 10;
    }
    Ok((out, exponent as i8))
}

/// The bands of `ohms` for a resistor with two digit bands: the color index of the first digit, of
/// the second, and the multiplier.
///
/// # Errors
///
/// As [`bands_for`].
pub fn bands_of(ohms: f64) -> Result<(u8, u8, i8), CalcError> {
    let (digits, exponent) = bands_for(ohms, 2)?;
    Ok((digits[0], digits[1], exponent))
}

/// Tolerance letters printed after a capacitor's code, with what each means.
pub const CAP_TOLERANCES: [(char, &str); 10] = [
    ('B', "±0.1 pF"),
    ('C', "±0.25 pF"),
    ('D', "±0.5 pF"),
    ('F', "±1 %"),
    ('G', "±2 %"),
    ('H', "±3 %"),
    ('J', "±5 %"),
    ('K', "±10 %"),
    ('M', "±20 %"),
    ('Z', "+80 % / −20 %"),
];

/// A capacitor code read: the value, the tolerance if a letter followed, and the working.
#[derive(Debug, Clone, PartialEq)]
pub struct CapCode {
    pub farads: f64,
    pub tolerance: Option<(char, &'static str)>,
    /// The sum as printed codes mean it, such as `10 × 10 000 pF`.
    pub working: String,
}

/// Read a capacitor's printed code: two digits (picofarads), three (two digits and a power of ten,
/// in picofarads, where 8 means ×0.01 and 9 means ×0.1), four (three digits and a power of ten) or
/// `4R7` (an R for the decimal point, picofarads), each with an optional tolerance letter.
///
/// # Errors
///
/// If the text is not such a code.
pub fn read_cap_code(text: &str) -> Result<CapCode, CalcError> {
    let text: String = text
        .chars()
        .filter(|c| !c.is_whitespace())
        .collect::<String>()
        .to_uppercase();
    let mut body = text.as_str();
    let mut tolerance = None;
    if let Some(last) = body.chars().last()
        && last.is_ascii_alphabetic()
        && last != 'R'
        && body.len() > 1
    {
        let Some(found) = CAP_TOLERANCES.iter().find(|t| t.0 == last) else {
            return fail("That letter is not a tolerance: try B, C, D, F, G, H, J, K, M or Z.");
        };
        tolerance = Some(*found);
        body = &body[..body.len() - 1];
    }
    if body.is_empty() {
        return fail("Type the code printed on the capacitor, such as 104 or 104K.");
    }
    let (picofarads, working) = if let Some((whole, tenths)) = body.split_once('R') {
        let digits = |t: &str| !t.is_empty() && t.chars().all(|c| c.is_ascii_digit());
        if !digits(whole) || !digits(tenths) {
            return fail("An R stands for the decimal point, as in 4R7 (4.7 pF).");
        }
        let pf: f64 = format!("{whole}.{tenths}").parse().unwrap_or(0.0);
        (pf, format!("{whole}.{tenths} pF"))
    } else if body.chars().all(|c| c.is_ascii_digit()) && (2..=4).contains(&body.len()) {
        if body.len() == 2 {
            let pf: f64 = body.parse().unwrap_or(0.0);
            (pf, format!("{pf} pF"))
        } else {
            let (figure, power) = body.split_at(body.len() - 1);
            let figure: f64 = figure.parse().unwrap_or(0.0);
            let power = match power {
                "8" => -2,
                "9" => -1,
                p => p.parse::<i32>().unwrap_or(0),
            };
            (
                figure * 10f64.powi(power),
                format!("{figure} × 10^{power} pF"),
            )
        }
    } else {
        return fail("A capacitor code is two to four digits, such as 47, 104 or 4R7.");
    };
    Ok(CapCode {
        farads: picofarads * 1e-12,
        tolerance,
        working,
    })
}

/// The three-digit code for a capacitance (two digits and a power of ten, in picofarads), with the
/// value that code really stands for, which differs if the capacitance needs more digits. Below
/// 10 pF the code is the `4R7` kind, below 100 pF plain picofarads.
///
/// # Errors
///
/// If the capacitance is outside 1 pF to 99 mF.
pub fn cap_code_for(farads: f64) -> Result<(String, f64), CalcError> {
    let pf = farads * 1e12;
    if !(pf.is_finite() && (0.95..9.95e10).contains(&pf)) {
        return fail("Capacitor codes cover 1 pF up to 99 mF.");
    }
    if pf < 9.95 {
        let tenths = (pf * 10.0).round() as u32;
        return Ok((
            format!("{}R{}", tenths / 10, tenths % 10),
            f64::from(tenths) / 10.0 * 1e-12,
        ));
    }
    if pf < 99.5 {
        let whole = pf.round() as u32;
        return Ok((whole.to_string(), f64::from(whole) * 1e-12));
    }
    let mut exponent = pf.log10().floor() as i32 - 1;
    let mut figure = (pf / 10f64.powi(exponent)).round();
    if figure >= 100.0 {
        figure /= 10.0;
        exponent += 1;
    }
    Ok((
        format!("{}{exponent}", figure as u32),
        figure * 10f64.powi(exponent) * 1e-12,
    ))
}

#[cfg(test)]
mod cap_tests {
    use super::*;

    fn close(a: f64, b: f64) -> bool {
        (a - b).abs() <= b.abs() * 1e-9
    }

    #[test]
    fn reads_the_common_codes() {
        assert!(close(read_cap_code("104").unwrap().farads, 100e-9));
        assert!(close(read_cap_code("473").unwrap().farads, 47e-9));
        assert!(close(read_cap_code("22").unwrap().farads, 22e-12));
        assert!(close(read_cap_code("4R7").unwrap().farads, 4.7e-12));
        assert!(close(read_cap_code("109").unwrap().farads, 1e-12));
        assert!(close(read_cap_code("1004").unwrap().farads, 1e-6));
        let k = read_cap_code("104k").unwrap();
        assert_eq!(k.tolerance, Some(('K', "±10 %")));
    }

    #[test]
    fn rejects_what_is_not_a_code() {
        assert!(read_cap_code("").is_err());
        assert!(read_cap_code("1").is_err());
        assert!(read_cap_code("10X4").is_err());
        assert!(read_cap_code("104Q").is_err());
    }

    #[test]
    fn writes_codes() {
        assert_eq!(cap_code_for(100e-9).unwrap().0, "104");
        assert_eq!(cap_code_for(4.7e-12).unwrap().0, "4R7");
        assert_eq!(cap_code_for(47e-12).unwrap().0, "47");
        assert_eq!(cap_code_for(1e-6).unwrap().0, "105");
        assert_eq!(cap_code_for(220e-12).unwrap().0, "221");
        let (code, exact) = cap_code_for(123e-9).unwrap();
        assert_eq!(code, "124");
        assert!(close(exact, 120e-9));
        assert!(cap_code_for(0.0).is_err());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn near(a: f64, b: f64) -> bool {
        (a - b).abs() <= 1e-9 * b.abs().max(1.0)
    }

    #[test]
    fn ohms_law_from_any_two() {
        let o = ohms_law(Some(10.0), None, Some(2e3), None).unwrap();
        assert!(near(o.amps, 5e-3) && near(o.watts, 0.05));
        let o = ohms_law(None, Some(0.02), None, Some(0.5)).unwrap();
        assert!(near(o.volts, 25.0) && near(o.ohms, 1250.0));
        let o = ohms_law(None, None, Some(100.0), Some(1.0)).unwrap();
        assert!(near(o.volts, 10.0) && near(o.amps, 0.1));
        assert!(ohms_law(Some(1.0), None, None, None).is_err());
        assert!(ohms_law(Some(1.0), Some(1.0), Some(1.0), None).is_err());
        assert!(ohms_law(Some(5.0), Some(0.0), None, None).is_err());
    }

    #[test]
    fn divider_with_and_without_a_load() {
        let d = divider(10.0, 1e3, 1e3, None).unwrap();
        assert!(near(d.out, 5.0) && near(d.amps, 5e-3));
        let d = divider(10.0, 1e3, 1e3, Some(1e3)).unwrap();
        assert!(near(d.out, 10.0 / 3.0));
        assert!(divider(10.0, 0.0, 1.0, None).is_err());
    }

    #[test]
    fn led_resistor_is_rounded_up_to_e24() {
        let l = led_resistor(5.0, 2.0, 0.020).unwrap();
        assert!(near(l.ohms, 150.0) && near(l.standard, 150.0));
        let l = led_resistor(5.0, 2.0, 0.015).unwrap();
        assert!(near(l.ohms, 200.0) && near(l.standard, 200.0));
        let l = led_resistor(9.0, 2.1, 0.020).unwrap();
        assert!(near(l.ohms, 345.0) && near(l.standard, 360.0));
        assert!(l.amps < 0.020);
        assert!(led_resistor(1.8, 2.0, 0.02).is_err());
    }

    #[test]
    fn standard_values() {
        assert!(near(e24_nearest(4800.0), 4700.0));
        assert!(near(e24_nearest(0.0155), 0.016));
        assert!(near(e24_at_least(9.2), 10.0));
        assert!(near(e24_at_least(9.1), 9.1));
        assert!(near(e24_at_least(91_000.5), 100_000.0));
    }

    #[test]
    fn time_constants() {
        let t = rc(1e3, 1e-6).unwrap();
        assert!(near(t.tau, 1e-3) && near(t.cutoff, 159.154_943_091_895_35));
        assert!(near(t.rise, 1e-3 * 9f64.ln()));
        let t = rl(100.0, 10e-3).unwrap();
        assert!(near(t.tau, 1e-4));
        assert!(rc(0.0, 1e-6).is_err() && rl(0.0, 1.0).is_err());
    }

    #[test]
    fn series_and_parallel() {
        assert!(near(series(&[100.0, 220.0]), 320.0));
        assert!(near(parallel(&[100.0, 100.0]), 50.0));
        assert!(near(parallel(&[100.0, 0.0]), 0.0));
    }

    #[test]
    fn color_bands_both_ways() {
        // Yellow violet red: 4.7 kΩ.
        let b = read_bands(&[4, 7], 2, 0.05).unwrap();
        assert!(near(b.ohms, 4700.0));
        // Brown black black brown (five bands 1 0 0 ×10): 1 kΩ.
        assert!(near(read_bands(&[1, 0, 0], 1, 0.01).unwrap().ohms, 1000.0));
        // Gold multiplier: 2.2 Ω.
        assert!(near(read_bands(&[2, 2], -1, 0.05).unwrap().ohms, 2.2));
        assert_eq!(bands_of(4700.0), Ok((4, 7, 2)));
        assert_eq!(bands_of(10.0), Ok((1, 0, 0)));
        assert_eq!(bands_of(2.2), Ok((2, 2, -1)));
        assert_eq!(bands_of(0.22), Ok((2, 2, -2)));
        assert!(bands_of(4712.0).is_err());
        assert!(bands_of(0.0).is_err());
        assert!(read_bands(&[1], 0, 0.05).is_err());
    }

    #[test]
    fn three_digit_bands_for_precision_values() {
        assert_eq!(bands_for(4990.0, 3), Ok((vec![4, 9, 9], 1)));
        assert_eq!(bands_for(4700.0, 3), Ok((vec![4, 7, 0], 1)));
        assert_eq!(bands_for(0.1, 3), Ok((vec![0, 1, 0], -2)));
        assert_eq!(bands_for(100e3, 3), Ok((vec![1, 0, 0], 3)));
        assert!(bands_for(4991.0, 3).is_err());
        assert!(bands_for(4990.0, 2).is_err());
        assert!(bands_for(4700.0, 4).is_err());
        // What the bands say comes back to the value.
        let (digits, multiplier) = bands_for(2.2e6, 3).unwrap();
        assert!(near(
            read_bands(&digits, multiplier, 0.01).unwrap().ohms,
            2.2e6
        ));
    }

    #[test]
    fn tolerance_colors_and_the_three_band_default() {
        assert_eq!(
            TOLERANCES.iter().find(|t| t.0 == "violet").map(|t| t.1),
            Some(0.001)
        );
        assert!(near(NO_TOLERANCE, 0.20));
    }
}
