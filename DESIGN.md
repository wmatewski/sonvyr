# Sonvyr desktop interface

Sonvyr is a native Windows music companion. Its main tasks are finding music, choosing a playback device and controlling playback. The interface uses Polish labels and SVG icons.

The existing dark identity is retained with charcoal surfaces and a mint accent. Inter is embedded for consistent typography. The sidebar, browsing area and playback dock have distinct roles. Application branding uses the geometric S signal in assets/sonvyr.svg.

Navigation uses a 180 ms ease-out entrance with six pixels of travel. Idle screens do not run a frame timer. Reduced motion is available in Appearance settings. Playback progress updates four times per second, independently of the cached library view. There is no continuously animated decorative equalizer. Sliders commit network changes on release and keep their position while being dragged.

Track lists use flat rows, rounded artwork, generous section spacing and an accent for the current track. Clicking the current track toggles playback. Search has a single persistent input and selected category chips. The playback dock exposes the active output device and connection state. Play/pause updates immediately; requests are serialized and rapid clicks coalesce to the latest intent. Old playback responses cannot override newer controls. Artwork is decoded and resized to at most 192 pixels on a background worker; downloads are deduplicated across views.

The supported desktop window starts at 1280 × 820 and has a minimum size of 1000 × 680. Configuration has loading and disabled states. The Soloist key is masked and passed through stdin.

The application icon is embedded in the EXE and window, and supplied to the Windows installer and app registration. Font and Soloist notices remain with their respective assets.
