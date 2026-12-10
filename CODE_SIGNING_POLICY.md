# Code signing policy

Free code signing provided by [SignPath.io](https://about.signpath.io/), certificate by
[SignPath Foundation](https://signpath.org/).

## What is signed

`Pulse-Setup-<version>.exe`, the Windows setup and program, attached to each
[GitHub release](https://github.com/Akspro2006/pulse/releases). Only files built from this
repository by the [Windows release workflow](.github/workflows/release.yml) on GitHub Actions
are signed. Nothing built on a personal computer is signed.

The Android app (`Pulse.apk`) and the Linux build are not signed by SignPath.

## Team roles

| Role | Who |
|---|---|
| Committers and reviewers | [Akspro2006](https://github.com/Akspro2006) |
| Approvers (approve each signing request) | [Akspro2006](https://github.com/Akspro2006) |

All team members use multi-factor authentication for GitHub and SignPath.

## Privacy

Pulse does not send any information to any networked system unless you ask it to. It never
connects to the internet: no accounts, no telemetry, no update checks. The optional phone remote
answers only devices on your local network that know its pairing key. See
[Privacy and safety](README.md#privacy-and-safety).

## Third-party code

Pulse is built from its own source and open-source libraries fetched by Cargo at build time
(listed in `Cargo.lock`). None of them is signed separately.
