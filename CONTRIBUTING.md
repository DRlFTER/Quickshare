# Contributing

Bug reports, test results from other phones and Wi-Fi adapters, and pull
requests are all welcome.

## Build

You need Windows 10 or 11, [Rust](https://rustup.rs) (stable, MSVC toolchain)
and the Visual Studio C++ build tools. Nothing else: `protoc` comes bundled.

```powershell
cargo build --release -p quickshare
```

For quicker rebuilds while working on the interface:

```powershell
cargo build -p quickshare --profile quick
```

Test:

```powershell
cargo test --workspace
```

## Layout

| Path | What's in it |
|---|---|
| `core/` | The protocol: discovery, encryption, transfers, the direct Wi-Fi link |
| `core/src/bin.rs` | `qs-receive`, a console tool for trying the core without the app |
| `core/examples/` | Probes used to investigate Bluetooth and Wi-Fi behaviour |
| `app/src/` | The tray app |
| `app/ui/` | The windows, written in [Slint](https://slint.dev) |

Before changing anything about discovery, the direct link or speed, read the
[research notes](docs/RESEARCH.md): several obvious ideas have been tried.

## Testing without a phone

Set these environment variables before starting the app:

| Variable | Effect |
|---|---|
| `QS_DEMO=1` | Fake devices and transfers |
| `QS_NO_WIFI_DIRECT=1` | Behave like a PC without Wi-Fi Direct |
| `QS_NO_BLUETOOTH=1` | Behave like a PC without Bluetooth |
| `QS_FIREWALL_BLOCKED=1` | Show the firewall warning |

## Releasing

1. Set the new version in `app/Cargo.toml`, then build once so `Cargo.lock`
   picks it up.
2. Add a `## [x.y.z]` section to `CHANGELOG.md`.
3. Commit, then tag and push:

```powershell
git tag vX.Y.Z
```

```powershell
git push origin main vX.Y.Z
```

The release workflow tests, builds, checks that the setup program installs and
uninstalls, and publishes it with the portable zip. To build both locally into
`dist/`, install [Inno Setup](https://jrsoftware.org/isinfo.php) and run:

```powershell
powershell -ExecutionPolicy Bypass -File scripts/package.ps1
```

## Licensing

Contributions are accepted under GPL-3.0-only, the license of the project.
