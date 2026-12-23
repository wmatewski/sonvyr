# Sonvyr

Sonvyr is an independent, open-source Windows music desk built with Rust, Iced, rspotify and Spotify Soloist. It uses a native desktop window and has no Electron runtime.

## Features

- Browse saved tracks, playlists and recently played music.
- Search tracks, albums, artists and playlists, browse releases, and create or add tracks to playlists.
- Play playlists made by Spotify (Discover Weekly, Daily Mix, editorial lists). The ones saved to your library appear with their tracks; others are picked up from your listening history or added from a share link. The Web API hides these playlists, so Sonvyr reads them through Spotify's private interface using [librespot](https://github.com/librespot-org/librespot). This is unofficial, may conflict with Spotify's terms and can stop working at any time.
- Follow the lyrics of the current track, line by line in time with the music; click a line to jump to it. The microphone button in the player bar opens them. Spotify's lyrics are read through its private interface; when it has no timed ones, Sonvyr asks [LRCLIB](https://lrclib.net), sending the title, artist, album and length of the track.
- Manage the active queue and control playback, volume, shuffle and repeat.
- Select Spotify Connect devices and optionally start the local Soloist player.
- Install per user with a Windows installer, Start menu shortcuts and an entry in Installed apps.
- Check GitHub Releases on startup and install verified updates from Settings.

## Spotify setup

Choose **Zaloguj się przez Spotify** on the home screen. The browser handles authorization using PKCE. The application uses its built-in Spotify Client ID and needs no client secret.

Maintainers can change `CLIENT_ID` in `src/backend.rs`. The Spotify application must register `http://127.0.0.1:8898/callback` as a redirect URI. Development Mode accounts must be authorized in the [Spotify Developer Dashboard](https://developer.spotify.com/dashboard).

The Windows installer offers a Soloist component that downloads it directly from Spotify. If the download fails, retry from Settings. The installer opens the Soloist setup screen when you launch Sonvyr from its finish page. Open **Settings → Soloist** to install Soloist directly from Spotify, open the API key dashboard and paste your own key into the masked input. Generating a key requires Premium. Sonvyr sends the key to `soloist setup-api-key` through stdin and clears the input. The key is never included in command arguments or settings.json. Soloist stores its own key and session under Sonvyr's local data directory in `soloist/data`. Keep this directory private.

Start Soloist and select **Sonvyr Desktop** in the official Spotify app on the same local network to pair it for the first time. Later launches restore the pairing. Sonvyr controls playback using the existing Spotify Web API integration. Soloist also exposes its local WebSocket interface on loopback with an automatically assigned port.

The Web API session is encrypted with Windows DPAPI for the current user and restored on startup. Signing out removes this session and stops Soloist. Closing Sonvyr also stops its Soloist process. Soloist pairing and its key remain saved. Remove `soloist/data` while Soloist is stopped to forget them. Old `connect` data from earlier versions is unused and can be removed.

Use **Install / update Soloist** to replace an expired build. Soloist is downloaded at runtime from Spotify and is excluded from Sonvyr release artifacts. Its license notices are retained next to its executable. Audio quality is managed by Soloist. Normalization can be set in Sonvyr and applies after restarting the player.

See the [Soloist setup guide](https://developer.spotify.com/personal/documentation/soloist/tutorials/getting-started). Each user generates a private key. Never distribute a shared key.

Sonvyr is unofficial and has no affiliation with Spotify. Spotify and its marks belong to their respective owners. Use is subject to the [Spotify Developer Policy](https://developer.spotify.com/policy) and [Developer Terms](https://developer.spotify.com/terms). Spotify may require written permission for products that replace its core experience. Development Mode is intended for personal use.

## Desktop interface

Version 0.4.0 rebuilds the native interface in the style of the official Spotify client, with its own title bar: a library sidebar, home with shortcuts and card shelves, playlist, album, artist, search and settings pages, a now-playing column with queue and history, and a player bar. Everything it lists comes from your Spotify account.

Right click, or the three dots, opens a menu on tracks, playlists and albums. Windows media controls work: media keys, the volume flyout and the lock screen. Space toggles playback, Ctrl+Left/Right changes track, Ctrl+K focuses search, Alt+Left goes back and Esc closes menus and dialogs. Appearance settings offer two themes, three accent colors, compact rows and reduced motion. See [DESIGN.md](DESIGN.md).

## Build on Windows

Install the stable Rust toolchain, Visual Studio Build Tools with the C++ desktop workload and Windows SDK, and NSIS 3. Then run

```powershell
cargo test --locked
cargo build --release --locked
./scripts/package.ps1
```

The packaging script includes the x64 Visual C++ runtime DLLs from the Visual Studio redistributable directory. The installer is written to `target/Sonvyr-Setup.exe`. The app stores settings and local-player credentials under the current user's local application data. Uninstalling preserves this data.


## Updates

The updater checks releases in this repository. A newer release must contain `Sonvyr-Setup.exe` with a GitHub-provided SHA-256 digest. Sonvyr verifies the download before starting the silent installer and restarting. Releases are unsigned and Windows SmartScreen may show a warning. A checksum establishes download integrity against GitHub release metadata, and does not provide an independent publisher signature.

See [CONTRIBUTING.md](CONTRIBUTING.md) for review and release rules.

## License

MIT. Dependencies retain their respective licenses.
