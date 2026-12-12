# Parts wish list

Parts, connectors and boards that Dunbrec does not have yet. Add to it freely. Being listed
here does not mean a thing is agreed or planned. Check ratings and pin-outs against data sheets
when a part is built.

## Parts

Built in 0.14.0: the electrolytic capacitor (no series resistance or leakage), the 7812, 7815,
7905, 7912, 7915 and LM337, the 1N4001, 1N4007, 1N5819, BC547B, BC557B, 2N7000 and IRF540N, and
the connectors listed below as built. The model figures are Dunbrec's own fits to typical values.

Also built in 0.14.0: the 74HC595, MAX7219 (its segment current is a setting, not an ISET
resistor), ULN2003 and 74HC4051 (the signal range set by VEE is not simulated). The 74HC595 and
MAX7219 have no supply pins, like the other logic parts.

Built since: the light-dependent resistor (a lux slider), NTC thermistor (follows the circuit temperature), lamp, buzzer (shows sound waves like a speaker) and DC motor (winding only) (12 December 2026); the SCR (thyristor), with a latching example (10 December 2026); and the 74HC165, 74HC138,
CD4511, 74HC151, 74HC157 and 74HC14 (12 December 2026). They have no supply pins, like the other logic
parts. The CD4511's 6 and 9 are drawn without tails, and the 74HC14's switching points are typical
figures, both from memory of the data sheets, so worth checking. Each has an example (Digital logic,
or Timers and switches for the 74HC14); the 74HC165 and 74HC138 ones run their data lines along a bus.
The CD4511 example puts one resistor on the digit's common pin, not one for each segment.

Also built since (12 December 2026): the TIP120 power Darlington (a transistor model with no diode across it,
as the real one has, and a Vce(sat) and base voltage fitted to typical figures), the bridge rectifier (four
1 A rectifier diodes) and the TL431 shunt regulator (about 2 V needed across it, up to 100 mA, no
temperature drift). Each has an example (Power supplies, and Timers and switches for the TIP120, which also drives a motor in the Power examples).

| Group | Parts | Notes |
|---|---|---|
| Outputs | RGB LED, servo | The motor is held still (no back-EMF, no speed); a servo needs that mechanics |
| Inputs | Keypad, rotary encoder, DIP switch | |
| Regulators, positive | 3.3 V | The 7805, 7812, 7815 and LM317 are already there |
| Other | Fuse, JFET, triac | |
| Gaps in built parts | TIP120 diode across C-E; electrolytic series resistance; TL431 and 74HC14 figures checked against data sheets; 74HC4051 signal range | See the paragraphs above |
| Bigger job | 16×2 character LCD (HD44780) | Much more work than the rest |

## Connectors

Each has a **Plugged in** setting naming a simulated device on the other end (agreed
5 December 2026).

Built in 0.14.0: DC barrel jack, USB power, battery, screw terminal (2 and 3 way) and pin
header. A supply's current limit only warns; it does not limit.

Suggested next: 3.5 mm jack (mono and stereo).

| Connector | Pins | What could be plugged in |
|---|---|---|
| DC barrel jack | +, −, switched contact | Wall adapter: 5, 9 or 12 V, with a current limit |
| USB power (USB-C, Micro-B) | VBUS, GND | 5 V charger, 0.5 to 3 A |
| Battery clip or holder | +, − | 9 V battery, AA cells |
| Mains inlet | live, neutral, earth | 120 or 230 V AC |
| 3.5 mm jack, mono or stereo | tip, ring, sleeve | In: a phone playing a test tone. Out: headphones |
| 6.35 mm guitar jack | tip, sleeve | Guitar pickup |
| RCA (phono) | centre, shell | Line-level source or amplifier input |
| XLR | three | Balanced microphone |
| Speaker terminals | +, − | 4 or 8 Ω speaker |
| BNC | centre, shell | Signal generator, scope lead |
| Screw terminal | 2 or 3 | A supply, a load or nothing |
| Pin header | 1 to 40 | Nothing; where a board connects |
| USB data | VBUS, D+, D−, GND | A computer |
| DB9 serial (RS-232) | nine | A computer |

Limits:

- USB signalling is not simulated: D+ and D− are just pins.
- Audio sources are made-up test signals (no live input or sound files), and outputs show level
  and frequency without sound.

## Controller boards

A board is one part: a chip with its usual surroundings (supply, clock, the LED on D13, USB
power) and pin headers down each side.

Suggested first: Uno R3 and Nano. Most people have them, and a sketch would run on them as it
does on the chip.

| Difficulty | Board | Chip | Work needed |
|---|---|---|---|
| Easiest | Uno R3 | ATmega328P | The board itself; the chip is emulated |
| Easiest | Nano | ATmega328P or ATmega168 | As above, and two more analog pins (A6, A7) |
| Easiest | Pro Mini | ATmega328P or ATmega168 | The board itself |
| Medium to large | Mega 2560 | ATmega2560 | A larger chip in the AVR emulator |
| Medium to large | Leonardo, Micro | ATmega32U4 | A new chip, with USB built in |
| Medium to large | Nano Every | ATmega4809 | A new chip with different peripherals |
| Very large | Uno R4, Due, Raspberry Pi Pico | ARM | A new processor emulator |
| Very large | ESP32, ESP8266 | Xtensa or RISC-V | A new processor emulator, and Wi-Fi |

### How faithful a board should be (to decide)

- Power: suggested to keep it simple, with 5 V and 3.3 V outputs that have current limits,
  rather than a copy of every component on the real board.
- The Nano's A6 and A7 are not in Dunbrec's chip yet.
- Long runs to a board's headers suit buses.

### Shields and modules

Added one at a time.

- Feasible now: relay module, motor driver (L298N), ultrasonic ranger (HC-SR04), 4-digit
  display module.
- Need I²C or SPI hardware support first, which rules out many sensor and display modules for
  now.
