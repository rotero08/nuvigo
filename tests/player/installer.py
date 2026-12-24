"""Installs, updates and removes the program the way people do it, in the home folder of the check."""
import hashlib
import os
import platform
import re
import shlex
import subprocess
import sys
import time
from pathlib import Path

WINDOWS, LINUX = os.name == "nt", sys.platform.startswith("linux")
# Windows does not let a program have another home folder, so there it takes a computer that nobody uses.
POSSIBLE = not WINDOWS or "CI" in os.environ
UNINSTALLER = r"(Get-ItemProperty HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\nuvigo).UninstallString"


def shell(script):
    """What PowerShell prints."""
    return subprocess.run(["powershell", "-NoProfile", "-NonInteractive", "-Command", script], capture_output=True, text=True, check=False).stdout.strip()


class Installed:
    """The copy that `install` made."""

    def __init__(self, home, environment):
        self.home, self.environment = home, environment
        if WINDOWS:
            self.program = Path(os.environ["LOCALAPPDATA"], "Programs", "nuvigo", "nuvigo.exe")
            self.entry = Path(os.environ["APPDATA"], "Microsoft", "Windows", "Start Menu", "Programs", "Nuvigo.lnk")
        elif LINUX:
            self.program = home / ".local" / "bin" / "nuvigo"
            self.entry = home / ".local" / "share" / "applications" / "nuvigo.desktop"
        else:
            self.program = home / "Applications" / "Nuvigo.app" / "Contents" / "MacOS" / "nuvigo"
            self.entry = self.program.parents[1] / "Info.plist"

    def there(self):
        return self.program.exists() and self.entry.exists()

    def run(self, *arguments):
        done = subprocess.run([self.program, *arguments], env=self.environment, capture_output=True, text=True, encoding="utf-8", timeout=60, check=False)
        return done.stdout + done.stderr

    def menu(self):
        """What the menu entry does, and what it should do."""
        if WINDOWS:
            return shell(f"$s = (New-Object -ComObject WScript.Shell).CreateShortcut('{self.entry}'); $s.TargetPath + ' ' + $s.Arguments"), f"{self.program} run"
        if LINUX:
            command = re.search("^Exec=(.*)$", self.entry.read_text(encoding="utf-8"), re.MULTILINE)[1]
            return " ".join(word for word in shlex.split(command) if not word.startswith("%")), f"{self.program} run"
        # On macOS the app is opened, which shows that the system accepts it.
        said = self.home / "opened.txt"
        said.write_text("")
        subprocess.run(["open", "-n", "-a", self.program.parents[2], "--stdout", said, "--args", "--version"], capture_output=True, check=False)
        for _ in range(50):
            if said.read_text():
                break
            time.sleep(0.2)
        return said.read_text(), self.run("--version")

    def uninstall(self):
        # That removes the downloaded Nuvio too, and the one of the checks is still needed.
        self.environment = self.environment | {"STUDY_TOOLS_HOME": str(self.home / "uninstalled")}
        if not WINDOWS:
            return self.run("uninstall")
        # The list of programs in Windows' settings has no terminal, so a window opens and waits for Enter.
        # The program can only be removed after that.
        start = "import subprocess, sys; subprocess.Popen(sys.argv[1])"
        subprocess.run([sys.executable, "-c", start, shell(UNINSTALLER)], env=self.environment, creationflags=subprocess.DETACHED_PROCESS, check=True)
        time.sleep(6)
        assert self.program.exists(), "the uninstaller did not wait for Enter"
        return shell(f"Get-Process nuvigo | Where-Object Path -eq '{self.program}' | Stop-Process")


class Neighbour:
    """Another program that opens links which Nuvio can open as well, on Linux."""

    LINK = "x-scheme-handler/stremio"

    def __init__(self, home, environment):
        self.environment = environment
        folder = home / ".local" / "share" / "applications"
        folder.mkdir(parents=True, exist_ok=True)
        folder.joinpath("some-player.desktop").write_text(f"[Desktop Entry]\nType=Application\nName=Some player\nExec=true %u\nMimeType={self.LINK};\n")
        folder.joinpath("mimeinfo.cache").write_text(f"[MIME Cache]\n{self.LINK}=some-player.desktop;\n")

    def opens(self):
        return subprocess.run(["xdg-mime", "query", "default", self.LINK], env=self.environment, capture_output=True, text=True, check=False).stdout.strip()


def newer(program, folder, address):
    """A copy that calls itself a higher version, and what GitHub would say about it."""
    version = re.search(r"\d+\.\d+\.\d+", subprocess.run([program, "--version"], capture_output=True, text=True, check=True).stdout)[0]
    higher = re.sub(r"\d", "9", version)
    file = folder / "newer"
    file.write_bytes(program.read_bytes().replace(version.encode(), higher.encode()))
    if sys.platform == "darwin":
        subprocess.run(["codesign", "--force", "--sign", "-", file], check=True, capture_output=True)
    system = "windows-x86_64.exe" if WINDOWS else "linux-x86_64" if LINUX else f"macos-{platform.machine()}"
    digest = hashlib.sha256(file.read_bytes()).hexdigest()
    asset = {"name": f"nuvigo-{system}", "browser_download_url": address, "digest": f"sha256:{digest}"}
    return file, higher, {"tag_name": f"v{higher}", "assets": [asset]}
