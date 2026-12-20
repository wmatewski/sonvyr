# Sonvyr

Sonvyr is an independent, open-source Windows music desk built with Rust, Iced, rspotify and librespot. It uses a native desktop window and has no Electron runtime.

## Features

- Browse saved tracks, playlists and recently played music.
- Search tracks, albums, artists and playlists, browse releases, and create or add tracks to playlists.
- Manage the active queue and control playback, volume, shuffle and repeat.
- Select Spotify Connect devices and optionally start the local librespot player.
- Install per user with a Windows installer, Start menu shortcuts and an entry in Installed apps.
- Check GitHub Releases on startup and install verified updates from Settings.

## Spotify setup

Choose **Zaloguj się przez Spotify** on the home screen. The browser handles authorization using PKCE. The application uses its built-in Spotify Client ID and needs no client secret.

Maintainers can change `CLIENT_ID` in `src/backend.rs`. The Spotify application must register `http://127.0.0.1:8898/callback` as a redirect URI. Development Mode accounts must be authorized in the [Spotify Developer Dashboard](https://developer.spotify.com/dashboard).

Click any track row to play it. When no Connect device is active, Sonvyr can start its local player and prompt for its separate librespot authorization. This behavior, list density and accent colors are configurable in Settings.

The Web API session is encrypted with Windows DPAPI for the current user and restored on startup. Signing out removes the saved Web API session.

Playback requires a Spotify Premium account and an available Connect device. The optional local player uses librespot's separate browser authorization and may be affected by Spotify service changes. Its reusable credentials are stored in the current user's local application data directory. Sign-out stops the player. Remove the `connect` directory in Sonvyr's local data to forget its cached credentials.

Sonvyr is unofficial and has no affiliation with Spotify. Spotify and its marks belong to their respective owners. Use is subject to the [Spotify Developer Policy](https://developer.spotify.com/policy) and [Developer Terms](https://developer.spotify.com/terms). Spotify may require written permission for products that replace its core experience. Development Mode is intended for personal use.

## Build on Windows

Install the stable Rust toolchain, Visual Studio Build Tools with the C++ desktop workload and Windows SDK, and NSIS 3. Then run

```powershell
cargo test --locked
cargo build --release --locked
& "${env:ProgramFiles(x86)}\NSIS\makensis.exe" installer/Sonvyr.nsi
```

The installer is written to `target/Sonvyr-Setup.exe`. The app stores settings and local-player credentials under the current user's local application data. Uninstalling preserves this data.

The build pins `vergen` 9.0.6 because librespot 0.8.0's published build script is incompatible with vergen 9.1. Remove the pin after upgrading to a fixed librespot release.

## Updates

The updater checks releases in this repository. A newer release must contain `Sonvyr-Setup.exe` with a GitHub-provided SHA-256 digest. Sonvyr verifies the download before starting the silent installer and restarting. Releases are unsigned and Windows SmartScreen may show a warning. A checksum establishes download integrity against GitHub release metadata, and does not provide an independent publisher signature.

See [CONTRIBUTING.md](CONTRIBUTING.md) for review and release rules.

## License

MIT. Dependencies retain their respective licenses.
