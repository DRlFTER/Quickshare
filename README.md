<div align="center">

<img src="app/icons/icon.png" width="96" alt="">

# Tidedrop

**Send files between Android and Windows, on any Wi-Fi adapter, or with no network at all.**

Works with Quick Share. Free, open source, no account.

[![CI](https://github.com/DRlFTER/Quickshare/actions/workflows/ci.yml/badge.svg)](https://github.com/DRlFTER/Quickshare/actions/workflows/ci.yml)
[![Platform](https://img.shields.io/badge/platform-Windows%2011-0078d4)](#requirements)
[![Built with Rust](https://img.shields.io/badge/built%20with-Rust-b7410e)](https://www.rust-lang.org)
[![License: GPL v3](https://img.shields.io/badge/license-GPLv3-blue)](LICENSE)

[Download](../../releases/latest) · [How to use](#using-it) · [Troubleshooting](#troubleshooting) · [Build](CONTRIBUTING.md) · [Research notes](docs/RESEARCH.md)

<br>

<img src="docs/demo.gif" width="540" alt="Right-click a file in Explorer, choose Send, pick your phone, and it is sent">

<sub>Windows 11 only · Folders can't be sent yet · The installer isn't code-signed yet</sub>

</div>

## Why

Samsung's Quick Share app for Windows expects particular hardware, such as an
Intel Wi-Fi adapter. Google's Quick Share app for Windows is the other choice,
but it is really heavy for something you leave waiting in the background. This
one is a small independent app that speaks the same protocol, so your phone's
built-in Quick Share can see it. Nothing to install on the phone.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/chart-vs-google-dark.svg">
  <img src="docs/chart-vs-google-light.svg" width="840" alt="This app against Google's Quick Share: 14 times less memory in the background, 12 times less while open, 8 times smaller on disk. Memory while waiting in the background: 3 to 6 MB against 86 MB. Memory with the window open: 7.5 MB against 88 MB. Size on disk: 18 MB against 139 MB.">
</picture>

Idle CPU use is negligible.

<sub>Measured on one Windows 11 laptop with no transfer running: private memory, as
Task Manager shows it. Google's app is version 1.0.2757.0, signed out.</sub>

## Features

- **Both directions.** Files, photos, videos, text and links.
- **No router needed.** With **Direct link** on, the phone finds the PC over
  Bluetooth and the transfer moves to the PC's own Wi-Fi network.
- **Safe to leave running.** Nothing arrives until you press Accept, and a PIN
  lets you check you're talking to the right device.
- **Fits Windows.** Drag files onto a device, paste with <kbd>Ctrl</kbd>+<kbd>V</kbd>,
  or right-click in Explorer → *Send with Quick Share*.
- **Light.** A native app of about 18 MB with no web view; a few MB of memory
  while it waits in the tray.
- **Local only.** No account, no Google or Samsung servers, no telemetry.

<p align="center">
<img src="docs/screenshot.png" width="360" alt="The main window: nearby devices, staged files and the Direct link switch">
&nbsp;&nbsp;
<img src="docs/screenshot-popup.png" width="320" alt="The popup: accept or decline an incoming transfer and follow its progress">
</p>

## Requirements

| | |
|---|---|
| **PC** | Windows 11, 64-bit. Windows 10 is untested. |
| **Phone** | Android with Quick Share. Tested with a Galaxy S24. |
| **With Direct link off** | Both on the same Wi-Fi network. Bluetooth helps the PC show up. |
| **For Direct link** | Bluetooth with LE advertising, and Wi-Fi Direct. The switch is greyed out if your PC lacks them. |

## Install

Version 1.0.0 still shows the name *Quick Share* in Windows: in the setup file,
the Start menu, Explorer and Installed apps.

1. Download `QuickShare-…-windows-x64-setup.exe` from the
   [latest release](../../releases/latest).
2. Run it. It installs the app with a Start menu shortcut and, unless you untick
   them, starts it when you sign in, adds *Send with Quick Share* to Explorer
   and allows phones on the local network through Windows Firewall.

Nothing else is needed: no runtime or driver to install first.

The setup program isn't code-signed yet, so Windows may show **Windows protected
your PC**. Choose **More info → Run anyway**, or [build it
yourself](CONTRIBUTING.md). The startup and Explorer options can be changed
later by right-clicking the tray icon.

**Portable:** instead, extract `QuickShare-…-windows-x64.zip` to a folder you'll
keep and run `quickshare.exe`. If a firewall warning appears in the app, press
**Allow**.

## Using it

### Phone → PC

1. On the phone, select something, tap **Share → Quick Share**.
2. Tap your PC.
3. Press **Accept** on the PC. Files land in **Downloads**.

### PC → phone

1. On the phone, open Quick Share and set it to **Everyone**, with the screen on.
2. On the PC, drop files onto the phone's icon (or click it and choose files).
3. Accept on the phone.

Phone not on the same Wi-Fi? Choose **Use this PC's Wi-Fi** and scan the QR code
with the phone's camera.

### Which connection does it use?

| Direct link | Phone → PC | PC → phone |
|---|---|---|
| **On** (default) | Found over Bluetooth, sent over the PC's own Wi-Fi network | Shared Wi-Fi, or *Use this PC's Wi-Fi* |
| **Off** | Over your shared Wi-Fi network | Shared Wi-Fi, or *Use this PC's Wi-Fi* |

### Speed

Measured with a Galaxy S24 and a laptop with a Realtek
RTL8852BE. Yours will differ.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/chart-speed-dark.svg">
  <img src="docs/chart-speed-light.svg" width="840" alt="Direct link with the PC also on a 2.4 GHz network: about 8 MB/s. Direct link with the PC's Wi-Fi disconnected: about 45 MB/s. PC to phone over the PC's own network: about 9 MB/s.">
</picture>

For large files the app can offer **Faster**, which pauses the PC's Wi-Fi (and
so its internet) until the transfer ends. It is still experimental.

## Troubleshooting

**The phone doesn't see the PC**
- Turn on Bluetooth on the PC.
- Check that both are on the same network, or turn **Direct link** on.
- Set the PC to **Visible to everyone** (the menu at the bottom of the window).
- Still having trouble on a Samsung phone? Try turning **Share with Apple
  devices** off in Quick Share settings.

**The PC doesn't see the phone**
- Set Quick Share on the phone to **Everyone** and keep the screen on.
- Use **Use this PC's Wi-Fi** instead.

**Something else** — the log is at `%LOCALAPPDATA%\QuickShare\quickshare.log`.
Please [open an issue](../../issues/new/choose) and attach the relevant lines.

## Uninstall

Use **Settings → Apps → Installed apps → Quick Share → Uninstall**. Your settings
(`HKCU\Software\QuickShare`) and the log folder (`%LOCALAPPDATA%\QuickShare`)
stay for a later install.

For the portable copy: turn off the two tray menu options, choose **Quit**, then
delete the folder. If you pressed Allow, a firewall rule named *Quick Share*
remains.

## Credits and license

Built on [RQuickShare](https://github.com/Martichou/rquickshare) by Martichou,
which builds on the research in [NearDrop](https://github.com/grishka/NearDrop).
The interface uses [Slint](https://slint.dev). Full list in [NOTICE.md](NOTICE.md).
Built with help from Claude, and tested on real devices.

If Tidedrop is useful to you, a star on GitHub helps other people find it.

Licensed under [GPL-3.0-only](LICENSE).

<sub>Unofficial project, not affiliated with Google or Samsung. Quick Share is a trademark of Google LLC.</sub>
