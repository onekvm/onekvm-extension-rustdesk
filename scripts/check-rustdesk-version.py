#!/usr/bin/env python3
"""Verify RustDesk's reviewed protobuf definitions before advancing the extension."""

from __future__ import annotations

import argparse
import json
import os
import re
import sys
from pathlib import Path
from urllib.error import HTTPError
from urllib.request import Request, urlopen


ROOT = Path(__file__).resolve().parents[1]
VERSION_FILE = ROOT / ".github/rustdesk-upstream-version"
RECIPES = ROOT / "oe-recipes/recipes-onekvm/rustdesk"
RECIPE_PREFIX = "onekvm-extension-rustdesk_"
VERSION_RE = re.compile(r"[0-9]+\.[0-9]+\.[0-9]+")
# Git blob IDs reviewed against src/protocol.rs. Never refresh these automatically.
MESSAGE = "libs/base/protos/message.proto"
RENDEZVOUS = "protos/rendezvous.proto"
REVIEWED = {
    MESSAGE: "5f920bc9a0f849eff226bc866dff6d93e69323f2",
    RENDEZVOUS: "54ec24b5bcbcbbd41a0924e07277aab1acaf389f",
}


def github(path: str) -> dict:
    headers = {"Accept": "application/vnd.github+json", "User-Agent": "onekvm-rustdesk-version-check"}
    token = os.environ.get("GITHUB_TOKEN") or os.environ.get("GH_TOKEN")
    if token:
        headers["Authorization"] = f"Bearer {token}"
    request = Request(f"https://api.github.com/repos/rustdesk/{path}", headers=headers)
    with urlopen(request, timeout=30) as response:
        return json.load(response)


def verify_protocol(version: str) -> None:
    # Resolve both files from the same release tree, including its exact submodule.
    try:
        tree = github(f"rustdesk/git/trees/{version}?recursive=1")
    except HTTPError as error:
        if error.code != 404:
            raise
        tree = github(f"rustdesk/git/trees/v{version}?recursive=1")
    if tree["truncated"]:
        raise RuntimeError("GitHub returned an incomplete RustDesk source tree")
    entries = {item["path"]: item["sha"] for item in tree["tree"]}
    common = entries["libs/hbb_common"]
    actual = {
        MESSAGE: entries[MESSAGE],
        RENDEZVOUS: github(f"hbb_common/contents/{RENDEZVOUS}?ref={common}")["sha"],
    }
    for path, sha in actual.items():
        print(f"{path}: {sha}")
        if sha != REVIEWED[path]:
            raise RuntimeError(
                f"{path} changed since protocol review ({REVIEWED[path]} -> {sha}). "
                "Review src/protocol.rs and compatibility tests before updating REVIEWED."
            )


def check_release(version: str, update: bool) -> None:
    current = VERSION_FILE.read_text().strip()
    for value in (current, version):
        if not VERSION_RE.fullmatch(value):
            raise RuntimeError(f"unsupported RustDesk version {value!r}")
    recipes = list(RECIPES.glob(f"{RECIPE_PREFIX}*.bb"))
    recipe = RECIPES / f"{RECIPE_PREFIX}{current}.bb"
    if recipes != [recipe] or re.search(r"(?m)^\s*PV\s*[:?+.]?=", recipe.read_text()):
        raise RuntimeError(f"expected one recipe deriving PV from {recipe.name}")
    if current != version and not update:
        raise RuntimeError(f"recorded release is {current}, expected {version}")
    if tuple(map(int, version.split("."))) < tuple(map(int, current.split("."))):
        raise RuntimeError(f"refusing to downgrade RustDesk from {current} to {version}")

    verify_protocol(version)
    if current != version:
        recipe.rename(RECIPES / f"{RECIPE_PREFIX}{version}.bb")
        VERSION_FILE.write_text(f"{version}\n")
    print(f"RustDesk protocol and extension: {version}")


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    mode = parser.add_mutually_exclusive_group()
    mode.add_argument("--update", action="store_true", help="advance to the latest reviewed release")
    mode.add_argument("--pinned", action="store_true", help="verify the checked-in release in CI")
    args = parser.parse_args()
    if args.pinned:
        version = VERSION_FILE.read_text().strip()
    else:
        tag = os.environ.get("UPSTREAM_VERSION") or github("rustdesk/releases/latest")["tag_name"]
        version = tag.removeprefix("v")
    check_release(version, args.update)
    if output := os.environ.get("GITHUB_OUTPUT"):
        with open(output, "a", encoding="utf-8") as stream:
            stream.write(f"version={version}\n")


if __name__ == "__main__":
    try:
        main()
    except (KeyError, OSError, RuntimeError, ValueError) as error:
        print(f"ERROR: {error}", file=sys.stderr)
        raise SystemExit(1)
