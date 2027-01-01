#!/usr/bin/env python3
"""Build the Rune app with Xcode, optionally submitting its archive to TestFlight."""

import argparse
import json
import os
import plistlib
import re
import shutil
import subprocess
import tempfile
import uuid
from contextlib import contextmanager
from pathlib import Path
from urllib.parse import urlparse

ROOT = Path(__file__).resolve().parent.parent
PROJECT = ROOT / "ios/Bubsie.xcodeproj"


def parse_args():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument(
        "--target", choices=("sim", "sim-x86_64", "device"), default="sim"
    )
    parser.add_argument("--release", action="store_true")
    parser.add_argument("--ipa", action="store_true")
    parser.add_argument("--out", type=Path)
    parser.add_argument("--build-number", default=1, type=int)
    parser.add_argument("--sign", help="Signing identity for a manual device build")
    parser.add_argument("--provisioning-profile", type=Path)
    parser.add_argument("--timer-profile", type=Path)
    parser.add_argument(
        "--team-id", help="Enable Xcode automatic signing for this team"
    )
    parser.add_argument(
        "--testflight", action="store_true", help="Upload to App Store Connect"
    )
    args = parser.parse_args()
    if len({bool(args.sign), bool(args.provisioning_profile), bool(args.timer_profile)}) > 1:
        parser.error("Pass --sign, --provisioning-profile and --timer-profile together")
    if args.sign and args.team_id:
        parser.error("Choose manual or automatic signing")
    if args.team_id and not re.fullmatch("[A-Z0-9]{10}", args.team_id):
        parser.error("Use the 10-character Apple Developer team ID")
    if (args.sign or args.team_id) and args.target != "device":
        parser.error("Use --target device for a signed device build")
    if args.build_number < 1:
        parser.error("Choose a positive build number")
    if args.testflight and not (
        args.target == "device" and args.release and args.team_id
    ):
        parser.error("TestFlight requires --target device --release --team-id TEAM")
    return args


def server_settings():
    web = os.getenv("BUBSIE_MOBILE_WEB_URL")
    if not web:
        return []
    error = "Set BUBSIE_MOBILE_WEB_URL to a valid server origin"
    try:
        url = urlparse(web)
        port = url.port
    except ValueError:
        raise SystemExit(error) from None
    if (
        url.scheme not in ("http", "https")
        or not url.hostname
        or url.username is not None
        or url.path not in ("", "/")
        or url.params
        or url.query
        or url.fragment
        or port == 0
        or any(c.isspace() for c in web)
    ):
        raise SystemExit(error)
    return [f"BUBSIE_MOBILE_WEB_URL={web}", f"BUBSIE_WEB_HOST={url.hostname}"]


def require_xcode(sdk):
    try:
        subprocess.run(
            ["xcrun", "--sdk", sdk, "--show-sdk-path"], check=True, capture_output=True
        )
    except (FileNotFoundError, subprocess.CalledProcessError):
        raise SystemExit(
            f"Bubsie needs the {sdk} SDK. Install Xcode with iOS support and "
            "select it in Xcode Settings > Locations > Command Line Tools."
        ) from None


def automatic_signing():
    flags = ["-allowProvisioningUpdates"]
    names = {
        "-authenticationKeyPath": "ASC_KEY_PATH",
        "-authenticationKeyID": "ASC_KEY_ID",
        "-authenticationKeyIssuerID": "ASC_ISSUER_ID",
    }
    if any(os.getenv(name) for name in names.values()):
        for flag, name in names.items():
            value = os.getenv(name)
            if not value:
                raise SystemExit(
                    f"Missing {name} for App Store Connect API authentication"
                )
            if name == "ASC_KEY_PATH":
                value = str(Path(value).expanduser().resolve(strict=True))
            flags.extend([flag, value])
    return flags


@contextmanager
def signing(args):
    if args.team_id:
        yield [f"DEVELOPMENT_TEAM={args.team_id}", *automatic_signing()]
        return
    if not args.sign:
        yield ["CODE_SIGNING_ALLOWED=NO"] if args.target == "device" else []
        return

    with installed_profile(args.provisioning_profile, domains=True) as (team, app), installed_profile(args.timer_profile) as (timer_team, timer):
        if team != timer_team:
            raise SystemExit("Use profiles from the same team")
        yield [
            "CODE_SIGN_STYLE=Manual",
            f"DEVELOPMENT_TEAM={team}",
            f"CODE_SIGN_IDENTITY={args.sign}",
            f"BUBSIE_APP_PROFILE={app}",
            f"BUBSIE_TIMER_PROFILE={timer}",
        ]


@contextmanager
def installed_profile(path, domains=False):
    profile = path.resolve(strict=True)
    data = plistlib.loads(
        subprocess.check_output(["security", "cms", "-D", "-i", profile])
    )
    if domains and "aps-environment" not in data["Entitlements"]:
        raise SystemExit("Enable Push Notifications in the main app provisioning profile")
    if domains and "com.apple.developer.associated-domains" not in data["Entitlements"]:
        raise SystemExit("Enable Associated Domains in the provisioning profile")
    if "group.app.bubsie.mobile" not in data["Entitlements"].get("com.apple.security.application-groups", []):
        raise SystemExit("Enable group.app.bubsie.mobile in both provisioning profiles")
    identifier = str(uuid.UUID(data["UUID"])).upper()
    profiles = Path.home() / "Library/Developer/Xcode/UserData/Provisioning Profiles"
    profiles.mkdir(parents=True, exist_ok=True)
    installed = profiles / f"{identifier}.mobileprovision"
    created = False
    try:
        if not installed.exists():
            with installed.open("xb") as output:
                created = True
                output.write(profile.read_bytes())
        yield data["TeamIdentifier"][0], identifier
    finally:
        if created:
            installed.unlink(missing_ok=True)


def build(args, output, work):
    device = args.target == "device"
    sdk = "iphoneos" if device else "iphonesimulator"
    require_xcode(sdk)
    metadata = json.loads(
        subprocess.check_output(
            ["cargo", "metadata", "--locked", "--no-deps", "--format-version", "1"],
            cwd=ROOT,
        )
    )
    version = next(p["version"] for p in metadata["packages"] if p["name"] == "bubsie")
    target = Path(metadata["target_directory"])
    config = "Release" if args.release else "Debug"
    derived = target / "xcode" / args.target
    platform = "iOS" if device else "iOS Simulator"
    arch = "x86_64" if args.target == "sim-x86_64" else "arm64"
    command = [
        "xcodebuild",
        "-quiet",
        "-project",
        PROJECT,
        "-scheme",
        "Bubsie",
        "-configuration",
        config,
        "-destination",
        f"generic/platform={platform}",
        "-derivedDataPath",
        derived,
        f"ARCHS={arch}",
        f"CARGO_TARGET_DIR={target}",
        f"CURRENT_PROJECT_VERSION={args.build_number}",
        f"MARKETING_VERSION={version}",
        *server_settings(),
    ]

    archive = device and args.release
    if archive:
        command += ["-archivePath", work / "Bubsie.xcarchive", "archive"]
        product = work / "Bubsie.xcarchive/Products/Applications/Bubsie.app"
    else:
        command.append("build")
        product = derived / "Build/Products" / f"{config}-{sdk}" / "Bubsie.app"

    with signing(args) as options:
        subprocess.run(command + options, cwd=ROOT, check=True)
    if not (product / "Assets.car").is_file():
        raise SystemExit("Missing compiled asset catalog in Bubsie.app")
    if not device or args.sign or args.team_id:
        subprocess.run(["codesign", "--verify", "--strict", product], check=True)
    stage = work / "Payload/Bubsie.app"
    shutil.copytree(product, stage, symlinks=True)
    artifacts = [stage]
    if archive:
        artifacts.append(work / "Bubsie.xcarchive")
    if args.ipa:
        subprocess.run(["zip", "-qry", "Bubsie.ipa", "Payload"], cwd=work, check=True)
        artifacts.append(work / "Bubsie.ipa")
    for item in artifacts:
        destination = output / item.name
        if destination.is_dir():
            shutil.rmtree(destination)
        item.replace(destination)
        print(destination)


def upload(output, work, team):
    options = work / "ExportOptions.plist"
    options.write_bytes(
        plistlib.dumps(
            {
                "destination": "upload",
                "manageAppVersionAndBuildNumber": False,
                "method": "app-store-connect",
                "signingStyle": "automatic",
                "teamID": team,
                "testFlightInternalTestingOnly": False,
                "uploadSymbols": True,
            }
        )
    )
    subprocess.run(
        [
            "xcodebuild",
            "-exportArchive",
            "-archivePath",
            output / "Bubsie.xcarchive",
            "-exportOptionsPlist",
            options,
            "-exportPath",
            work / "export",
            *automatic_signing(),
        ],
        check=True,
    )


def main():
    args = parse_args()
    folder = {"sim": "simulator", "sim-x86_64": "simulator-x86_64", "device": "device"}
    output = (args.out or ROOT / "target" / folder[args.target]).resolve()
    output.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(dir=output) as directory:
        work = Path(directory)
        build(args, output, work)
        if args.testflight:
            upload(output, work, args.team_id)


if __name__ == "__main__":
    try:
        main()
    except subprocess.CalledProcessError as error:
        raise SystemExit(error.returncode) from None
