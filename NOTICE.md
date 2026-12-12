# Notices and credits

Quick Share for Windows is free software under the **GNU General Public License,
version 3 only** (see [LICENSE](LICENSE)). It comes with no warranty.

## Code this project is built on

| What | Where | License |
|---|---|---|
| [RQuickShare](https://github.com/Martichou/rquickshare) by Martichou: `core/` is a modified copy of its `core_lib`, ported to Windows in December 2026 and extended since (direct Wi-Fi link, Bluetooth discovery and transport, sending, and more) | `core/` | GPL-3.0 |
| [NearDrop](https://github.com/grishka/NearDrop) by grishka: the protocol research RQuickShare is based on | reference | Unlicense |
| Protocol definitions from Google ([Nearby](https://github.com/google/nearby), SecureMessage, UKEY2) | `core/src/proto_src/` | Apache-2.0, see each file |
| `wire_format.proto` from The Chromium Authors | `core/src/proto_src/` | BSD-3-Clause |
| [Fluent UI System Icons](https://github.com/microsoft/fluentui-system-icons) by Microsoft | `app/ui/icons/` | MIT |
| [mdns-sd](https://github.com/keepsimple1/mdns-sd), in [Martichou's fork](https://github.com/Martichou/mdns-sd) | dependency | Apache-2.0 or MIT |
| [Slint](https://slint.dev), used under its GPL-3.0 option | dependency | GPL-3.0 |

All other Rust dependencies keep their own licenses. Each release download
includes them in `THIRD-PARTY-LICENSES.txt`.

## Trademarks

Quick Share is a trademark of Google LLC. Galaxy is a trademark of Samsung
Electronics. Windows is a trademark of Microsoft Corporation. This is an
independent, unofficial project: it is not affiliated with, endorsed by or
supported by any of them.
