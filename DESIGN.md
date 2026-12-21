# Sonvyr desktop interface

Sonvyr is a native Windows music companion. Its main tasks are finding music, choosing a playback device and controlling playback. The interface uses Polish labels and SVG icons.

The existing dark identity is retained with charcoal surfaces and a mint accent. Inter is embedded for consistent typography. The sidebar, browsing area and playback dock have distinct roles. Application branding uses the geometric S signal in assets/sonvyr.svg.

Navigation uses a 240 ms ease-out transition. Idle screens do not run a frame timer. Reduced motion is available in Appearance settings. Playback progress continues to update when motion is disabled. Sliders commit network changes on release.

The supported desktop window starts at 1280 × 820 and has a minimum size of 1000 × 680. Configuration has loading and disabled states. The Soloist key is masked and passed through stdin.

The application icon is embedded in the EXE and window, and supplied to the Windows installer and app registration. Font and Soloist notices remain with their respective assets.
