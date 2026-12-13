#!/usr/bin/env python3
"""Read Recall counters and atomically refresh the dedicated HUD state file."""

import argparse
import datetime as dt
import json
import os
from pathlib import Path
import re
import sys
import tempfile
from urllib import request
from urllib.parse import urlsplit


STATE_PATH = Path("/run/homelab-display-control/recall.json")
BATTERY_STATES = {"notStarted", "inProgress", "complete", "endedEarly"}
MAX_RESPONSE = 16_384


class NoRedirect(request.HTTPRedirectHandler):
    def redirect_request(self, *args, **kwargs):
        return None


def read_feed(url, token):
    parsed = urlsplit(url)
    local = parsed.hostname in {"localhost", "127.0.0.1", "::1"}
    if (
        not parsed.hostname
        or not (parsed.scheme == "https" or (local and parsed.scheme == "http"))
        or parsed.username is not None
        or parsed.path != "/api/v1/stats/hud"
        or parsed.query
        or parsed.fragment
    ):
        raise ValueError("Use the private HTTPS Recall HUD endpoint.")
    if not re.fullmatch(r"recall_[0-9a-f]{64}", token):
        raise ValueError("Invalid HUD credential format.")

    req = request.Request(url, headers={"Authorization": f"Bearer {token}", "Accept": "application/json"})
    with request.build_opener(NoRedirect()).open(req, timeout=8) as response:
        body = response.read(MAX_RESPONSE + 1)
    if len(body) > MAX_RESPONSE:
        raise ValueError("HUD response exceeds the configured size limit.")
    return validate(json.loads(body))


def validate(value):
    if not isinstance(value, dict) or value.get("version") != 1:
        raise ValueError("Unsupported Recall HUD response.")
    day = dt.date.fromisoformat(value["day"])
    stamp = dt.datetime.fromisoformat(value["generatedAt"].replace("Z", "+00:00"))
    if stamp.tzinfo is None:
        raise ValueError("HUD generation time has no time zone.")
    due, fading = (value[key] for key in ("dueReviews", "fadingCards"))
    battery = value["battery"]
    status, done, total = (battery[key] for key in ("status", "completedTests", "totalTests"))
    if (
        any(type(number) is not int or number < 0 for number in (due, fading, done))
        or type(total) is not int
        or total != 3
        or done > total
        or status not in BATTERY_STATES
        or (status == "complete") != (done == total)
        or (status == "notStarted" and done != 0)
    ):
        raise ValueError("Invalid counters in the Recall HUD response.")
    return {
        "version": 1,
        "day": day.isoformat(),
        "generatedAt": stamp.isoformat(),
        "dueReviews": due,
        "fadingCards": fading,
        "battery": {"status": status, "completedTests": done, "totalTests": total},
    }


def update(path, payload):
    temporary = None
    try:
        with tempfile.NamedTemporaryFile(mode="w", encoding="utf-8", dir=path.parent, prefix=".recall-", delete=False) as handle:
            temporary = Path(handle.name)
            json.dump(payload, handle, separators=(",", ":"))
            handle.write("\n")
        temporary.chmod(0o644)
        temporary.replace(path)
    finally:
        if temporary is not None:
            temporary.unlink(missing_ok=True)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--output", type=Path, default=STATE_PATH)
    options = parser.parse_args()
    try:
        credentials = Path(os.environ["CREDENTIALS_DIRECTORY"])
        token = (credentials / "recall.token").read_text(encoding="utf-8").strip()
        update(options.output, read_feed(os.environ["RECALL_HUD_URL"], token))
    except (KeyError, TypeError, AttributeError, ValueError, OSError):
        print("Recall HUD poll failed. The previous snapshot is retained.", file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())
