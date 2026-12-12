# Research notes: making Quick Share work on Windows

What we learned building this app: what works, what doesn't, what was measured,
and the conclusions that turned out to be wrong. Read it before retrying an idea.

Everything was gathered in December 2026. Each claim is one of:

- **Tested**: seen on the hardware below.
- **Source**: read in someone else's code or documentation, not verified here.
- **Inferred**: our best explanation, not proven.

One phone and one laptop were used, so other hardware may behave differently.

| | |
|---|---|
| Phone | Samsung Galaxy S24, current Quick Share |
| PC | Lenovo IdeaPad 5 Pro 16ARH7, Windows 11 |
| Wi-Fi | Realtek RTL8852BE (Wi-Fi 6), driver 6001.15.123.357 |
| Router | 2.4 GHz only |

## Contents

1. [The short version](#1-the-short-version)
2. [Which protocol this is](#2-which-protocol-this-is)
3. [Getting the phone to see the PC](#3-getting-the-phone-to-see-the-pc)
4. [Windows Firewall](#4-windows-firewall)
5. [Direct link: phone to PC](#5-direct-link-phone-to-pc)
6. [PC to phone without a shared network](#6-pc-to-phone-without-a-shared-network)
7. [Speed](#7-speed)
8. [What Google's source says](#8-what-googles-source-says)
9. [Other projects](#9-other-projects)
10. [Windows and UI notes](#10-windows-and-ui-notes)
11. [Still unknown](#11-still-unknown)
12. [Test tools](#12-test-tools)

## 1. The short version

| Question | Answer |
|---|---|
| Can a Windows PC with a non-Intel adapter talk to Quick Share? | Yes, both directions over shared Wi-Fi |
| Can the phone send with no router? | Yes: Bluetooth to find the PC, then the PC's own Wi-Fi network |
| Can the PC send with no router? | Only if the phone joins the PC's network by hand |
| Can the direct link work while the phone is on Wi-Fi? | No, the phone refuses |
| Can the PC send using the phone's hotspot? | No |
| Is receiving fast? | Yes, about 50 MB/s with the radio free |
| Is sending as fast? | No, about 10 MB/s is this adapter's limit while hosting |

## 2. Which protocol this is

Quick Share began as Samsung's feature. In January 2024 Google and Samsung merged
it with Nearby Share under the Quick Share name. The protocol a current phone
speaks to other devices is Google's Nearby Connections, which
[NearDrop](https://github.com/grishka/NearDrop) reverse-engineered and
[RQuickShare](https://github.com/Martichou/rquickshare) implemented in Rust.
This app cannot talk to phones that only have Samsung's pre-2024 protocol.

## 3. Getting the phone to see the PC

### What has to be true

- **Bluetooth on at the PC** (Tested). The phone sends a Bluetooth LE beacon
  (service `0xFE2C`) when its share sheet opens. The app hears it and
  re-announces itself, which is when the phone is looking. The app turns the
  radio on itself with the Windows Radio API.
- **Visibility "Everyone" on the phone** to be found when the PC sends.

**"Share with Apple devices" can matter, but turning it off isn't a
requirement.** Early on, with it on, the S24 left Wi-Fi while its share sheet
searched, so nothing announced on the network reached it (Tested). Later the
connection worked without turning it off; we haven't pinned down what made the
difference. Try turning it off if the PC doesn't show up.

### mDNS

- The classic service type is `_FC9F5ED42C8A._tcp`, from
  SHA-256("NearbySharing").
- With the Apple setting on, the S24 instead browses `_quickshare._tcp`
  (Tested, by packet capture). Answering on it gets no follow-up. No source we
  found mentions this type. The app announces both, which does no harm.
  *We first thought the new type was the fix; at the time, turning the Apple
  setting off was.*
- The PC re-announces every 10 seconds, so discovery doesn't depend on Bluetooth.
- **Skip link-local addresses.** Windows gives its virtual Wi-Fi Direct adapters
  `169.254.x.x` addresses a phone can't reach. IPv6 and loopback are skipped too.
- **A search that starts before the phone joins a network never hears it**
  (Tested). The app searches again 2 and 8 seconds after a phone joins the PC's
  network.

### Bluetooth scanning on Windows

The service-data filter that works on Linux filtered out the phone's beacon on
Windows. The scan is now unfiltered and the code checks for the UUID itself
(`core/src/hdl/ble.rs`, `blea_windows.rs`).

### Things that looked like the cause and weren't

- The router blocking multicast or isolating clients.
- Devices being on different bands (the router has only one).
- Windows showing the network as "Name 2": that is only its profile label.

## 4. Windows Firewall

- On a network marked **Public**, incoming connections are blocked. The narrow
  fix is an allow rule for this program only, not changing the network type.
- A **block** rule left behind by a dismissed Windows prompt wins over an allow
  rule, so the app deletes its program's inbound rules before adding one.
- The app's rule is limited to the local subnet, on all network profiles.
- The rule is tied to the path of the `.exe`. Moving the app means allowing it
  again.

## 5. Direct link: phone to PC

Worked 7 times out of 7 once the reliability fixes below were in (Tested).

### Sequence

1. The PC broadcasts a Bluetooth LE advert and listens on Bluetooth Classic.
2. The phone finds it and connects over RFCOMM.
3. Those bytes are bridged over loopback into the normal TCP listener, so the
   usual handshake and encryption run unchanged.
4. The PC starts its own Wi-Fi network and sends `UPGRADE_PATH_AVAILABLE`
   (`WIFI_HOTSPOT`) inside the encrypted channel.
5. The phone joins, in about 6 seconds, and sends `CLIENT_INTRODUCTION`. The PC
   acknowledges.
6. The phone sends `LAST_WRITE_TO_PRIOR_CHANNEL`. The PC answers
   `SAFE_TO_CLOSE_PRIOR_CHANNEL`, then a plain `Disconnection`.
7. The transfer moves to the Wi-Fi socket with the same keys and sequence
   numbers.

Code: `core/src/hdl/direct.rs` and `upgrade.rs`, hooked in `inbound.rs`.

### The Bluetooth LE advert

Service data for UUID `0xFEF3`. It is longer than the 31 bytes a classic advert
holds, so it needs **extended advertising**.

```text
48                  version 2, socket version 2, full form
fc 9f 5e            service id hash
00 00 00 NN         length of what follows, big-endian
  23                version 1, point-to-point
  fc 9f 5e          service id hash
  xx xx xx xx       endpoint id (the same one as in the mDNS name)
  LL <info>         endpoint info: flags, 16 identity bytes, name
  xx xx xx xx xx xx the PC's Bluetooth address
  00 00             extra
xx xx               random device token
00                  no extra fields
```

- A real address makes the phone connect over RFCOMM. One other project puts
  zeros there on purpose, to push phones to BLE instead (Source).
- RFCOMM service UUID: `a82efa21-ae5c-3dde-9bbc-f16da7b16c5a`.

### Pairing

The RFCOMM listener uses
`SocketProtectionLevel::BluetoothEncryptionAllowNullAuthentication`, so the phone
connects without pairing. During testing the phone was already paired with the
PC and showed a pairing request and then hung; removing it from Windows'
Bluetooth devices once fixed it (that the old pairing caused it is Inferred).

### Hosting the network

- `WiFiDirectAdvertisementPublisher`, as an autonomous group owner with **legacy
  settings** on. To the phone it is an ordinary access point. Google's own
  Windows code does the same (Source).
- SSID and password are chosen by the app. The PC is `192.168.137.1`.
- The band and channel are Windows' choice. There is no API to ask for 5 GHz.
- Windows logs it as 802.11n even when it is clearly faster, so don't trust that
  label (see [Speed](#7-speed)).

### Making it reliable

The first version joined 2 times in 3, and once the phone cancelled midway.

| Fix | Why |
|---|---|
| Same SSID and password for the whole run | A phone that saw the network can rejoin |
| Network stays up 20 s after a transfer | It doesn't vanish under the phone |
| Offer once more after `UPGRADE_FAILURE` | One failed join isn't final |
| Wait 60 s for the join | The phone's own timeout arrives first |
| Register each client through `ConnectionRequested` and `WiFiDirectDevice::FromIdAsync` | Otherwise Windows drops clients about every 2 minutes (Source: a comment in Google's code). The event does fire here (Tested); a transfer over 2 minutes has not been tried |

The 78 MB cancel in an early test was never explained.

### What doesn't work

- **Phone on shared Wi-Fi.** It refuses a `WIFI_HOTSPOT` offer within about
  120 ms. This is deliberate in Google's code, because joining would drop its
  Wi-Fi. That is why the **Direct link** switch hides the PC from mDNS: the phone
  must find it over Bluetooth.
- **Offering `WIFI_DIRECT` instead.** The phone doesn't refuse, tries for about
  27 seconds and gives up, and never associates. Probably it wants a real Wi-Fi
  Direct group, not a legacy access point (Inferred).
- **A real Wi-Fi Direct group owner.** Google's Windows code has it behind a
  switch that is off, citing 20 to 60% connection failures (Source).

### Which PCs can do it

Bluetooth with classic, peripheral role and extended advertising, plus a Wi-Fi
adapter with Wi-Fi Direct. Windows adds a "Wi-Fi Direct Virtual Adapter"
(device ID containing `vwifimp_wfd`) for adapters whose driver supports it,
which is how the app checks. In `netsh wlan show wirelesscapabilities`, look for
`Wi-Fi Direct GO : Supported`.

Phones that can't receive extended advertising, some budget and older models,
won't see the PC this way (Inferred). Turning Direct link off still works for
them.

## 6. PC to phone without a shared network

| Route | Result |
|---|---|
| Find the phone over Bluetooth, as Google's app would | **No** |
| Connect over Bluetooth Classic (RFCOMM) | **No**: the phone offers no Quick Share service |
| Connect over BLE GATT ("Weave") | **No**: the phone's adverts are not connectable |
| Ask the phone to upgrade during a normal send | **No**: nothing is offered back |
| Join the phone's own hotspot | **No**: it doesn't accept Quick Share there |
| Phone Link's Instant Hotspot | Not tried, rejected as too unreliable to depend on |
| **The phone joins the PC's network** | **Yes** |

### Bluetooth, in detail

With Quick Share on Everyone and the screen on, the S24 broadcasts only a short
advert (29 bytes, first byte `0x4a`: version 2, short form). It carries no
Bluetooth address.

- Its SDP records list calls, contacts and file push, but no Nearby service.
- The `0x4a` form means "connect over BLE". Google's iOS code does that with a
  GATT protocol called Weave (service `FEF3`, write characteristic
  `00000100-0004-1000-8000-001a11000101`, notify `...000102`). Google's Windows
  code leaves it unimplemented (Source).
- But every advert from the phone, legacy and extended, reports
  `connectable = false` and `scannable = false`, and Windows will not connect
  (Tested with `gattprobe`). There is nothing to run Weave on.

Google's own Windows app has the same limit: its
[help page](https://support.google.com/android/answer/13801258) requires the
same network, or the phone's hotspot with the PC joined to it.

### The phone's hotspot

The advice in that help page didn't work for sending *to* the phone. While
hosting a hotspot the S24 answered one mDNS query with a port that refused
connections (probably left over from home Wi-Fi), and after Quick Share was
reopened it didn't answer at all. Phone-to-PC over that hotspot does work.

### What works

The PC hosts a network with a fixed name and password, and the phone joins it as
ordinary Wi-Fi, by scanning a QR code. It is then a normal client on a normal
network, so it advertises Quick Share and the PC sends as usual. In the app this
is **Use this PC's Wi-Fi**. It only appears when the phone isn't listed, so
shared Wi-Fi stays the default.

The network turns off 5 minutes after starting if no phone joins, 2 minutes
after the last send (30 seconds after a **Faster** one), or when the window is
closed and nothing is sending.

## 7. Speed

### Measurements

| Path | Speed | Notes |
|---|---|---|
| Phone to PC, debug build, direct link | 2 MB/s | CPU-bound decryption |
| Phone to PC, direct link, before the fixes | 5.5 MB/s | Our own bug |
| Phone to PC, through the router | 4.2 MB/s | 2.4 GHz, before the fixes |
| Phone to PC, direct link, PC on 2.4 GHz Wi-Fi | 8 MB/s (9.5 steady) | 113 MB |
| Phone to PC, direct link, radio free | 47 to 51 MB/s | 113 MB and 718 MB |
| PC to phone, PC's network, 64 KB send buffer | 7.7 MB/s | 718 MB, radio free |
| PC to phone, PC's network, 4 MB send buffer | 9.4 MB/s | |
| Plain browser download from the PC, same network | 8.0 to 9.7 MB/s | No Quick Share code at all |

### Bottlenecks found in code

1. **A 10 µs sleep that took 15.6 ms.** After every chunk the receiver slept
   "briefly". Windows rounds sleeps up to its timer tick, and the phone sends
   64 KB chunks over the direct link, which works out to about 5.5 MB/s. Now it
   yields, and reports progress at most every 100 ms.
2. **Slow AES.** `libaes` ran at 132 MB/s; RustCrypto's `aes` + `cbc` does
   1951 MB/s with identical output, checked against a NIST vector.
3. **A 64 KB send buffer.** Windows doesn't grow it for non-blocking sockets, so
   only 64 KB was ever in flight. The app asks for 4 MB.
4. **A desync bug**, not speed: if another event won a `tokio::select!` while a
   frame's 4-byte length was half read, those bytes were lost.

Also: `TCP_NODELAY` on both ends, and optimised dependencies in debug builds.

> **Wrong turn.** For a long while we blamed the 5.5 MB/s on Windows' 802.11n
> access point, because it didn't change with the PC's Wi-Fi switched off. The
> sleep was hiding the radio's real speed. Look at the gaps between chunks
> (15 ms then, 2 ms now) before blaming the radio.

### One radio, one channel

This adapter hosts its network on the same channel as the Wi-Fi it is connected
to. On a 2.4 GHz router that pins the direct link to 2.4 GHz. Disconnecting
first lets Windows choose a fast channel. That is the **Faster** button, offered
when the PC is on 2.4 GHz, the adapter has 5 GHz, and it would save at least
15 seconds (files over about 270 MB). Windows tries to reconnect after about 43
seconds, so the app disconnects again while the transfer runs.

On a 5 GHz home network the direct link should follow the router onto 5 GHz
without pausing anything (Inferred, not tested).

AirDrop avoids all this: Apple's AWDL switches one radio between the router's
channel and a 5 GHz channel in time slices. Windows gives apps nothing similar.

### Why sending is slower than receiving

With the phone reporting 5 GHz, -38 dBm and link rates of 1200 / 1080 Mbit/s,
the PC still sends at about 10 MB/s. Two downloads at once totalled *less* than
one (5.3 MB/s), so it isn't per-connection delay. A plain web server does no
better than Quick Share. The limit is below the app, most likely in how the
Realtek driver transmits while it is the access point (Inferred).

| Tried | Effect on sending |
|---|---|
| 4 MB send buffer | 7.7 to 9.4 MB/s |
| Driver setting **Leisure Power Save** = Low | Removed dips to 3 MB/s; average 8.0 to 9.7 MB/s |
| Windows Wi-Fi power saving = Maximum Performance, on battery | None |
| Lenovo "Extreme Performance" profile | None |

Not tried: running plugged in, another adapter, a newer driver (Microsoft's
catalog lists .362, a small revision with no notes), or hosting with Windows
Mobile Hotspot. Mobile Hotspot can choose 5 GHz but is also built on Wi-Fi
Direct and needs an internet connection to share, which **Faster** removes.

## 8. What Google's source says

From [google/nearby](https://github.com/google/nearby), read for the upgrade
protocol (all Source):

- The advertiser hosts the upgraded network and the discoverer joins it.
- `CLIENT_INTRODUCTION` and its acknowledgement are the first frames on the new
  channel; `LAST_WRITE` and `SAFE_TO_CLOSE` go over the old one; the final
  `Disconnection` is sent unencrypted.
- Both channels share one UKEY2 context, so sequence numbers carry over.
- A device connected over Wi-Fi LAN refuses a hotspot upgrade: joining would
  destroy that connection.
- The Windows hotspot is `WiFiDirectAdvertisementPublisher` in legacy mode, with
  an SSID of `DIRECT-<number>` and an 8-hex-digit password.
- It keeps a `WiFiDirectDevice` for each client, to stop Windows disconnecting
  them every two minutes (internal bug 236805122).
- The Windows BLE socket is a stub.

## 9. Other projects

| Project | What we took from it |
|---|---|
| [RQuickShare](https://github.com/Martichou/rquickshare) | The core this app is built on |
| [NearDrop](https://github.com/grishka/NearDrop) | [Protocol notes](https://github.com/grishka/NearDrop/blob/master/PROTOCOL.md): mDNS names, endpoint info, the `FE2C` beacon |
| [google/nearby](https://github.com/google/nearby) | The upgrade protocol and Windows hotspot |
| [open-quickshare](https://github.com/ignotusbucius/open-quickshare) | [BLE receiver notes](https://github.com/Kraven1109/open-quickshare/blob/main/docs/BLE_RECEIVER_DISCOVERY.md), a possible way to keep "Share with Apple devices" on (not tried with this phone) |
| [mtch3n/quickshare#3](https://github.com/mtch3n/quickshare/pull/3) | Weave with the PC as server, the reverse of what we needed |
| [omarchy-samsung-quickshare](https://github.com/marcho78/omarchy-samsung-quickshare) | The "Share with Apple devices" setting |

We found no open-source Windows app that does the direct link.

## 10. Windows and UI notes

- **Don't rely on notifications** for the accept prompt: Do Not Disturb hides
  them. The app uses its own always-on-top window.
- **A web view is heavy.** The first UI (Tauri and React) used 95 MB of private
  memory with a window open; the Slint rewrite uses 7.5 MB, and 3.3 MB in the
  tray.
- Slint centres children that have no `x`/`y`; `row` is a reserved word; run
  callbacks before `PopupWindow.close()`.
- With winit's drag and drop off, call `OleInitialize` yourself.
- Windows can only be created once the event loop is running.
- The first Explorer context menu only accepts packaged apps, so **Send with
  Quick Share** sits under "Show more options".
- Turning the Bluetooth radio on can be refused by the privacy setting under
  *Radios*.

## 11. Still unknown

- A direct-link transfer longer than 2 minutes.
- Any phone other than the S24, and any other Wi-Fi adapter.
- Whether opening Quick Share on the phone is enough when the PC has no
  Bluetooth.
- Why the connection now works with "Share with Apple devices" on, when at first
  it didn't.
- The direct link with the PC on a 5 GHz network.
- Adding the firewall rule from the app's **Allow** link on a PC that blocks it.

## 12. Test tools

Run `cargo run -p rqs_lib --example <name>`:

| Example | Does |
|---|---|
| `blescan` | Lists nearby `FEF3` and `FE2C` adverts |
| `gattprobe` | Tries to open a GATT connection to the phone |
| `rfcommprobe -- <address>` | Lists a paired phone's RFCOMM services |
| `hostnet` | Hosts a test network |

`qs-receive` is the core without the app: `cargo run -p rqs_lib --bin qs-receive`,
with `find`, `send` and `diag` modes. Build it in release before timing anything.

| Variable | Effect |
|---|---|
| `QS_NO_LAN=1` | Hide from mDNS, so only Bluetooth finds the PC |
| `QS_OFFER_ALWAYS=1` | Offer the direct link over Wi-Fi connections too |
| `QS_OFFER_MEDIUM=direct` | Offer it as `WIFI_DIRECT` |
| `QS_MEDIUMS=hotspot,direct,…` | Mediums advertised when sending |
| `QS_DEVICE_NAME=…` | Use another device name |

The variables for the app itself are in [CONTRIBUTING.md](../CONTRIBUTING.md).
