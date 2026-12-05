// Counter: counts on a 4-digit display driven by a MAX7219.
// Join D11 to its DIN, D13 to its CLK and D10 to its LOAD, DIG0 to the
// display's rightmost digit (D4) up to DIG3 to the leftmost (D1), and the
// segments A to DP to a to dp. The display has common cathodes.
// After a change, just press Run: Dunbrec builds the sketch first.

// ----------------------------------------------------------------------
// Settings: change these.

const unsigned long STEP_MS = 100;   // time between counts, in milliseconds
const byte BRIGHTNESS = 15;          // 0 (dim) to 15 (bright)
// ----------------------------------------------------------------------

const int DIN_PIN = 11;
const int CLK_PIN = 13;
const int LOAD_PIN = 10;
const byte BLANK = 15;               // the chip's number for an unlit digit

// Send one register of the MAX7219 a value.
void send(byte reg, byte value) {
  digitalWrite(LOAD_PIN, LOW);
  shiftOut(DIN_PIN, CLK_PIN, MSBFIRST, reg);
  shiftOut(DIN_PIN, CLK_PIN, MSBFIRST, value);
  digitalWrite(LOAD_PIN, HIGH);   // LOAD takes the 16 bits
}

unsigned int count = 0;

void setup() {
  digitalWrite(LOAD_PIN, HIGH);
  pinMode(LOAD_PIN, OUTPUT);
  pinMode(DIN_PIN, OUTPUT);
  pinMode(CLK_PIN, OUTPUT);
  send(0x0F, 0);            // display test off
  send(0x0B, 3);            // scan four digits
  send(0x0A, BRIGHTNESS);
  send(0x09, 0x0F);         // the chip turns numbers into segments
  send(0x0C, 1);            // wake it
}

void loop() {
  // Thousands first. A zero with nothing but zeros to its left is left
  // blank; the ones always show. Digit register 1 is the rightmost.
  unsigned int place = 1000;
  for (byte digit = 4; digit >= 1; digit--) {
    bool leading = digit > 1 && count < place;
    send(digit, leading ? BLANK : count / place % 10);
    place /= 10;
  }
  delay(STEP_MS);
  count = (count + 1) % 10000;
}
