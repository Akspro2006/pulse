# Code signing policy

> **Status: Pulse releases are not code-signed yet.** Pulse applied for free code signing for
> open-source projects from the [SignPath Foundation](https://signpath.org/), and the application
> was turned down for now because the project isn't well known enough yet. Pulse will apply again
> later. Until then, check each download against `SHA256SUMS.txt` in its release.
>
> This policy stays in place for that application: it describes how signing will work once a
> certificate is granted.

Free code signing for open-source projects is offered by [SignPath.io](https://about.signpath.io/),
with certificates by the [SignPath Foundation](https://signpath.org/).

## What will be signed

`Pulse-Setup-<version>.exe`, the Windows setup and program, attached to each
[GitHub release](https://github.com/Akspro2006/pulse/releases). Only files built from this
repository by the [Windows release workflow](.github/workflows/release.yml) on GitHub Actions
will be signed. Nothing built on a personal computer will be signed.

The Android app (`Pulse.apk`) and the Linux build won't be signed by SignPath.

## Team roles

| Role | Who |
|---|---|
| Committers and reviewers | [Akspro2006](https://github.com/Akspro2006) |
| Approvers (approve each signing request) | [Akspro2006](https://github.com/Akspro2006) |

All team members use multi-factor authentication for GitHub and SignPath.

## Privacy

Pulse does not send any information about you to any networked system unless you ask it to: no
accounts, no telemetry. On Windows it never connects to the internet. On Linux, a separate updater
asks GitHub for a newer release once a day, which you can switch off. The optional phone remote
answers only devices on your local network that know its pairing key. See
[Privacy and safety](README.md#privacy-and-safety).

## Third-party code

Pulse is built from its own source and open-source libraries fetched by Cargo at build time
(listed in `Cargo.lock`). None of them is signed separately.
