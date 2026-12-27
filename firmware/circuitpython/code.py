# MacroPad firmware 2 (CircuitPython)
# Pins, images and key assignments are stored in /config.json and written by
# the MacroPad app. There is no need to change this file.

import binascii
import gc
import json
import os
import sys
import time

import board
import busio
import digitalio
import displayio
import keypad
import microcontroller
import supervisor
import usb_hid

from adafruit_hid.consumer_control import ConsumerControl
from adafruit_hid.keyboard import Keyboard

RAM_RESERVE = 30000  # this much RAM always stays free besides the images

# --- Configuration ----------------------------------------------------------

# Layout of the original Pico pad, in case config.json names no hardware.
DEFAULT_HARDWARE = {
    "keys": ["GP2", "GP3", "GP4", "GP5", "GP6", "GP7"],
    "switch": 5,
    "encoders": [],
    "display": {
        "type": "st7789", "width": 240, "height": 135,
        "rowstart": 40, "colstart": 53, "rotation": 270,
        "pins": {"sck": "GP18", "mosi": "GP19", "cs": "GP17",
                 "dc": "GP16", "rst": "GP20", "bl": "GP21"},
    },
}


def load_config():
    for path in ("/config.json", "/config.bak"):
        try:
            with open(path, "r") as file:
                config = json.load(file)
            if config["profiles"]:
                if not config.get("hardware"):
                    config["hardware"] = DEFAULT_HARDWARE
                    DEFAULT_HARDWARE["display"]["flip"] = config.get("rotation") == 90
                return config
        except (OSError, ValueError, KeyError, TypeError) as error:
            print(path, "not readable:", repr(error))
    return {
        "hardware": {"keys": [], "switch": -1, "encoders": [], "display": None},
        "profiles": [{"name": "Set up with the app"}],
    }


def pin(name):
    return getattr(board, name)


# --- Display ----------------------------------------------------------------

resources = []  # pins in use that the hardware test has to release


def ssd1306_init(height):
    commands = (
        (0xAE,), (0x20, 0x00), (0x81, 0xCF), (0xA1,), (0xA6,), (0xC8,),
        (0xA8, height - 1), (0xD3, 0x00), (0x40,), (0xD5, 0x80), (0xD9, 0xF1),
        (0xDA, 0x02 if height == 32 else 0x12), (0xDB, 0x40), (0x8D, 0x14), (0xAF,),
    )
    data = bytearray()
    for command in commands:
        data.append(command[0])
        data.append(len(command) - 1)
        data.extend(bytes(command[1:]))
    return bytes(data)


def open_display(info):
    """Start the display from the configuration. Return (display, backlight)."""
    rotation = (info.get("rotation", 0) + (180 if info.get("flip") else 0)) % 360
    kind = info["type"]
    if kind == "builtin":
        screen = board.DISPLAY
        if info.get("flip"):
            screen.rotation = (screen.rotation + 180) % 360
        return screen, None

    displayio.release_displays()
    pins = info["pins"]
    if kind == "ssd1306":
        import busdisplay
        import i2cdisplaybus

        i2c = busio.I2C(pin(pins["scl"]), pin(pins["sda"]), frequency=400000)
        resources.append(i2c)
        bus = i2cdisplaybus.I2CDisplayBus(i2c, device_address=info.get("address", 0x3C))
        return busdisplay.BusDisplay(
            bus, ssd1306_init(info["height"]),
            width=info["width"], height=info["height"], rotation=rotation,
            color_depth=1, grayscale=True, pixels_in_byte_share_row=False,
            set_column_command=0x21, set_row_command=0x22,
            data_as_commands=True, single_byte_bounds=True,
        ), None

    if kind == "st7789":
        import adafruit_st7789
        import fourwire

        light = None
        if pins.get("bl"):
            light = digitalio.DigitalInOut(pin(pins["bl"]))
            light.switch_to_output(False)  # stays off until there is an image
            resources.append(light)
        spi = busio.SPI(pin(pins["sck"]), MOSI=pin(pins["mosi"]))
        resources.append(spi)
        bus = fourwire.FourWire(
            spi, command=pin(pins["dc"]),
            chip_select=pin(pins["cs"]) if pins.get("cs") else None,
            reset=pin(pins["rst"]) if pins.get("rst") else None,
        )
        return adafruit_st7789.ST7789(
            bus, width=info["width"], height=info["height"], rotation=rotation,
            rowstart=info.get("rowstart", 0), colstart=info.get("colstart", 0),
        ), light
    raise ValueError("unknown display: " + kind)


def load_picture(path):
    """Load the image into RAM; if there is no room, show it from flash."""
    size = os.stat(path)[6]
    gc.collect()
    if gc.mem_free() > size + RAM_RESERVE:
        import adafruit_imageload

        try:
            bitmap, palette = adafruit_imageload.load(
                path, bitmap=displayio.Bitmap, palette=displayio.Palette
            )
            return displayio.TileGrid(bitmap, pixel_shader=palette)
        except MemoryError:
            gc.collect()
    bitmap = displayio.OnDiskBitmap(path)
    return displayio.TileGrid(bitmap, pixel_shader=bitmap.pixel_shader)


def text_picture(text):
    """Fallback if a profile has no (readable) image: the profile name."""
    import terminalio
    from adafruit_display_text import label

    text = text or "Profile"
    return label.Label(
        terminalio.FONT,
        text=text,
        scale=max(1, min(3, display.width // (6 * len(text) + 6))),
        anchor_point=(0.5, 0.5),
        anchored_position=(display.width // 2, display.height // 2),
    )


def build_screen(profile):
    screen = displayio.Group()
    path = profile.get("image")
    if path:
        try:
            screen.append(load_picture(path))
            return screen
        except Exception as error:  # a broken image must not stop the pad
            print("Image", path, "cannot be loaded:", repr(error))
    screen.append(text_picture(profile.get("name", "")))
    return screen


def show_profile(index):
    global current
    current = index % len(profiles)
    if screens:
        display.root_group = screens[current]
        display.refresh()


# --- Keys and macros --------------------------------------------------------


def tap(codes):
    keyboard.press(*codes)
    time.sleep(0.01)
    keyboard.release(*codes)


def type_sequence(hexdata):
    """Two bytes per character: modifier bits and key code."""
    data = binascii.unhexlify(hexdata)
    for pos in range(0, len(data), 2):
        codes = [0xE0 + bit for bit in range(8) if data[pos] & (1 << bit)]
        codes.append(data[pos + 1])
        keyboard.press(*codes)
        keyboard.release(*codes)


def run_macro(steps):
    for step in steps:
        kind = step["t"]
        if kind == "keys":
            tap(step["codes"])
        elif kind == "text":
            type_sequence(step["seq"])
        elif kind == "media":
            media.send(step["code"])
        elif kind == "delay":
            time.sleep(step["ms"] / 1000)


held = {}  # key number -> what it is currently holding


def key_down(index, action):
    mode = action.get("mode")
    steps = action.get("steps")
    if mode == "profile":
        show_profile(current + 1)
    elif not steps:
        return
    elif mode == "keys":
        held[index] = steps[0]["codes"]
        keyboard.press(*held[index])
    elif mode == "media":
        held[index] = "media"
        media.press(steps[0]["code"])
    else:
        run_macro(steps)


def key_up(index):
    codes = held.pop(index, None)
    if codes == "media":
        media.release()
    elif codes:
        # Only release what no other pressed key still needs.
        busy = [c for other in held.values() if other != "media" for c in other]
        keyboard.release(*[c for c in codes if c not in busy])


def turn(index, right):
    turns = profiles[current].get("turns", ())
    if index < len(turns):
        action = turns[index][1 if right else 0]
        if action.get("mode") == "profile":
            show_profile(current + (1 if right else -1))
        else:
            run_macro(action.get("steps", ()))


def release_everything():
    held.clear()
    keyboard.release_all()
    media.release()


class Encoder:
    """Rotary encoder. When turning right, A switches before B."""

    ORDER = {(False, False): 0, (True, False): 1, (True, True): 2, (False, True): 3}

    def __init__(self, pin_a, pin_b):
        self.keys = keypad.Keys(
            (pin_a, pin_b), value_when_pressed=False, pull=True, interval=0.001
        )
        self.state = [False, False]
        self.position = 0

    def update(self, number, pressed):
        """Process one edge. Return +1, -1 or 0 (no full click yet)."""
        old = self.ORDER[tuple(self.state)]
        self.state[number] = pressed
        new = self.ORDER[tuple(self.state)]
        self.position += (0, 1, 0, -1)[(new - old) % 4]
        if new:
            return 0
        position, self.position = self.position, 0
        return 1 if position >= 2 else -1 if position <= -2 else 0

    def poll(self):
        event = self.keys.events.get()
        return self.update(event.key_number, event.pressed) if event else 0


# --- Connection to the app --------------------------------------------------

line = ""


def send(message):
    print("MP:" + json.dumps(message))


def read_command():
    """Read a line from USB without waiting. Return None or the command."""
    global line
    while supervisor.runtime.serial_bytes_available:
        char = sys.stdin.read(1)
        if char in "\r\n":
            command, line = line, ""
            if command:
                return command
        elif len(line) < 80:
            line += char
    return None


def handle_command(command):
    if command == "MP?":
        send({
            "ev": "id", "fw": 2, "kind": "circuitpython", "board": board.board_id,
            "uid": microcontroller.cpu.uid.hex(),
        })
    elif command == "SCAN":
        if keys:
            keys.deinit()
        for encoder in encoders:
            encoder.keys.deinit()
        release_everything()
        if display and hardware["display"]["type"] != "builtin":
            displayio.release_displays()
        for resource in resources:
            resource.deinit()
        import macropad_scan

        macropad_scan.run(send, read_command)
        supervisor.reload()  # then continue as usual


# --- Start ------------------------------------------------------------------

config = load_config()
hardware = config["hardware"]
profiles = config["profiles"]
current = 0
display = backlight = None
screens = []

if hardware.get("display"):
    try:
        display, backlight = open_display(hardware["display"])
        display.auto_refresh = False
        screens = [build_screen(profile) for profile in profiles]
    except Exception as error:  # the keys should work without a display too
        print("Display does not start:", repr(error))
        screens = []
show_profile(0)
if backlight:
    backlight.value = True

keyboard = Keyboard(usb_hid.devices)
media = ConsumerControl(usb_hid.devices)

# keypad debounces in the background and remembers key presses, even while
# a macro is running.
keys = None
encoders = []
try:
    if hardware["keys"]:
        keys = keypad.Keys(
            [pin(name) for name in hardware["keys"]], value_when_pressed=False, pull=True
        )
    encoders = [Encoder(pin(e["a"]), pin(e["b"])) for e in hardware.get("encoders", ())]
except (ValueError, AttributeError) as error:
    print("Pins do not fit this board:", repr(error))

gc.collect()
print("MacroPad ready:", len(hardware["keys"]), "keys,", len(encoders), "encoders,",
      len(profiles), "profiles,", gc.mem_free(), "bytes free")

while True:
    command = read_command()
    if command:
        handle_command(command)
    try:
        event = keys.events.get() if keys else None
        if event:
            if keys.events.overflowed:
                keys.events.clear()
                release_everything()
            elif event.key_number == hardware.get("switch", -1):
                if event.pressed:
                    show_profile(current + 1)
            elif event.pressed:
                actions = profiles[current].get("keys", ())
                if event.key_number < len(actions):
                    key_down(event.key_number, actions[event.key_number])
            else:
                key_up(event.key_number)
        for number, encoder in enumerate(encoders):
            step = encoder.poll()
            if step:
                turn(number, step > 0)
        if not event:
            time.sleep(0.001)
    except (OSError, ValueError, KeyError) as error:
        # e.g. PC in standby or invalid key code
        print("Input error:", repr(error))
