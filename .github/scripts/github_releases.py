#!/usr/bin/env python3
"""Creates the missing GitHub releases for all tags of the form `<crate>/v<version>`.

This only creates releases on GitHub, publishing to crates.io is done manually (see `justfile`).

Tags which already have a release (or a draft) are left untouched,
so it is always safe to run this script again.

Use `--dry-run` to preview the releases, including those for local tags which aren't pushed yet.
It requires python 3.11 and an authenticated `gh`.
"""

import argparse
import json
import os
import re
import subprocess
import sys
import tomllib
from dataclasses import dataclass
from pathlib import Path

REPO_ROOT = Path(__file__).resolve().parents[2]

# The crate whose newest stable version is marked as "Latest"
MAIN_CRATE = "rorm"

MISSING_NOTES = "_There is no changelog entry for this version._"

TAG = re.compile(
    r"(?P<crate>[^/]+)/v"
    r"(?P<version>(?P<core>\d+\.\d+\.\d+)(?P<pre>-[0-9A-Za-z.-]+)?(?:\+[0-9A-Za-z.-]+)?)"
)
LINK_DEFINITION = re.compile(r"\[(?P<label>[^\]]+)\]:\s+\S.*")


class InvalidTag(Exception):
    pass


@dataclass(frozen=True)
class Release:
    tag: str
    crate: str
    version: str
    core: tuple[int, ...]
    is_prerelease: bool

    @property
    def title(self) -> str:
        return f"{self.crate} v{self.version}"


def annotate(level: str, message: str) -> None:
    """Prints a message, which GitHub shows on the workflow run's summary"""
    if os.environ.get("GITHUB_ACTIONS") == "true":
        print(f"::{level}::{message}", flush=True)
    else:
        print(f"{level}: {message}", file=sys.stderr, flush=True)


def run(*args: str, stdin: str | None = None) -> str:
    return subprocess.run(
        args, cwd=REPO_ROOT, input=stdin, stdout=subprocess.PIPE, text=True, check=True
    ).stdout


def file_at_tag(tag: str, path: str) -> str | None:
    """Reads a file from the tagged commit"""
    result = subprocess.run(
        ["git", "show", f"refs/tags/{tag}:{path}"],
        cwd=REPO_ROOT,
        capture_output=True,
        text=True,
    )
    return result.stdout if result.returncode == 0 else None


def list_tags() -> list[str]:
    """Lists all scoped tags from oldest to newest"""
    return run(
        "git",
        "for-each-ref",
        "--sort=creatordate",
        "--format=%(refname:strip=2)",
        "refs/tags/*/v*",
    ).splitlines()


def list_released_tags() -> set[str]:
    releases = run("gh", "release", "list", "--limit", "1000", "--json", "tagName")
    return {release["tagName"] for release in json.loads(releases)}


def parse_tag(tag: str) -> Release:
    """Parses a tag and checks it against the crate's manifest in the tagged commit"""
    match = TAG.fullmatch(tag)
    if match is None:
        raise InvalidTag(f"{tag}: expected a tag of the form `<crate>/v<version>`")
    crate, version = match["crate"], match["version"]

    manifest = file_at_tag(tag, f"{crate}/Cargo.toml")
    if manifest is None:
        raise InvalidTag(f"{tag}: the tagged commit has no `{crate}/Cargo.toml`")
    actual = tomllib.loads(manifest).get("package", {}).get("version")
    if actual != version:
        raise InvalidTag(f"{tag}: `{crate}/Cargo.toml` has version {actual}")

    return Release(
        tag=tag,
        crate=crate,
        version=version,
        core=tuple(int(number) for number in match["core"].split(".")),
        is_prerelease=match["pre"] is not None,
    )


def extract_section(changelog: str, version: str) -> str | None:
    """Extracts a version's section from a changelog

    The changelog has to follow https://keepachangelog.com/en/1.1.0/.
    Returns `None` if the section is missing or empty.
    """
    heading = re.compile(rf"## \[?{re.escape(version)}\]?(\s.*)?")
    section: list[str] | None = None
    definitions: list[tuple[str, str]] = []
    in_section = False

    for line in changelog.splitlines():
        if line.startswith("## "):
            in_section = heading.fullmatch(line) is not None
            if in_section:
                section = []
        elif definition := LINK_DEFINITION.fullmatch(line):
            definitions.append((definition["label"], line))
        elif in_section and section is not None:
            section.append(line)

    text = "\n".join(section or []).strip("\n")
    if not text.strip():
        return None

    # The definitions are at the end of the changelog, i.e. outside the section using them
    used = [line for label, line in definitions if f"[{label}]" in text]
    return "\n".join([text, "", *used]) if used else text


def find_notes(release: Release) -> str | None:
    path = f"{release.crate}/CHANGELOG.md"

    at_tag = file_at_tag(release.tag, path)
    if at_tag is not None and (notes := extract_section(at_tag, release.version)):
        return notes

    # Some tags are older than their crate's switch to "Keep a Changelog"
    current = REPO_ROOT / path
    if current.is_file():
        return extract_section(current.read_text(encoding="utf-8"), release.version)

    return None


def create_release(release: Release, notes: str, is_latest: bool) -> None:
    args = [
        "gh",
        "release",
        "create",
        release.tag,
        "--verify-tag",
        f"--title={release.title}",
        "--notes-file=-",
        f"--latest={'true' if is_latest else 'false'}",
    ]
    if release.is_prerelease:
        args.append("--prerelease")
    print(run(*args, stdin=notes).strip(), flush=True)


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument(
        "--dry-run",
        action="store_true",
        help="print the missing releases instead of creating them",
    )
    dry_run = parser.parse_args().dry_run

    # Without it `gh` can't choose between several git remotes
    os.environ.setdefault("GH_REPO", "rorm-orm/rorm")

    try:
        released = list_released_tags()
    except subprocess.CalledProcessError:
        # `gh` already printed the reason
        annotate("error", "failed to list the existing releases")
        return 1

    releases = []
    failed = False
    for tag in list_tags():
        try:
            releases.append(parse_tag(tag))
        except InvalidTag as error:
            if tag not in released:
                annotate("error", str(error))
                failed = True

    latest = max(
        (r for r in releases if r.crate == MAIN_CRATE and not r.is_prerelease),
        key=lambda r: r.core,
        default=None,
    )

    for release in releases:
        if release.tag in released:
            continue

        notes = find_notes(release)
        if notes is None:
            annotate("warning", f"{release.tag}: there is no changelog entry")
            notes = MISSING_NOTES

        if dry_run:
            flags = [
                *(["latest"] if release == latest else []),
                *(["pre-release"] if release.is_prerelease else []),
            ]
            suffix = f" ({', '.join(flags)})" if flags else ""
            print(f"===== {release.title}{suffix} =====\n\n{notes}\n", flush=True)
            continue

        try:
            create_release(release, notes, is_latest=release == latest)
        except subprocess.CalledProcessError:
            # `gh` already printed the reason
            annotate("error", f"{release.tag}: failed to create the release")
            failed = True

    return 1 if failed else 0


if __name__ == "__main__":
    sys.exit(main())
