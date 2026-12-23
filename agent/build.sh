#!/usr/bin/env bash
# Builds agent.jar, see build.py. `python agent/build.py` does the same.
exec "$(command -v python3 || command -v python)" "$(dirname "$0")/build.py" "$@"
