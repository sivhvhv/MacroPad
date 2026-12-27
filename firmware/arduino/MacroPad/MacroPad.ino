// MacroPad-Firmware 2 für Arduino (Uno, Nano, Mega, Leonardo, Micro, Pro Micro)
// und den klassischen ESP32. Pins und Makros überträgt die MacroPad-App.
//
// Leonardo/Micro/Pro Micro sind selbst eine USB-Tastatur und speichern die
// Makros im EEPROM. Uno, Nano, Mega und ESP32 können das nicht: Sie melden die
// Tasten an die App, und die App führt das Makro auf dem PC aus.

#include <Arduino.h>
#include <EEPROM.h>

#if defined(__AVR_ATmega32U4__)
  #define NATIVE_HID 1
  #include <HID.h>
#elif defined(__AVR__) || defined(CONFIG_IDF_TARGET_ESP32)
  #define NATIVE_HID 0
#else
  #error "Nicht unterstützt. Boards wie ESP32-S2/S3 und RP2040 nutzen die CircuitPython-Firmware."
#endif

#if defined(ARDUINO_AVR_UNO)
  #define BOARD_NAME "Arduino Uno"
#elif defined(ARDUINO_AVR_NANO)
  #define BOARD_NAME "Arduino Nano"
#elif defined(ARDUINO_AVR_MEGA2560)
  #define BOARD_NAME "Arduino Mega"
#elif defined(ARDUINO_AVR_LEONARDO)
  #define BOARD_NAME "Arduino Leonardo / Pro Micro"
#elif defined(ARDUINO_AVR_MICRO)
  #define BOARD_NAME "Arduino Micro"
#elif defined(CONFIG_IDF_TARGET_ESP32)
  #define BOARD_NAME "ESP32"
#else
  #define BOARD_NAME "Arduino"
#endif

const uint8_t MAX_KEYS = 20;
const uint8_t MAX_ENCODERS = 4;
const uint8_t NO_SWITCH = 255;
const uint8_t DEBOUNCE_MS = 8;

// EEPROM: 'M' 'P' 2 | Tasten | Encoder | Profil-Taste | Pins ... | ab 40 Makros
const int ADDR_PINS = 6;
const int ADDR_MACROS = 40;
const int STORAGE_SIZE = 1024;

uint8_t keyCount = 0, encoderCount = 0, switchKey = NO_SWITCH;
uint8_t keyPins[MAX_KEYS];
bool keyPressed[MAX_KEYS];
uint32_t keyChanged[MAX_KEYS];
uint8_t encoderPins[MAX_ENCODERS][2];
uint8_t encoderState[MAX_ENCODERS];
int8_t encoderPosition[MAX_ENCODERS];

char line[128];
uint8_t lineLength = 0;
bool scanning = false;
uint32_t lastMessage = 0;

// --- Pins -------------------------------------------------------------------

#if defined(CONFIG_IDF_TARGET_ESP32)
// Ohne Flash (6-11), PSRAM (16, 17), USB-Seriell (1, 3) und reine Eingänge (34-39).
const uint8_t SCAN_PINS[] = {0, 2, 4, 5, 12, 13, 14, 15, 18, 19, 21, 22, 23, 25, 26, 27, 32, 33};
const uint8_t SCAN_COUNT = sizeof(SCAN_PINS);
uint8_t scanPin(uint8_t index) { return SCAN_PINS[index]; }
bool usablePin(uint8_t) { return true; }
#else
#if NATIVE_HID
const uint8_t SCAN_COUNT = 24;  // darüber liegen nur doppelte Namen
#else
const uint8_t SCAN_COUNT = NUM_DIGITAL_PINS;
#endif
uint8_t scanPin(uint8_t index) { return index; }
bool usablePin(uint8_t pin) {
#if NATIVE_HID
  return pin != 13 && pin != 17;            // LEDs
#else
  return pin > 1 && pin != LED_BUILTIN;     // 0 und 1 sind die USB-Verbindung
#endif
}
#endif

uint8_t scanState[(SCAN_COUNT + 7) / 8];

// --- Speicher ---------------------------------------------------------------

void storageWrite(int address, uint8_t value) {
#if defined(ESP32)
  EEPROM.write(address, value);
#else
  EEPROM.update(address, value);  // schont das EEPROM
#endif
}

void storageCommit() {
#if defined(ESP32)
  EEPROM.commit();
#endif
}

void startPins() {
  for (uint8_t i = 0; i < keyCount; i++) {
    pinMode(keyPins[i], INPUT_PULLUP);
    keyPressed[i] = false;
    keyChanged[i] = 0;
  }
  for (uint8_t i = 0; i < encoderCount; i++) {
    pinMode(encoderPins[i][0], INPUT_PULLUP);
    pinMode(encoderPins[i][1], INPUT_PULLUP);
    encoderState[i] = 0;
    encoderPosition[i] = 0;
  }
}

void loadHardware() {
  keyCount = encoderCount = 0;
  switchKey = NO_SWITCH;
  if (EEPROM.read(0) != 'M' || EEPROM.read(1) != 'P' || EEPROM.read(2) != 2) return;
  keyCount = min(EEPROM.read(3), MAX_KEYS);
  encoderCount = min(EEPROM.read(4), MAX_ENCODERS);
  switchKey = EEPROM.read(5);
  int address = ADDR_PINS;
  for (uint8_t i = 0; i < keyCount; i++) keyPins[i] = EEPROM.read(address++);
  for (uint8_t i = 0; i < encoderCount; i++) {
    encoderPins[i][0] = EEPROM.read(address++);
    encoderPins[i][1] = EEPROM.read(address++);
  }
}

// --- USB-Tastatur (nur ATmega32U4) ------------------------------------------

#if NATIVE_HID
const uint8_t REPORT_KEYBOARD = 2, REPORT_MEDIA = 3;

const uint8_t HID_DESCRIPTOR[] PROGMEM = {
  0x05, 0x01, 0x09, 0x06, 0xA1, 0x01, 0x85, REPORT_KEYBOARD,
  0x05, 0x07, 0x19, 0xE0, 0x29, 0xE7, 0x15, 0x00, 0x25, 0x01, 0x75, 0x01, 0x95, 0x08, 0x81, 0x02,
  0x95, 0x01, 0x75, 0x08, 0x81, 0x03,
  0x95, 0x06, 0x75, 0x08, 0x15, 0x00, 0x26, 0xDD, 0x00, 0x19, 0x00, 0x29, 0xDD, 0x81, 0x00, 0xC0,
  0x05, 0x0C, 0x09, 0x01, 0xA1, 0x01, 0x85, REPORT_MEDIA,
  0x15, 0x00, 0x26, 0xFF, 0x03, 0x19, 0x00, 0x2A, 0xFF, 0x03, 0x75, 0x10, 0x95, 0x01, 0x81, 0x00, 0xC0
};

struct HidSetup {
  // Muss vor der USB-Anmeldung passieren, deshalb im Konstruktor.
  HidSetup() {
    static HIDSubDescriptor node(HID_DESCRIPTOR, sizeof(HID_DESCRIPTOR));
    HID().AppendDescriptor(&node);
  }
} hidSetup;

uint8_t heldMods[MAX_KEYS], heldCode[MAX_KEYS];
uint8_t profile = 0;

// Sendet alles, was gerade gehalten wird, plus optional einen weiteren Anschlag.
void sendKeyboard(uint8_t mods, uint8_t code) {
  uint8_t report[8] = {mods, 0, 0, 0, 0, 0, 0, 0};
  uint8_t used = 2;
  if (code) report[used++] = code;
  for (uint8_t i = 0; i < keyCount; i++) {
    report[0] |= heldMods[i];
    if (heldCode[i] && heldCode[i] != code && used < 8) report[used++] = heldCode[i];
  }
  HID().SendReport(REPORT_KEYBOARD, report, sizeof(report));
}

void sendMedia(uint16_t code) { HID().SendReport(REPORT_MEDIA, &code, 2); }

uint16_t read16(int address) { return EEPROM.read(address) | (uint16_t)EEPROM.read(address + 1) << 8; }

// Makros: Anzahl Profile | Aktionen je Profil | je Aktion: Art, Länge (2), Daten
bool findAction(uint8_t slot, uint8_t &mode, int &start, int &end) {
  uint8_t profiles = EEPROM.read(ADDR_MACROS), slots = EEPROM.read(ADDR_MACROS + 1);
  if (profiles == 0 || profiles == 255 || slots != keyCount + 2 * encoderCount) return false;
  if (profile >= profiles) profile = 0;
  int address = ADDR_MACROS + 2;
  for (uint16_t skip = (uint16_t)profile * slots + slot; skip > 0; skip--) {
    address += 3 + read16(address + 1);
    if (address >= STORAGE_SIZE) return false;
  }
  mode = EEPROM.read(address);
  start = address + 3;
  end = start + read16(address + 1);
  return end <= STORAGE_SIZE;
}

void stroke(uint8_t mods, uint8_t code) {
  sendKeyboard(mods, code);
  delay(4);
  sendKeyboard(0, 0);
  delay(4);
}

void runMacro(int address, int end) {
  while (address < end) {
    switch (EEPROM.read(address++)) {
      case 1:  // Taste: Modifier, Code
        stroke(EEPROM.read(address), EEPROM.read(address + 1));
        address += 2;
        break;
      case 2: {  // Text: Anzahl, dann je Zeichen Modifier und Code
        uint8_t count = EEPROM.read(address++);
        for (; count > 0; count--, address += 2) stroke(EEPROM.read(address), EEPROM.read(address + 1));
        break;
      }
      case 3:  // Medientaste
        sendMedia(read16(address));
        delay(10);
        sendMedia(0);
        address += 2;
        break;
      case 4:  // Pause in ms
        delay(read16(address));
        address += 2;
        break;
      default:
        return;
    }
  }
}

void changeProfile(int8_t by) {
  uint8_t profiles = EEPROM.read(ADDR_MACROS);
  if (profiles && profiles != 255) profile = (profile + profiles + by) % profiles;
}

void onKey(uint8_t index, bool pressed) {
  if (index == switchKey) {
    if (pressed) changeProfile(1);
    return;
  }
  if (!pressed) {
    if (heldMods[index] || heldCode[index]) {
      heldMods[index] = heldCode[index] = 0;
      sendKeyboard(0, 0);
    }
    sendMedia(0);
    return;
  }
  uint8_t mode;
  int start, end;
  if (!findAction(index, mode, start, end)) return;
  if (mode == 1 && end - start >= 2) {
    heldMods[index] = EEPROM.read(start);
    heldCode[index] = EEPROM.read(start + 1);
    sendKeyboard(0, 0);
  } else if (mode == 2 && end - start >= 2) {
    sendMedia(read16(start));
  } else if (mode == 3) {
    runMacro(start, end);
  } else if (mode == 4) {
    changeProfile(1);
  }
}

void onTurn(uint8_t index, int8_t direction) {
  uint8_t mode;
  int start, end;
  if (!findAction(keyCount + index * 2 + (direction > 0 ? 1 : 0), mode, start, end)) return;
  if (mode == 1 && end - start >= 2) {
    stroke(EEPROM.read(start), EEPROM.read(start + 1));
  } else if (mode == 2 && end - start >= 2) {
    sendMedia(read16(start));
    delay(10);
    sendMedia(0);
  } else if (mode == 3) {
    runMacro(start, end);
  } else if (mode == 4) {
    changeProfile(direction);
  }
}

#else  // Tasten an die App melden

void sendEvent(const __FlashStringHelper *name, uint8_t index, int8_t value) {
  Serial.print(F("MP:{\"ev\":\""));
  Serial.print(name);
  Serial.print(F("\",\"n\":"));
  Serial.print(index);
  Serial.print(F(",\"v\":"));
  Serial.print(value);
  Serial.println('}');
}

void onKey(uint8_t index, bool pressed) { sendEvent(F("key"), index, pressed ? 1 : 0); }
void onTurn(uint8_t index, int8_t direction) { sendEvent(F("turn"), index, direction); }
#endif

// --- Eingänge ---------------------------------------------------------------

void readInputs() {
  uint32_t now = millis();
  for (uint8_t i = 0; i < keyCount; i++) {
    bool pressed = digitalRead(keyPins[i]) == LOW;
    if (pressed != keyPressed[i] && now - keyChanged[i] >= DEBOUNCE_MS) {
      keyPressed[i] = pressed;
      keyChanged[i] = now;
      onKey(i, pressed);
    }
  }
  for (uint8_t i = 0; i < encoderCount; i++) {
    // Beim Rechtsdrehen schaltet A vor B: 0 -> 1 -> 2 -> 3 -> 0
    bool a = digitalRead(encoderPins[i][0]) == LOW, b = digitalRead(encoderPins[i][1]) == LOW;
    uint8_t state = a ? (b ? 2 : 1) : (b ? 3 : 0);
    if (state == encoderState[i]) continue;
    uint8_t step = (state - encoderState[i]) & 3;
    encoderPosition[i] += step == 1 ? 1 : step == 3 ? -1 : 0;
    encoderState[i] = state;
    if (state == 0) {
      int8_t position = encoderPosition[i];
      encoderPosition[i] = 0;
      if (position >= 2) onTurn(i, 1);
      else if (position <= -2) onTurn(i, -1);
    }
  }
}

// --- Verbindung zur App -----------------------------------------------------

void sendId() {
  Serial.print(F("MP:{\"ev\":\"id\",\"fw\":2,\"kind\":\"arduino\",\"board\":\"" BOARD_NAME "\",\"hid\":"));
  Serial.print(NATIVE_HID);
  Serial.print(F(",\"space\":"));
  Serial.print(STORAGE_SIZE - ADDR_MACROS);
  Serial.print(F(",\"switch\":"));
  Serial.print(switchKey == NO_SWITCH ? -1 : (int)switchKey);
  Serial.print(F(",\"keys\":["));
  for (uint8_t i = 0; i < keyCount; i++) {
    if (i) Serial.print(',');
    Serial.print(keyPins[i]);
  }
  Serial.print(F("],\"encoders\":["));
  for (uint8_t i = 0; i < encoderCount * 2; i++) {
    if (i) Serial.print(',');
    Serial.print(encoderPins[i / 2][i % 2]);
  }
  Serial.println(F("]}"));
}

void startScan() {
  scanning = true;
  Serial.print(F("MP:{\"ev\":\"scan\",\"pins\":["));
  bool first = true;
  for (uint8_t i = 0; i < SCAN_COUNT; i++) {
    uint8_t pin = scanPin(i);
    if (!usablePin(pin)) continue;
    pinMode(pin, INPUT_PULLUP);
    if (!first) Serial.print(',');
    first = false;
    Serial.print(pin);
  }
  Serial.println(F("]}"));
  delay(5);
  for (uint8_t i = 0; i < SCAN_COUNT; i++) {
    bitWrite(scanState[i / 8], i % 8, usablePin(scanPin(i)) && digitalRead(scanPin(i)));
  }
}

void scanInputs() {
  for (uint8_t i = 0; i < SCAN_COUNT; i++) {
    uint8_t pin = scanPin(i);
    if (!usablePin(pin)) continue;
    bool value = digitalRead(pin);
    if (value == bitRead(scanState[i / 8], i % 8)) continue;
    bitWrite(scanState[i / 8], i % 8, value);
    Serial.print(F("MP:{\"ev\":\"pin\",\"pin\":"));
    Serial.print(pin);
    Serial.print(F(",\"v\":"));
    Serial.print(value ? 1 : 0);
    Serial.print(F(",\"t\":"));
    Serial.print(millis());
    Serial.println('}');
  }
}

void endScan() {
  scanning = false;
  startPins();
}

void reply(bool ok) {
  Serial.println(ok ? F("MP:{\"ev\":\"ok\"}") : F("MP:{\"ev\":\"error\"}"));
}

// "HW <Tasten> <Pins...> <Encoder> <A B ...> <Profil-Taste>"
bool setHardware(char *text) {
  int values[2 + MAX_KEYS + 2 * MAX_ENCODERS + 1];
  const uint8_t limit = sizeof(values) / sizeof(values[0]);
  uint8_t count = 0;
  for (char *part = strtok(text, " "); part; part = strtok(NULL, " ")) {
    if (count == limit) return false;
    values[count++] = atoi(part);
  }
  if (count < 3 || values[0] < 0 || values[0] > MAX_KEYS) return false;
  uint8_t keys = values[0];
  if (count < keys + 3) return false;
  int enc = values[1 + keys];
  if (enc < 0 || enc > MAX_ENCODERS || count != 3 + keys + 2 * enc) return false;

  int address = ADDR_PINS;
  for (uint8_t i = 0; i < keys; i++) storageWrite(address++, values[1 + i]);
  for (uint8_t i = 0; i < 2 * enc; i++) storageWrite(address++, values[2 + keys + i]);
  storageWrite(0, 'M');
  storageWrite(1, 'P');
  storageWrite(2, 2);
  storageWrite(3, keys);
  storageWrite(4, enc);
  storageWrite(5, values[count - 1] < 0 ? NO_SWITCH : values[count - 1]);
  storageCommit();
  loadHardware();
  startPins();
  return true;
}

int hexDigit(char c) {
  if (c >= '0' && c <= '9') return c - '0';
  if (c >= 'a' && c <= 'f') return c - 'a' + 10;
  return -1;
}

// "W <Position> <Hex>" schreibt einen Teil der Makros.
bool writeMacros(char *text) {
  char *hex;
  long offset = strtol(text, &hex, 10);
  if (offset < 0 || *hex++ != ' ') return false;
  long address = ADDR_MACROS + offset;
  for (; hex[0] && hex[1]; hex += 2) {
    int high = hexDigit(hex[0]), low = hexDigit(hex[1]);
    if (high < 0 || low < 0 || address >= STORAGE_SIZE) return false;
    storageWrite(address++, high << 4 | low);
  }
  return true;
}

void handleLine() {
  lastMessage = millis();
  if (!strcmp(line, "MP?")) sendId();
  else if (!strcmp(line, "SCAN")) startScan();
  else if (!strcmp(line, "END")) endScan();
  else if (!strncmp(line, "HW ", 3)) reply(setHardware(line + 3));
  else if (!strncmp(line, "W ", 2)) reply(writeMacros(line + 2));
}

void readSerial() {
  while (Serial.available()) {
    char c = Serial.read();
    if (c == '\n' || c == '\r') {
      line[lineLength] = 0;
      if (lineLength) handleLine();
      lineLength = 0;
    } else if (lineLength < sizeof(line) - 1) {
      line[lineLength++] = c;
    }
  }
}

void setup() {
  Serial.begin(115200);
#if defined(ESP32)
  EEPROM.begin(STORAGE_SIZE);
#endif
  loadHardware();
  startPins();
}

void loop() {
  readSerial();
  if (scanning) {
    scanInputs();
    if (millis() - lastMessage > 10000) endScan();  // App wurde geschlossen
  } else {
    readInputs();
  }
}
