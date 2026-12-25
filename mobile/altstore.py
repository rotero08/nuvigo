#!/usr/bin/env python3
"""The source for AltStore and SideStore, which install and update the app on iPhones: altstore.py IPA > altstore.json"""

import datetime
import hashlib
import json
import plistlib
import re
import sys
import zipfile
from pathlib import Path

RELEASE = "https://github.com/delfostdev/nuvigo/releases"
ICON = "https://raw.githubusercontent.com/delfostdev/nuvigo/main/assets/brand/icon-square.png"
ABOUT = "Nuvio with study tools: tap a word in the subtitles to look it up, show two subtitles, and log what you watch. For learners of Japanese, Chinese, English, French, German and Spanish."

package = Path(sys.argv[1])
with zipfile.ZipFile(package) as files:
    infos = [plistlib.loads(files.read(name)) for name in files.namelist() if re.fullmatch(r"Payload/[^/]+\.app(/PlugIns/[^/]+\.appex)?/Info\.plist", name)]
app = next(info for info in infos if "UILaunchScreen" in info)
look = {"name": "Nuvigo", "subtitle": "Learn languages with what you watch.", "iconURL": ICON, "tintColor": "#FF5468"}
version = {
    "version": app["CFBundleShortVersionString"],
    "buildVersion": app["CFBundleVersion"],
    "date": datetime.datetime.now(datetime.timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ"),
    "localizedDescription": f"See {RELEASE}/tag/phones",
    "downloadURL": f"{RELEASE}/download/phones/{package.name}",
    "size": package.stat().st_size,
    "sha256": hashlib.sha256(package.read_bytes()).hexdigest(),
    "minOSVersion": app["MinimumOSVersion"],
}
# AltStore compares these with the app, and refuses one that asks for more.
privacy = {key: text for info in infos for key, text in info.items() if re.fullmatch(r"NS.+UsageDescription", key)}
source = {
    **look,
    "website": "https://github.com/delfostdev/nuvigo",
    "apps": [
        {
            **look,
            "bundleIdentifier": app["CFBundleIdentifier"],
            "developerName": "DelfosT",
            "localizedDescription": ABOUT,
            "category": "entertainment",
            "versions": [version],
            "appPermissions": {"entitlements": [], "privacy": privacy},
        }
    ],
}
print(json.dumps(source, indent=2, ensure_ascii=False))
