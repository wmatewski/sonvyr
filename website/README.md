# Sonvyr website

React + Vite landing page for Sonvyr. Run `npm ci` and `npm run dev` from this directory. Use `npm run build` to generate the static site in `dist/`.

The GitHub Pages workflow builds and deploys changes under `website/` pushed to `main`. Enable **Settings → Pages → Build and deployment → GitHub Actions** for the repository. The Windows CI workflow ignores website-only changes.

The download button uses GitHub's latest release URL for `Sonvyr-Setup.exe`. The version label is fetched from the public GitHub API and falls back gracefully if the API is unavailable.
