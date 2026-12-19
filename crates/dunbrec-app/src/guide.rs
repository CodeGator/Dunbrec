//! Help > User guide: a window with the contents at the left and the guide
//! beside it. It is built into the program, ends with the list of keys, and is
//! to be kept in step with the program.

use std::collections::HashMap;

use egui::text::{LayoutJob, TextFormat};
use egui::{Align, FontId, Layout, RichText, ScrollArea, TextureHandle, Ui, Vec2, Visuals, vec2};

/// The size of the guide's text (points).
const SIZE: f32 = 14.5;
/// What a paragraph starts with if it is an item of a list...
const ITEM: &str = "• ";
/// ...or a subheading within a section.
const SUBHEADING: &str = "## ";
/// The window's title, which also identifies it.
const TITLE: &str = "Dunbrec user guide";
/// The width of the list of contents (points).
const CONTENTS: f32 = 220.0;
/// The title of the last section, the keys.
const KEYS: &str = "Keyboard and mouse";

/// A picture under a section, from the README's own.
struct Picture {
    name: &'static str,
    png: &'static [u8],
}

macro_rules! picture {
    ($name:literal) => {
        Picture {
            name: $name,
            png: include_bytes!(concat!("../../../docs/images/", $name, ".png")),
        }
    };
}

struct Section {
    title: &'static str,
    /// Paragraphs; one may start with [`ITEM`] or [`SUBHEADING`].
    text: &'static [&'static str],
    pictures: &'static [Picture],
}

const GUIDE: &[Section] = &[
    Section {
        title: "Getting started",
        text: &[
            "Dunbrec is a toolbox for circuit designers. You can draw a circuit, run it, and \
             test it with virtual instruments. Press F1 at any time to open this guide.",
            "Your work is organised into projects. When no project is open, the Projects screen \
             has New project… and Open project… buttons, and a list of recent projects. You can \
             search and sort this list, rename a project, or remove it from the list.",
            "A new project gets its own folder unless you untick that option. Dunbrec starts \
             without reopening your last project.",
            "Double-clicking a project file in Windows opens the project. Circuit files are \
             not tied to Dunbrec: open their project, then pick the circuit in the project \
             panel. If you give Dunbrec a circuit file with Open with, it opens the project \
             that lists it, if that is in the file's folder or a folder above it, and \
             otherwise offers to make a project for it. A SPICE netlist or KiCad schematic \
             given that way waits on the Projects screen until you open or create a project.",
            "To try a circuit that already works, open a project and choose File > Add \
             example…. The examples are grouped by category, and each has a short description. \
             Add one, press Run, and experiment with it.",
            "The first time Dunbrec starts it offers a short welcome tour: the window is dimmed \
             except for one part at a time, with a card that says what that part is for. The \
             tour opens a small example to point at, and removes it again when it ends. Use \
             Next and Back, or the arrow keys, and press Esc to leave it. To see it again, \
             choose Help > Welcome tour, or open File > Preferences… > General, where you can \
             also choose to have it shown the next time Dunbrec starts.",
        ],
        pictures: &[],
    },
    Section {
        title: "The window",
        text: &[
            "• Top: The ribbon (File, Edit and the other tabs) and the toolbar.",
            "• Left: The parts palette and the project's files.",
            "• Middle: The schematic, with a tab for each open circuit.",
            "• Right: The properties of whatever is selected.",
            "• Bottom: The Checks and Values panels.",
            "You can drag panels to new positions or close them. View > Panels brings a closed \
             panel back, and View > Reset layout restores the original arrangement.",
            "In File > Preferences… you can choose a light or dark theme, change the text size to \
             make everything larger, or change the size of just the ribbon and toolbar.",
        ],
        pictures: &[],
    },
    Section {
        title: "Projects and files",
        text: &[
            "The Project panel lists the project's circuit files and program files. To create a \
             circuit or add existing files, use + Add or right-click in the panel. Right-clicking \
             there also offers Add example. To create a \
             program file, use the properties of the chip that will run it.",
            "Right-click a file to rename it, remove it from the project, delete it (it goes to \
             the Recycle Bin) or show it in its folder. You can also assign a program file to a \
             chip this way.",
            "An example you add, or a file you import, is saved in the project: Dunbrec asks \
             for its name. Choose Save, or Cancel to close it again with nothing added. Press \
             Ctrl+S to save your changes. Files are \
             also saved before a build or a run.",
            "While there is unsaved work, Dunbrec keeps a copy of it, a few seconds behind, in \
             its own data folder. If the computer or Dunbrec stops before you save, opening the \
             project again asks what to do. Restore opens the work with its changes still \
             unsaved, so no file changes until you save. Discard deletes the copy. Not now asks \
             again next time.",
            "Program files must be inside the project folder. A program file that no chip is \
             using is shown in grey at the bottom of the list. You can still edit it.",
        ],
        pictures: &[],
    },
    Section {
        title: "Drawing a circuit",
        text: &[
            "• Place a part: Click it in the palette, then click on the schematic. You can also \
             drag it there. The part stays selected, so each further click places another.",
            "• Find a part: Click a palette heading to open or close that group, or type in the \
             search box. Search also understands other names and uses, such as battery, coil, \
             chip or radio. Press Enter to pick the first match.",
            "• Rotate or mirror: Press R to rotate or X to mirror. This works on a part you are \
             placing and on selected parts.",
            "• Wire: Click a pin to start a wire, then click another pin or a wire to finish \
             it. You can also hold Ctrl to wire for as long as the key is down.",
            "• Junction: Wires that simply cross are not connected. To connect them, add a \
             junction (press J, or choose Junction under Tools).",
            "• Bus: Press B to draw many signals as one thick line. Click to start it, click \
             to turn a corner and double-click to end it. With the Bus tool still chosen, drag a \
             box over a row of pins to join them all to the bus; press R while dragging to \
             reverse the names. Do the same at the other chip, which takes the same names in the \
             same order. A single wire drawn to a bus is named too.",
            "• Bus taps: Where a wire meets a bus it has a name, such as D0. Taps of one name \
             on one bus are connected. Select a tap to rename it, and point at one to see where \
             it goes. Dunbrec 0.13.0 and earlier cannot open a circuit that has a bus.",
            concat!(
                "• Layout circuit: Edit > Layout circuit… redraws the whole circuit tidily, with the ",
                "supply rails along the top, ground at the bottom and new wires. A window asks which ",
                "way the signal runs (left to right, or top to bottom, with the rails down the left) ",
                "and which nets keep a label: only the ones you named, every net, or none, in which ",
                "case nets lose the names you gave them. Dunbrec remembers your choices. Undo ",
                "brings the old drawing back, and probes stay on their nets."
            ),
            concat!(
                "• How a circuit is drawn: Parts go in columns in the order the signal reaches ",
                "them, and wires are routed to cross as little as they can. In a small circuit, neighbouring ",
                "columns are also tried the other way round, and kept if that crosses fewer wires. A chip is put between ",
                "what feeds it and what it feeds, in the order its pins say. A switch, light or ",
                "other part with one pin on a chip pin, and nothing else on that net, goes in a column ",
                "beside the chip, level ",
                "with its pin. Chips of any number of pins and relays are drawn. A pin you left ",
                "alone is left alone: no wire or label is drawn to it."
            ),
            concat!(
                "• Layout and buses: A bus is kept when it joins a row of switches or lights to a ",
                "chip; it is drawn between them with a tap of each net's name at both ends. Any other ",
                "bus, such as one between two chips, is drawn as plain wires. Turning ",
                "labels off draws every bus as plain wires. A group keeps its parts but is opened, ",
                "because the parts may now have others between them."
            ),
            concat!(
                "• When Layout will not: It refuses a circuit with more than 150 parts, or that it ",
                "cannot draw without a part on a part or a wire through one, and says why. Nothing changes then. Very large circuits are drawn as a long ",
                "strip, which is hard to read; the limit is about that, not about time."
            ),
            concat!(
                "• Wire suggestion: Once a wire is started at a pin, or carried on from a corner, a faint wire shows where it ",
                "probably goes: the nearest pin with nothing on it, or a ground symbol for a ground ",
                "pin, or a supply label for a supply pin. Press Tab to draw it. Clicking carries on ",
                "as usual, and nothing is joined unless you press Tab."
            ),
            concat!(
                "• Group: Select some parts and choose Edit > Group (Ctrl+G), then name it. They ",
                "are drawn as one box, with a pin where each wire from outside meets it, named for ",
                "its net if you named it, or else for the part's pin. The ",
                "circuit does not change, so it simulates exactly as before. Select the box and ",
                "choose Collapse or expand group to see inside, Ungroup (Ctrl+Shift+G) to break it ",
                "up. Moving, copying or deleting the box does the same to what is in it. Laying ",
                "out the circuit opens it. A group is not a part you can use again."
            ),
            "• Net label: Press L to name a net. Points with the same name are connected, even \
             with no wire between them.",
            "• Values: Change them in the Properties panel. You can type values such as 4k7, \
             10u or 2.2M.",
            "Every circuit needs a ground, because all voltages are measured from it. You will \
             find it in the palette under Sources and ground. The Checks panel lists any \
             problems, and unconnected pins are circled. It also says when a source is \
             shorted, an LED has no resistor, or logic inputs have nothing driving them.",
        ],
        pictures: &[],
    },
    Section {
        title: "Getting around a circuit",
        text: &[
            "• Zoom: Turn the mouse wheel, or pinch on a touchpad. You can also \
             press + and -, use the buttons at the bottom right, or use the View tab.",
            "• Whole circuit: Press F, or Fit at the bottom right, to see all of it however big \
             it is. Press 0, or Actual size, to go back to 100 %.",
            "• Move: Hold Alt and turn the wheel to scroll up and down, or Shift for left and \
             right (a touchpad scrolls as usual). Drag with the middle button, or use the \
             scroll bars.",
            "• Overview map: While part of the circuit is out of view, a small map in the corner \
             shows all of it, with a frame round what you see. Click or drag on the map to go \
             there. View > Overview map turns it off.",
        ],
        pictures: &[],
    },
    Section {
        title: "Parts",
        text: &[
            "The palette arranges parts in the groups below. Select a part on the schematic to \
             see its notes in Properties. For many parts, these explain how to wire them.",
            "• Sources and ground: Ground; voltage, sine, pulse and current sources; and an \
             antenna (see Radio circuits).",
            "• Passive: Resistors, fuses (blown for good by too much current for too long while the circuit runs), potentiometers, fixed, electrolytic and variable capacitors, \
             inductors and transformers. An electrolytic has a + pin: Dunbrec warns while \
             running if it is backwards or over its voltage rating.",
            "• Switches and relays: Switches, push buttons, 4- and 8-way DIP switches, relays, the CD4066 analog \
             switch and the 74HC4051 multiplexer. Double-click a switch to change it, even while the circuit is running; on a DIP switch, double-click the one you want. A \
             push button stays pressed while you hold the mouse button on it.",
            "• Diodes: General-purpose and zener diodes, specific part numbers such as the \
             1N4148, 1N4001, 1N4007 and 1N5819, a bridge rectifier, an SCR (thyristor) and a triac (an AC switch: its gate must have the sign of MT2). An \
             SCR blocks until a \
             pulse of about 1 mA into its gate (G) turns it on, then stays on until the current \
             through it stops. See the Latching SCR alarm example.",
            "• Transistors: General-purpose bipolar transistors, MOSFETs and JFETs (conducting with the gate at the source, \
             pinched off by taking it below, for an N-channel one), the 2N3904 and \
             2N3906, the BC547B and BC557B, the TIP120 power Darlington (no diode across it, so \
             add one for a coil), the 2N7000 and IRF540N MOSFETs, the 2N5457, 2N5460 and J111 JFETs, and an opto-coupler \
             (see below).",
            "• LEDs and displays: Single LEDs, RGB LEDs (red, green and blue in one package), a 10-segment bar, and 7-segment and 4-digit \
             displays. Always put a resistor in series with an LED, one for each color of an RGB LED.",
            "• Sound: A speaker, an electret microphone and a crystal earphone. None of them \
             uses your computer's audio. The speaker shows how much power it receives. The \
             microphone produces a sine-wave signal and must be powered through a resistor.",
            "• Amplifiers: The 741, LM358, TL072 and NE5532 op-amps and the LM386 audio \
             amplifier. Each op-amp symbol is one amplifier. The LM358, TL072 and NE5532 \
             chips each contain two. Use the LM358 for a circuit on one supply: its inputs \
             and output work down to ground.",
            "• Comparators: The LM393, one of the two in the chip. Its output only pulls \
             down, so it needs a resistor to a positive voltage.",
            "• Voltage regulators: The LM1117 (3.3 V, low dropout), the 7805, 7812 and 7815, the negative 7905, 7912 and 7915, \
             the adjustable LM317 and LM337, and the TL431 shunt regulator. A 78xx needs about 2 V more at IN than \
             it gives out (the LM1117 about 1.2 V); a negative one needs IN that much further below zero. The pins of the \
             negative ones are not in the order of the positive ones.",
            "• Timers and clocks: The NE555 timer, its CMOS version the TLC555, and a clock \
             source.",
            "• Digital: Logic gates, an inverter, a D flip-flop, a 4-bit counter, the 74HC595 \
             shift register, logic switches and logic LEDs. The 74HC595 turns three pins of a \
             microcontroller into eight or more outputs, with shiftOut: tie /SRCLR to 5 V and \
             /OE to ground.",
            "• More logic chips: The 74HC165 (eight inputs read in at once and sent out one at a \
             time), 74HC138 (a 3-bit address picks one of eight outputs, low), CD4511 (a 4-bit \
             code to the segments of a digit), 74HC151 and 74HC157 (multiplexers) and the 74HC14 \
             (six Schmitt-trigger inverters). Enables that are active low read as asserted when \
             left unconnected, so tie them as Properties says. Like the 74HC595, a circuit with \
             them cannot be exported to SPICE.",
            "• Display driver: The MAX7219 (under LEDs and displays) runs up to eight \
             common-cathode digits from three wires, such as a 4-digit display with DIG0 on D4. \
             Its segments need no resistors. A program wakes it, sets how many digits to scan \
             and writes each one: see the example Arduino counter on a 4-digit display. A circuit with \
             it, or with the 74HC595, cannot be exported to \
             SPICE.",
            "• ULN2003: Under Transistors. Seven switches to ground for relays, motors or the \
             digits of a display, driven by 5 V logic.",
            "• Microcontrollers: The ATmega328P, as used on the Arduino Uno and Nano, and the \
             ATmega168 of older boards.",
            "• Connectors: A battery, DC barrel jack, USB power socket, screw terminals and a \
             pin header. Choose what is plugged in under Properties; it is simulated. A \
             connector gives no ground of its own, so add one, usually at the negative pin. \
             Dunbrec warns while running if a supply gives more current than it is made for.",
            "• Controlled sources: The four ideal types (VCVS, VCCS, CCVS and CCCS).",
            "## Opto-couplers",
            "An opto-coupler is an LED and a light-sensitive transistor in one package, like a \
             PC817. Current through the LED lets the transistor pass current, with no electrical \
             connection between the two sides. See the Opto-coupler example.",
            "• Pins: A and K are the LED's anode and cathode; C and E are the transistor's \
             collector and emitter.",
            "• LED: Put a resistor in series with it, as for any LED.",
            "• Transfer ratio: The output current as a percentage of the LED current, until the \
             transistor is fully on. Change it in Properties.",
            "• Speed: It takes a few microseconds to switch, and longer with a large load \
             resistor.",
            "• Ground: Voltages are read from ground, so a side with no connection to it shows \
             odd values. A 1 MΩ resistor from that side to ground gives it a zero.",
            "• Limitations: The transfer ratio does not change with current or temperature, and \
             the voltage the two sides can stand between them is not checked.",
            "## Relays",
            "• Pins: A1 and A2 are the coil, and can be connected either way round. C is the \
             common contact, NC is normally closed and NO is normally open.",
            "• Operation: With the coil off, C is connected to NC. When the coil is energised, \
             C switches to NO, and the coil symbol is filled with color.",
            "• Coil voltage: Choose 5, 12 or 24 V in Properties.",
            "• Pull-in and drop-out: A new relay pulls in at 75% of its coil voltage and drops \
             out when the voltage falls to 10%. The contacts take a few milliseconds to move.",
            "• Protection diode: Connect a diode across the coil, with its cathode to the \
             positive end. Without it, switching the coil off causes a voltage spike of \
             hundreds of volts.",
            "• Driving the coil: A 5 V coil draws about 70 mA, which is too much for a \
             microcontroller pin. Use a transistor to switch it.",
            "• Limitations: Contact bounce and latching relays are not simulated. The DC \
             transfer analysis shows the pull-in voltage but not the lower drop-out voltage.",
        ],
        pictures: &[],
    },
    Section {
        title: "Running a circuit",
        text: &[
            "Press Run or the space bar. While the circuit is running, the toolbar has Pause, \
             Stop and Restart. You can operate switches, adjust potentiometers and change \
             values as it runs. Changing the wiring restarts the simulation.",
            "Speed sets how much simulated time passes in each real second. Auto runs in real \
             time if the circuit has lights, displays, relays, switches or a microcontroller \
             and the oscilloscope, logic analyser and spectrum analyser are closed. With only \
             the spectrum analyser of those open, it runs one of the analyser's readings each \
             second. Otherwise it chooses a speed to suit the oscilloscope. A speed other than \
             Auto is saved with the circuit. If \
             the circuit is too demanding to run at the chosen speed, the toolbar shows what \
             fraction of that speed is being reached.",
            "You can show DC voltages on the schematic while the circuit is stopped, using the \
             option on the Simulate tab. The Values panel lists voltages and currents. A large \
             circuit may take a moment to work out: you can carry on, and the Values panel says \
             Calculating until the new values arrive.",
        ],
        pictures: &[],
    },
    Section {
        title: "Instruments",
        text: &[
            "Open instruments from the Instruments tab or the toolbar. To connect an input, \
             press its Probe button, then click a wire or pin.",
            "• Oscilloscope: Four channels. Set the time per division and each channel's volts \
             per division. AC coupling removes the DC level. The trigger can be Auto, Normal or \
             Single. Each channel shows peak-to-peak, average and RMS voltage, and frequency.",
            "• Multimeter: Measures DC or AC volts between its probe and COM (or ground, if COM \
             is not connected). It can also measure the current through a part that you click.",
            "• Function generator: Controls the output of a voltage source on your schematic.",
            "• Logic analyser: Eight channels for digital signals.",
            "• Spectrum analyser: Shows which frequencies make up one signal. Connect its probe, \
             choose how high a frequency to show, and run the circuit. The plot is in decibels \
             (0 dB is a wave of 1 V to the crest) or in volts. Below it are the steady (DC) part \
             of the signal and its largest peaks.",
            "The analyser works from a stretch of simulated time, which it says in its window. \
             A lower top frequency separates close frequencies better but needs a longer \
             stretch: up to 1 kHz takes 0.8 seconds of simulated time, up to 10 kHz takes 80 \
             milliseconds. With the oscilloscope and logic analyser closed, Speed on Auto runs \
             one such stretch each second. To see harmonics, try the Square wave harmonics \
             example.",
            "Pop out puts an instrument in its own window, which you can move outside the main \
             window. Instruments > Dock all instruments brings them all back.",
        ],
        pictures: &[picture!("oscilloscope"), picture!("logic")],
    },
    Section {
        title: "Analyses",
        text: &[
            "• Bode plotter: Plots gain and phase against frequency, using small signals around \
             the circuit's DC operating point. Choose the input source and connect the output \
             probe.",
            "• DC transfer: Steps a source through a range of values and plots the output.",
            "• Curve tracer: Plots the characteristic curves of a diode, transistor or MOSFET. \
             It tests the device on its own, outside your circuit.",
        ],
        pictures: &[],
    },
    Section {
        title: "Quizzes",
        text: &[
            "Learn > Quizzes opens a tab with a question on the left and a circuit beside it. The circuit is made up fresh with random part values, so the questions do not repeat. Work out the answer, type it as you would on a part (4k7, 10m), and press Check; Dunbrec solves the same circuit with the simulator and compares.",
            "You may probe the circuit while you work, as you would with a meter: click a wire or a pin for its voltage, or a part for the current through it. The count of readings is kept beside the question.",
            "Stuck? “Give me a hint” gives up to three, each stronger than the last: where to look, the rule to use, and the first step worked for this question. Dunbrec keeps your streak of questions solved in a row (showing the working or leaving a question you tried ends it; hints do not), and how each kind has gone, as a gauge and a row of squares at the bottom. With the kind left on “anything”, the ones you find hard come up more often. A wrong answer says how far off it was and whether it was high or low. “Show the working” gives the answer and the sum behind it. Once you have answered, “Explain the theory” opens a window that says why the answer is what it is, which is worth reading after a wrong one. The kinds of question are Ohm's law, power in a resistor, reading a resistor's color bands and a capacitor's printed code (a picture, with nothing to probe), a voltage divider with and without a load, series and parallel resistors, the current in one branch, the current through an LED, the drop across diodes, a transistor's bias and its use as a switch, and inverting and non-inverting op-amp amplifiers; choose one from the list, or leave it on anything.",
        ],
        pictures: &[],
    },
    Section {
        title: "Calculators",
        text: &[
            "Learn > Calculators opens a tab beside your circuits, with a list of small sums on the left. Type values as you would on a part: 4k7, 10u, 2.2M. Answers appear as you type, and each calculator draws a picture of what the sum means, with “What if” lines and a short explanation.",
            "• Ohm's law: Fill in any two of voltage, current, resistance and power. A moving picture shows the current flowing, a graph shows the resistance as a slope, and “What if” lines show what doubling things does.",
            "• Voltage divider: The output of two resistors, with or without a load.",
            "• LED resistor: The resistor for a supply, an LED's drop and the current you want, rounded up to a standard (E24) value.",
            "• RC and RL: Time constant, cutoff and rise time.",
            "• Color code: Bands to value, and value to bands, for resistors of three, four or five bands.",
            "• Capacitor code: The number printed on a small capacitor (104, 47, 4R7, with a tolerance letter such as K) to its value, and a value to its code.",
            "• Series and parallel: The total of any list of resistances.",
        ],
        pictures: &[],
    },
    Section {
        title: "Microcontrollers",
        text: &[
            "Place an ATmega328P (Arduino) from the palette. It has its own 5 V power, so you \
             do not need to wire a supply to it.",
            "The ATmega168 has the same pins with half the memory: 16 KB for the program and \
             1 KB of RAM. To change a chip you have already wired, choose Chip in Properties. \
             A sketch is built again for the new chip. A .hex file must have been compiled for \
             the chip that runs it.",
            "In Properties, choose its program. This can be a new Arduino sketch, a new \
             assembly file, a demo, or a .hex file compiled elsewhere. To make a .hex file in \
             the Arduino IDE, choose Sketch > Export Compiled Binary, and use the file without \
             “with_bootloader” in its name.",
            "Program files open alongside the circuit. They are built when you press Run or \
             Build.",
            "Sketches need the Arduino command-line tool and its AVR core. When you press Run or \
             Build without them, Dunbrec offers to install them: press Install, allow Windows to \
             make changes if it asks, and wait. This needs an internet connection and can take \
             several minutes; Dunbrec then carries on with what you asked for. To install them \
             yourself, run “winget install ArduinoSA.CLI” and then “arduino-cli core install \
             arduino:avr”. Assembly files need no extra software.",
            "A pin is meant for 20 mA at most. If one carries more while the circuit runs, a \
             warning appears beside the speed in the toolbar and in the Values panel.",
            "Not simulated: SPI, I²C, EEPROM, the watchdog timer and serial input.",
        ],
        pictures: &[picture!("arduino")],
    },
    Section {
        title: "Debugging and serial output",
        text: &[
            "• MCU debugger: Open it from the Instruments tab. You can start paused at reset, \
             step one instruction at a time, and view registers and memory.",
            "• Breakpoints: Click beside an instruction in the debugger's listing. In an assembly \
             file you can also click beside a line of code. A C++ sketch takes no breakpoints \
             on its own lines, only on the compiled instructions in the listing.",
            "• Serial monitor: Open it from the Instruments tab. It shows what each \
             microcontroller sends from its TX pin, D1.",
        ],
        pictures: &[],
    },
    Section {
        title: "Radio circuits",
        text: &[
            "Open the Crystal radio example and press Run. Select the variable capacitor, then \
             drag its Setting slider in Properties to tune. There are stations at about 0.07 \
             (800 Hz tone), 0.30 (500 Hz tone) and 0.70 (300 Hz tone). You will not hear \
             anything. Instead, the tone's frequency and voltage are shown beside the earphone.",
            "• Antenna: It supplies its own simulated stations, up to eight, at frequencies up \
             to 100 MHz. They are listed in Properties. The antenna has one pin, and its other \
             end is ground. It behaves like 200 pF in series with 25 Ω. Connecting it directly \
             to a tuned circuit will upset the tuning, so couple it through a small capacitor \
             of about 30 pF.",
            "• Variable capacitor: Used for tuning. Its range is 15 to 365 pF unless you change \
             it.",
            "• Coils: Enter the wire's resistance, usually a few ohms, in the inductor's \
             Properties. At zero, a tuned circuit will be sharper than a real one.",
            "• Detector: Use the 1N34A germanium diode, listed under Diodes. It works with much \
             weaker signals than a silicon diode can.",
            "• Crystal earphone: Connect a resistor of about 47 kΩ across it.",
            "Radio circuits simulate slowly, often a hundred times slower than real time or \
             more, because every cycle of the carrier is calculated. Wait a second or two after \
             pressing Run or retuning for the earphone reading to appear.",
            "On the oscilloscope, use 1 µs per division to see the carrier and 1 ms per \
             division to see the audio. To see the tuning response, use the Bode plotter with \
             the antenna as its input.",
        ],
        pictures: &[],
    },
    Section {
        title: "Parts list",
        text: &[
            "File > Parts list… lists the parts in the current circuit: the quantity of each, \
             their designators, and their values or types. Identical parts share a line.",
            "Print… opens the list in your web browser and shows the print dialog, where you \
             can choose a printer or save a PDF. If the dialog does not appear, press Ctrl+P in \
             the browser.",
            "• Listed separately: Voltage and current sources, controlled sources, clocks, \
             logic switches and logic LEDs, because they are not parts to buy. Ground symbols \
             and junctions are not listed at all.",
            "• Chips: Two LM358, TL072 or NE5532 op-amps, or two LM393 comparators, count as \
             one chip, because each chip holds two. Logic gates, flip-flops and counters are listed by function, not \
             by chip.",
            "• Not included: Switch positions, potentiometer and variable capacitor settings, \
             and ratings such as wattage or maximum voltage, which Dunbrec does not record.",
        ],
        pictures: &[],
    },
    Section {
        title: "Importing and exporting",
        text: &[
            concat!(
                "To bring in a design, choose File > Import SPICE netlist… or Import KiCad ",
                "schematic…. Designs with up to 150 parts are drawn with wires. Larger ones are ",
                "connected using net labels. The original layout of a KiCad schematic is not kept: ",
                "the circuit is drawn the way Layout circuit would draw it, and pins the file ",
                "leaves alone stay unconnected."
            ),
            "File > Export SPICE netlist… saves the circuit for use in other simulators.",
            "• Cannot be exported: Logic parts, microcontrollers, NE555 and TLC555 timers, \
             LM393 comparators and CD4066 switches.",
            "• Relays: Exported with the contacts fixed in the coil-off position, so they will \
             not switch in the other simulator.",
            "• Opto-couplers: Exported as the parts inside, and imported again as those parts. \
             Opto-couplers in other programs' files are not recognised as one part.",
            "• Chips: An op-amp, LM386, 7805 or LM317 exported by Dunbrec is imported as the \
             same chip. If its model has been edited, the parts inside it are imported instead.",
        ],
        pictures: &[],
    },
    Section {
        title: "The assistant",
        text: &[
            "The assistant is optional. It answers questions about your circuit and programs, \
             and can suggest changes. To show it, use View > Panels.",
            "In Preferences, choose one of these: Ollama (a model running on your computer), \
             Claude (using your API key, which is kept in the Windows Credential Manager) or \
             Claude Code (your own installation and sign-in). Your question and circuit are \
             sent to the one you choose.",
            "Small models run with Ollama often get explanations of circuits wrong. Check what \
             they tell you.",
            "With your question it gets the circuit, its checks and programs, the values being \
             shown, and what the open oscilloscope, logic analyser, multimeter and debugger \
             show. It is not sent the spectrum analyser's readings.",
            "Press Enter to send, or Shift+Enter for a new line. A suggested change is made \
             only when you press Apply, and you can reverse it with Undo.",
            "Equations are set out as in a textbook. Right-click one that is on its own line \
             and choose Copy equation to get it as LaTeX. Anything Dunbrec cannot draw, such \
             as a matrix, is shown as it was written.",
            "Parts it adds are drawn beside what they join, with wires, where there is room. \
             Chips and displays with more than eight pins, and parts it cannot place tidily, \
             go below the drawing and are joined by net labels.",
            "The card warns if parts it adds would join the circuit only at ground, or not \
             at all.",
            "It can also move a pin of a part to another net. No part moves: only the wire \
             that serves that pin is replaced, or it is joined by name. If that would disturb \
             any other connection, the card says why and nothing is changed.",
            "It can also suggest a new program for a microcontroller. Apply writes the file \
             beside the circuit and sets the chip to run it. No file is written over: if the \
             name is taken, the new one gets a number after it. Undo gives the chip its old \
             setting back, and the new file stays in the folder.",
        ],
        pictures: &[],
    },
    Section {
        title: "Updates",
        text: &[
            "Help > Check for updates… checks for a newer version of Dunbrec. Dunbrec checks \
             only when you ask, and installs nothing unless you choose Update now.",
            "Update now downloads the new version, with a Cancel button, and checks that it \
             arrived as it was published. It then asks about unsaved work, closes, installs and \
             starts again with your project and open files. Windows asks for an \
             administrator's permission, and names the publisher as unknown.",
            "The installer asks which folder to put Dunbrec in. A newer version goes into the \
             same folder, and Update now does not ask again.",
            "Choosing Keep editing or Cancel at the question about unsaved work, or a save that \
             fails, cancels the update. Close any other copy of Dunbrec when asked to. Anything \
             never saved to a file cannot be opened again.",
            "If the installation is cancelled or fails, the version you had starts again and \
             says why.",
            "A portable copy, or one you built yourself, offers the download page instead.",
        ],
        pictures: &[],
    },
];

/// The guide's window and where the reader is in it.
#[derive(Default)]
pub(crate) struct Guide {
    pub open: bool,
    /// A section chosen in the contents, until it has been scrolled to.
    wanted: Option<usize>,
    /// The section being read.
    reading: usize,
    pictures: HashMap<&'static str, TextureHandle>,
}

/// Every section's title, the keys last.
fn titles() -> impl Iterator<Item = &'static str> {
    GUIDE.iter().map(|s| s.title).chain([KEYS])
}

impl Guide {
    /// Open the window, in front of any other.
    pub(crate) fn bring_up(&mut self, ctx: &egui::Context) {
        self.open = true;
        let layer = egui::LayerId::new(egui::Order::Middle, egui::Id::new(TITLE));
        ctx.move_to_top(layer);
    }

    /// Draw the window, if it is open. `keys` are the shortcuts and what they
    /// do.
    pub(crate) fn show(&mut self, ctx: &egui::Context, keys: &[(&str, &str)]) {
        if !self.open {
            return;
        }
        let screen = ctx.content_rect();
        // Large, for reading, with room around it where there is any.
        let size = vec2(
            (screen.width() - 80.0).clamp(360.0, 920.0),
            (screen.height() - 120.0).max(260.0),
        );
        let mut open = true;
        egui::Window::new(TITLE)
            .id(egui::Id::new(TITLE))
            .open(&mut open)
            .collapsible(false)
            .default_size(size)
            .pivot(egui::Align2::CENTER_CENTER)
            .default_pos(screen.center())
            .show(ctx, |ui| {
                let row = ui.available_size().max(vec2(360.0, 200.0));
                ui.allocate_ui_with_layout(row, Layout::left_to_right(Align::Min), |ui| {
                    ui.set_height(row.y);
                    ui.vertical(|ui| {
                        ui.set_width(CONTENTS);
                        self.contents(ui, row.y);
                    });
                    ui.separator();
                    ui.vertical(|ui| self.text(ui, row.y, keys));
                });
            });
        self.open = open;
    }

    fn contents(&mut self, ui: &mut Ui, height: f32) {
        ui.label(RichText::new("Contents").strong().size(16.0));
        ui.add_space(4.0);
        ScrollArea::vertical()
            .id_salt("guide-contents")
            .max_height(height - 28.0)
            .auto_shrink([false, false])
            .show(ui, |ui| {
                for (i, title) in titles().enumerate() {
                    let text = RichText::new(title).size(14.5);
                    if ui.selectable_label(self.reading == i, text).clicked() {
                        self.wanted = Some(i);
                    }
                }
            });
    }

    fn text(&mut self, ui: &mut Ui, height: f32, keys: &[(&str, &str)]) {
        ScrollArea::vertical()
            .id_salt("guide-text")
            .max_height(height)
            .auto_shrink([false, false])
            .show(ui, |ui| {
                // A margin before the window's edge and the scroll bar.
                ui.set_max_width(ui.available_width() - 14.0);
                // The section being read is the last whose title has reached
                // the top.
                let top = ui.clip_rect().top() + 40.0;
                let mut reading = 0;
                for (i, title) in titles().enumerate() {
                    let heading = ui.label(RichText::new(title).strong().size(19.0));
                    if heading.rect.top() <= top {
                        reading = i;
                    }
                    if self.wanted == Some(i) {
                        heading.scroll_to_me(Some(Align::TOP));
                        self.wanted = None;
                    }
                    ui.add_space(4.0);
                    match GUIDE.get(i) {
                        Some(section) => self.section(ui, section),
                        None => key_list(ui, keys),
                    }
                    ui.add_space(18.0);
                }
                // So that the last sections can be brought to the top too.
                ui.add_space(height * 0.7);
                self.reading = reading;
            });
    }

    fn section(&mut self, ui: &mut Ui, section: &Section) {
        for text in section.text {
            paragraph(ui, text);
            ui.add_space(5.0);
        }
        for picture in section.pictures {
            self.picture(ui, picture);
            ui.add_space(6.0);
        }
    }

    /// A picture no wider than the text, read when first shown.
    fn picture(&mut self, ui: &mut Ui, picture: &Picture) {
        let texture = self.pictures.entry(picture.name).or_insert_with(|| {
            // Smoothed, as it is shown smaller than it is.
            let smooth =
                egui::TextureOptions::LINEAR.with_mipmap_mode(Some(egui::TextureFilter::Linear));
            ui.ctx()
                .load_texture(picture.name, decode(picture.png), smooth)
        });
        let full: Vec2 = texture.size_vec2();
        let width = full.x.min(ui.available_width());
        let size = full * (width / full.x.max(1.0));
        ui.add(egui::Image::new((texture.id(), size)));
    }
}

/// A subheading, an item of a list or a plain paragraph.
fn paragraph(ui: &mut Ui, text: &str) {
    if let Some(title) = text.strip_prefix(SUBHEADING) {
        ui.add_space(6.0);
        ui.label(RichText::new(title).strong().size(16.0));
    } else if let Some(item) = text.strip_prefix(ITEM) {
        // Beside its bullet, so that further lines are indented too.
        ui.horizontal_top(|ui| {
            ui.add_space(4.0);
            ui.label(RichText::new("•").size(SIZE));
            let item = item_text(ui.visuals(), item);
            ui.add(egui::Label::new(item).wrap());
        });
    } else {
        ui.label(RichText::new(text).size(SIZE));
    }
}

/// An item of a list, what comes before its first ": " standing out.
fn item_text(visuals: &Visuals, item: &str) -> LayoutJob {
    let end = item.find(": ").map_or(0, |colon| colon + 1);
    let (term, rest) = item.split_at(end);
    let mut job = LayoutJob::default();
    for (part, color) in [
        (term, visuals.strong_text_color()),
        (rest, visuals.text_color()),
    ] {
        let format = TextFormat::simple(FontId::proportional(SIZE), color);
        job.append(part, 0.0, format);
    }
    job
}

fn decode(png: &[u8]) -> egui::ColorImage {
    let image = image::load_from_memory(png)
        .map(|i| i.to_rgba8())
        .unwrap_or_default();
    let size = [image.width() as usize, image.height() as usize];
    egui::ColorImage::from_rgba_unmultiplied(size, image.as_raw())
}

fn key_list(ui: &mut Ui, keys: &[(&str, &str)]) {
    egui::Grid::new("guide-keys")
        .num_columns(2)
        .striped(true)
        .show(ui, |ui| {
            for (key, what) in keys {
                ui.label(RichText::new(*key).monospace().size(13.5));
                ui.label(RichText::new(*what).size(SIZE));
                ui.end_row();
            }
        });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_section_has_text_and_a_title_of_its_own() {
        let mut all: Vec<&str> = titles().collect();
        let count = all.len();
        all.sort_unstable();
        all.dedup();
        assert_eq!(all.len(), count);
        for section in GUIDE {
            assert!(!section.text.is_empty(), "{}", section.title);
        }
    }

    #[test]
    fn no_paragraph_has_stray_spaces() {
        for text in GUIDE.iter().flat_map(|s| s.text) {
            assert!(!text.contains("  ") && text.trim() == *text, "{text:?}");
        }
    }

    #[test]
    fn the_term_of_a_list_item_stands_out() {
        let visuals = Visuals::light();
        let job = item_text(&visuals, "Wire: Click a pin: any pin.");
        assert_eq!(job.text, "Wire: Click a pin: any pin.");
        let term = &job.sections[0];
        assert_eq!(&job.text[crate::code_ui::span(&term.byte_range)], "Wire:");
        assert_eq!(term.format.color, visuals.strong_text_color());
        assert_eq!(job.sections[1].format.color, visuals.text_color());
    }

    #[test]
    fn the_pictures_can_be_read() {
        let pictures: Vec<&Picture> = GUIDE.iter().flat_map(|s| s.pictures).collect();
        assert_eq!(pictures.len(), 3);
        for picture in pictures {
            let [width, height] = decode(picture.png).size;
            assert!(width > 800 && height > 500, "{}", picture.name);
        }
    }

    #[test]
    fn the_parts_section_names_every_palette_group() {
        let parts = GUIDE.iter().find(|s| s.title == "Parts").unwrap();
        let text = parts.text.join(" ");
        for (group, _) in crate::library::palette_groups("") {
            assert!(text.contains(group), "{group}");
        }
    }
}
