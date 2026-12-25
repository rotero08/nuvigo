#!/usr/bin/env python3
"""Opens an issue when the check of a new Nuvio failed or was cut off: report.py "TV version" NUVIO "TVs stay with …"

It asks GitHub which jobs of this run did not get to their end and takes the lines that matter from their logs, so a job
that hung until its time limit is reported like any other. One issue for each version of Nuvio. With --dry it only
prints the issue."""

import json
import os
import re
import subprocess
import sys

LAST = 40  # lines before the error
TELLING = re.compile(r"WRONG|^e: |\d:e: |error:|CONFLICT|no longer fits|patch failed|What went wrong|exception:", re.I)


def gh(*words):
    return subprocess.run(["gh", *words], check=True, capture_output=True, text=True).stdout


def log(repo, job):
    """`gh api` refuses text with colours in some versions. curl gives the key only to GitHub, not to where it is sent on."""
    address = f"https://api.github.com/repos/{repo}/actions/jobs/{job}/logs"
    key = f"Authorization: Bearer {os.environ['GH_TOKEN']}"
    words = ["curl", "-sSfL", "--retry", "3", "--max-time", "60", "-H", "@-", address]
    got = subprocess.run(words, input=key.encode(), capture_output=True)
    return got.stdout.decode("utf-8", "replace") if got.returncode == 0 else ""


def excerpt(text):
    """The lines before the first step that failed, after those further up that name a mistake."""
    lines = [re.sub(r"^\ufeff?\S+Z ?|\x1b\[[0-9;?]*[A-Za-z]", "", line).rstrip()[:300] for line in text.splitlines()]
    ends = [i for i, line in enumerate(lines) if re.match(r"##\[error\](Process completed|The operation was canceled)", line)]
    ends = ends or [i for i, line in enumerate(lines) if line.startswith("##[error]")] or [len(lines) - 1]
    # GitHub prints our own commands in front of what they say.
    begun = max((i + 1 for i, line in enumerate(lines[:ends[0]]) if line == "##[endgroup]"), default=0)
    start = max(begun, ends[0] - LAST)
    before = [line for line in lines[begun:start] if TELLING.search(line)]
    before = list(dict.fromkeys(before))[:20]
    return "\n".join(before + (["…"] if before else []) + lines[start:ends[0] + 1])


def main():
    dry = "--dry" in sys.argv
    kind, nuvio, until = [word for word in sys.argv[1:] if word != "--dry"]
    repo, run = os.environ["GH_REPO"], os.environ["GITHUB_RUN_ID"]
    jobs = json.loads(gh("api", f"repos/{repo}/actions/runs/{run}/jobs?per_page=100"))["jobs"]
    # A job without steps never began, because one before it had failed.
    bad = [job for job in jobs if job["conclusion"] in ("failure", "cancelled", "timed_out") and job["steps"]]
    if not bad:
        return print("Nothing failed.")
    if not nuvio:
        return print("Nuvio's version could not be looked up. The next run tries again.")
    title = f"{kind}: an update is needed for Nuvio {nuvio}"
    found = json.loads(gh("issue", "list", "--state", "all", "--search", f'in:title "{title}"', "--json", "title"))
    if any(issue["title"] == title for issue in found) and not dry:
        return print("There is an issue for it already.")
    body = f"The [check](https://github.com/{repo}/actions/runs/{run}) with this version of Nuvio did not pass. {until}\n"
    for job in bad:
        cut = "failed" if job["conclusion"] == "failure" else "was stopped before its end, usually by its time limit"
        text = excerpt(log(repo, job["id"])).replace("~~~~", "~ ~ ~ ~") or "GitHub has no log of it."
        body += f"\n**[{job['name']}]({job['html_url']})** {cut}:\n\n~~~~\n{text[-14000:]}\n~~~~\n"
    if dry:
        return print(title, body, sep="\n\n")
    print(gh("issue", "create", "--title", title, "--body", body[:60000]))


main()
