#!/usr/bin/env python3
"""The number of our next release with this Nuvio: next.py NUVIO TITLE_OF_THE_LAST_RELEASE

1.8.1 after 1.8.101 gives 2, for 1.8.102. A Nuvio that is new gives 1."""

import re
import sys

nuvio, last = sys.argv[1:3]
major, minor, patch = map(int, re.fullmatch(r"v?(\d+)\.(\d+)\.(\d+)", nuvio).groups())
found = re.fullmatch(r"(\d+)\.(\d+)\.(\d+)", last)
number = 0
if found and tuple(map(int, found.groups()[:2])) == (major, minor) and int(found[3]) // 100 == patch:
    number = int(found[3]) % 100
if number >= 99:
    sys.exit("There is no number left for this version of Nuvio")
print(number + 1)
