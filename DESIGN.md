# Sonvyr desktop interface

Sonvyr is a native Windows music companion (Rust and Iced, no web view). The layout follows the official Spotify desktop client over a blurred night landscape, with Segoe UI and Polish labels.

Layout: title bar (brand, back, home, search, account, window buttons), library sidebar, scrollable content, now-playing column with queue and history, and a player bar. The sidebar shows only covers below 1100 px; the now-playing column can be closed and is hidden below 1000 px. The window has no system frame, so `src/ui.rs` draws resize edges and the title bar drags and maximizes it.

Menus: `src/menu.rs` is the only dropdown. It serves the three dots, right click, the account button and the device picker, and opens at the pointer. Dialogs are reserved for text input and sign-in.

Playback: a requested track shows a spinner and its progress stays still until Spotify reports it playing, so older states cannot rewind the bar. `src/media.rs` publishes the track to Windows media controls and receives media keys.

Motion: menus, dialogs, toasts, pages, hover play buttons and the now-playing column ease in (`iced::Animation`). "Ogranicz animacje" turns this off.

There is no sample data. Signed out, the screens are empty and every control that needs Spotify offers to connect the account. The only bundled picture is the banner and backdrop (`assets/ui/hero.jpg`), blurred once at startup (`src/visuals.rs`). Colours and widget styles live in `src/theme.rs`.

The window starts at 1280 × 820 with a minimum of 900 × 640. The Soloist key is masked and passed through stdin. Tests use a temporary data folder and never touch the saved session or settings.
