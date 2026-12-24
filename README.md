# Nexus

A desk console for Windows: buttons and widgets on an old Android phone, app volumes on six physical faders.

- **On the phone**: apps, macros, music, games, wallpapers, weather, batteries, temperatures, Spotify, OBS and your Home Assistant devices.
- **On the PC**: Nexus Studio, where you lay out the pages and connect everything else.
- **The faders** (optional): a Raspberry Pi Pico with six potentiometers. Nexus uploads the firmware for you.

The interface is in English and Italian.

## Requirements

- Windows 10 or 11, 64-bit.
- An Android phone on the same network. The `Nexus` app needs Android 11 or later; any browser works too.

## Install

1. Download `Nexus_…_x64-setup.exe` from the [releases page](https://github.com/Aeloth54/nexus-deck/releases) and open it. It has no paid code-signing certificate, so Windows SmartScreen may say the publisher is unknown.
2. Nexus lives next to the clock: click it to open the Studio.
3. In **System → Phone**, turn on "Use Nexus from the phone" and scan the code with the phone's camera.
4. The phone offers to install the Nexus app, straight from the PC: no cable, no developer options. You can also use Nexus in the browser.
5. The phone shows a number: approve the matching one in the Studio.

The same app is on the releases page: [`Nexus.apk`](https://github.com/Aeloth54/nexus-deck/releases/latest/download/Nexus.apk). After the first time, the phone updates from the PC.

On Android 15 or later, the permission to turn the screen off can be blocked for apps installed by hand: open Nexus in the phone's app settings and choose "Allow restricted settings" from the menu.

Updates install by themselves, and only if they are signed by the publisher of Nexus.

## Security

**Use it only on a network you trust.** The phone and the PC talk over plain HTTP, so whoever controls the network can see the traffic. Never expose port 8100 to the Internet. See [SECURITY.md](SECURITY.md) for details.

## Where things are stored

Files are in `%APPDATA%\Nexus`. Service credentials are in `secrets.bin`, encrypted by Windows for your user. Nexus only contacts GitHub for updates and the services you connect: Spotify, Home Assistant, Open-Meteo, micropython.org.

## Build

You need Rust, Node 24 and `cargo install tauri-cli --version ^2`.

```
cd ui && npm ci && cd ..
node tools/build.mjs
```

The installer ends up in `target/rel/release/bundle/nsis`. To publish your own releases:

- create your key with `cargo tauri signer generate -w ~/.nexus-firma/aggiornamenti.key` and copy the public part to `crates/nexus-app/updates.pub`;
- if the key has a password, put it in `NEXUS_FIRMA_PASSWORD`;
- build with `NEXUS_REPO=user/repository`;
- publish the installer together with its `.sig` file.

The Android app is in `android/`: `./gradlew embed` builds it and puts it inside Nexus. It needs a JDK and the Android SDK, with `ANDROID_HOME` pointing to it. To sign it with your own key, put `app.jks` and `app.properties` (`key=` its alias, `password=`) in `~/.nexus-firma`; otherwise the debug key is used. A phone only updates to an app signed with the same key.

The optional helper for temperatures and fans is in [`sensors/`](sensors/README.md).

## Checks

The interface goes first: the engine carries it inside.

```
cd ui && npm ci && npm run check && npm test && npm run build && cd ..
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
cd android && ./gradlew lintRelease testDebugUnitTest
```

From the command line, `nexus run [--lan] [--faders] [--port N] [--config F] [--settings F]` starts a test copy, and `nexus check-config` lists the buttons that cannot run.

## License

Copyright © 2026 Aeloth54. Nexus is free software under the [GNU General Public License, version 3](LICENSE): you can use, study, change and share it; if you distribute a changed version, share its source code under the same license. It comes with no warranty.

## Components and trademarks

Libraries and their licenses are listed in [THIRD-PARTY.md](THIRD-PARTY.md). Nexus is not affiliated with Spotify, Home Assistant, OBS, Microsoft, Google or Raspberry Pi: names and trademarks belong to their owners.
