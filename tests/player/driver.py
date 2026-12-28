"""Pointer, keyboard and pictures. On Linux they are real, on a display of their own. Elsewhere the page plays them."""
import ctypes
import os
import shutil
import struct
import subprocess
import sys
import tempfile
import time
import zlib

SIZE = (1280, 720)


def end(process):
    """Ends a program and everything it started. Nuvio sometimes hangs while it closes."""
    for how in (15, 9):
        for _ in range(50):
            try:
                os.killpg(process.pid, how)
            except (ProcessLookupError, PermissionError):
                return
            process.poll()
            time.sleep(0.1)


# How many times as long as on a quick computer everything may take here.
patience = 1.0


def started_in(seconds):
    """The start of Nuvio shows how slow a computer is. A quick one needs about four seconds."""
    global patience
    patience = min(max(seconds / 6, 1.0), 8.0)
    return f"{seconds:.0f} seconds" + (f" (so everything may take {patience:.1f} times as long)" if patience > 1 else "")


def until(test, seconds=4.0):
    """Waits for something to become true, and gives the last answer."""
    end = time.time() + seconds * patience
    while not (value := test()) and time.time() < end:
        time.sleep(0.07)
    return value


def read(file):
    """What is in a file that the program may be replacing just now. In that moment Windows lets nobody read it."""
    def text():
        try:
            return file.read_text(encoding="utf-8")
        except PermissionError:
            return None
    return until(text) or ""


class Display:
    """An X server that nobody sees: Xvfb, or Xwayland inside a KWin without a screen."""

    def __init__(self, log):
        self.folder = tempfile.mkdtemp(prefix="nm-")
        # Checks that start at the same time look for a free number from different ones.
        first = 90 + os.getpid() % 100
        self.name = next(f":{n}" for n in range(first, first + 40) if not os.path.exists(f"/tmp/.X11-unix/X{n}"))
        width, height = SIZE
        if shutil.which("Xvfb"):
            command, environment = ["Xvfb", self.name, "-ac", "-screen", "0", f"{width}x{height}x24"], None
        elif all(map(shutil.which, ("kwin_wayland", "Xwayland", "dbus-run-session"))):
            script = (
                f"kwin_wayland --virtual --width {width} --height {height} --no-lockscreen --no-global-shortcuts --socket nm & "
                f"for i in $(seq 80); do [ -S $XDG_RUNTIME_DIR/nm ] && break; sleep 0.1; done; "
                f"WAYLAND_DISPLAY=nm exec Xwayland {self.name} -ac -fullscreen -geometry {width}x{height}"
            )
            keep = {k: v for k, v in os.environ.items() if k not in ("WAYLAND_DISPLAY", "DISPLAY", "DBUS_SESSION_BUS_ADDRESS") and not k.startswith("XDG_")}
            command, environment = ["dbus-run-session", "--", "bash", "-c", script], {**keep, "XDG_RUNTIME_DIR": self.folder, "HOME": self.folder}
        else:
            sys.exit("The check needs a display of its own: install Xvfb, or KWin with Xwayland.")
        self.process = subprocess.Popen(command, env=environment, stdout=log, stderr=log, start_new_session=True)
        for _ in range(150):
            if os.path.exists(f"/tmp/.X11-unix/X{self.name[1:]}"):
                break
            time.sleep(0.1)
        time.sleep(0.5)

    def close(self):
        end(self.process)
        # Desktop services may have left a mount in there.
        subprocess.run(["fusermount3", "-uz", f"{self.folder}/doc"], capture_output=True, check=False) if shutil.which("fusermount3") else None
        shutil.rmtree(self.folder, ignore_errors=True)


class Real:
    """Types and clicks on an X server, the way a person does."""

    real = True
    KEYS = {"Ctrl": "Control_L", "Shift": "Shift_L", "Alt": "Alt_L"}
    BITS = {"Shift": 1, "Ctrl": 4, "Alt": 8}

    def __init__(self, display):
        self.x11, self.test = ctypes.CDLL("libX11.so.6"), ctypes.CDLL("libXtst.so.6")
        for name in ("XOpenDisplay", "XGetImage"):
            getattr(self.x11, name).restype = ctypes.c_void_p
        for name in ("XDefaultRootWindow", "XStringToKeysym", "XkbKeycodeToKeysym"):
            getattr(self.x11, name).restype = ctypes.c_ulong
        self.display = ctypes.c_void_p(self.x11.XOpenDisplay(display.encode()))
        self.root = ctypes.c_ulong(self.x11.XDefaultRootWindow(self.display))

    def flush(self, wait=0.03):
        self.x11.XSync(self.display, 0)
        time.sleep(wait)

    def window(self):
        """The biggest one."""
        root, parent, count = ctypes.c_ulong(), ctypes.c_ulong(), ctypes.c_uint()
        children = ctypes.POINTER(ctypes.c_ulong)()
        self.x11.XQueryTree(self.display, self.root, ctypes.byref(root), ctypes.byref(parent), ctypes.byref(children), ctypes.byref(count))

        def area(window):
            numbers = [ctypes.c_uint() for _ in range(6)]
            self.x11.XGetGeometry(self.display, ctypes.c_ulong(window), ctypes.byref(root), *map(ctypes.byref, numbers))
            return numbers[2].value * numbers[3].value

        return ctypes.c_ulong(max((children[i] for i in range(count.value)), key=area))

    def class_of_window(self):
        """What a task bar knows the program by."""
        names = (ctypes.c_char_p * 2)()
        self.x11.XGetClassHint(self.display, self.window(), names)
        return (names[1] or b"").decode()

    def fill(self):
        """Makes the window fill the display. There is no window manager that would."""
        window = self.window()
        self.x11.XMoveResizeWindow(self.display, window, 0, 0, *SIZE)
        self.x11.XRaiseWindow(self.display, window)
        self.x11.XSetInputFocus(self.display, window, 1, 0)
        self.flush(0.5)

    def move(self, x, y):
        for step in (-6, -3, 0):
            self.test.XTestFakeMotionEvent(self.display, -1, x + step, y, 0)
            self.flush(0.02)

    def button(self, button, down):
        self.test.XTestFakeButtonEvent(self.display, button, int(down), 0)
        self.flush()

    def click(self, button=1, times=1):
        for _ in range(times):
            self.button(button, True)
            self.button(button, False)

    def hold(self, names, down):
        """Xwayland forgets the state of made-up keys, so it is set as well."""
        for name in names:
            self.test.XTestFakeKeyEvent(self.display, self.code(self.KEYS[name]), int(down), 0)
        bits = sum(self.BITS[name] for name in names)
        if bits:
            self.x11.XkbLockModifiers(self.display, ctypes.c_uint(0x100), ctypes.c_uint(bits), ctypes.c_uint(bits if down else 0))
        self.flush()

    def code(self, name):
        return self.x11.XKeysymToKeycode(self.display, ctypes.c_ulong(self.x11.XStringToKeysym(name.encode())))

    def key(self, combination):
        *held, name = combination.split("+")
        self.hold(held, True)
        for down in (1, 0):
            self.test.XTestFakeKeyEvent(self.display, self.code(name), down, 0)
            self.flush()
        self.hold(held, False)
        time.sleep(0.05)

    def type(self, text):
        for letter in text:
            # Plain letters are their own keysym.
            keysym = {"\n": 0xFF0D}.get(letter, ord(letter))
            code = self.x11.XKeysymToKeycode(self.display, ctypes.c_ulong(keysym))
            held = ["Shift"] * (self.x11.XkbKeycodeToKeysym(self.display, ctypes.c_ubyte(code), 0, 0) != keysym)
            self.hold(held, True)
            for down in (1, 0):
                self.test.XTestFakeKeyEvent(self.display, code, down, 0)
            self.hold(held, False)

    def grab(self):
        """What is on the screen: four bytes for every pixel, blue first."""
        width, height = SIZE
        image = self.x11.XGetImage(self.display, self.root, 0, 0, width, height, ctypes.c_ulong(0xFFFFFFFF), 2)
        # width, height, xoffset, format, then the pointer to the pixels
        data = ctypes.string_at(ctypes.cast(image + 16, ctypes.POINTER(ctypes.c_void_p))[0], width * height * 4)
        self.x11.XDestroyImage(ctypes.c_void_p(image))
        return data

    def share(self, box, colour, away=12):
        """How much of a part of the screen has a colour, from 0 to 1."""
        data, (left, top, right, bottom) = self.grab(), box
        points = [(y * SIZE[0] + x) * 4 for y in range(max(top, 0), min(bottom, SIZE[1])) for x in range(max(left, 0), min(right, SIZE[0]))]
        near = sum(all(abs(data[p + 2 - i] - colour[i]) <= away for i in range(3)) for p in points)
        return near / max(len(points), 1)

    def picture(self, file):
        width, height = SIZE
        data = self.grab()
        rows = bytearray()
        for y in range(height):
            row = data[y * width * 4 : (y + 1) * width * 4]
            pixels = bytearray(width * 3)
            pixels[0::3], pixels[1::3], pixels[2::3] = row[2::4], row[1::4], row[0::4]
            rows += b"\0" + pixels
        part = lambda kind, body: struct.pack(">I", len(body)) + kind + body + struct.pack(">I", zlib.crc32(kind + body))
        header = struct.pack(">IIBBBBB", width, height, 8, 2, 0, 0, 0)
        file.write_bytes(b"\x89PNG\r\n\x1a\n" + part(b"IHDR", header) + part(b"IDAT", zlib.compress(bytes(rows), 4)) + part(b"IEND", b""))


class Played:
    """The same as events inside the page. It cannot tell whether the system's input reaches the page."""

    real = False
    NAMES = {"Left": "ArrowLeft", "Right": "ArrowRight", "Up": "ArrowUp", "Down": "ArrowDown", "Return": "Enter", "BackSpace": "Backspace", "space": " ", "comma": ","}

    def __init__(self, js):
        self.js, self.held = js, []

    def fill(self):
        pass

    def move(self, x, y):
        # One after the other, as with a real pointer: the page has to hear of the first before the second.
        self.js(f"input.move({x - 3}, {y}), 0")
        self.js(f"input.move({x}, {y}), 0")

    def button(self, button, down):
        self.js(f"input.button({button - 1}, {str(down).lower()}), 0")

    def click(self, button=1, times=1):
        for count in range(1, times + 1):
            self.js(f"input.click({button - 1}, {count}), 0")

    def hold(self, names, down):
        keys = {"Ctrl": "ctrlKey", "Shift": "shiftKey", "Alt": "altKey"}
        held = ", ".join(f"{keys[name]}: true" for name in names) if down else ""
        self.js(f"input.held = {{ {held} }}, 0")

    def key(self, combination):
        *held, name = combination.split("+")
        keys = {"Ctrl": "ctrlKey", "Shift": "shiftKey", "Alt": "altKey"}
        self.js(f"input.key({self.NAMES.get(name, name)!r}, {{ {', '.join(f'{keys[h]}: true' for h in held)} }}), 0")
        time.sleep(0.05)

    def type(self, text):
        self.js(f"input.type({text!r}), 0")

    def picture(self, file):
        if sys.platform == "darwin":
            command = ["screencapture", "-x", str(file)]
        else:
            script = (
                "Add-Type -AssemblyName System.Windows.Forms, System.Drawing; $b = [System.Windows.Forms.Screen]::PrimaryScreen.Bounds; "
                "$i = New-Object System.Drawing.Bitmap $b.Width, $b.Height; $g = [System.Drawing.Graphics]::FromImage($i); "
                f"$g.CopyFromScreen($b.Location, [System.Drawing.Point]::Empty, $b.Size); $i.Save('{file}')"
            )
            command = ["powershell", "-NoProfile", "-Command", script]
        subprocess.run(command, check=False, timeout=60)
