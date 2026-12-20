# Contributing

Open a pull request from a branch. Contributors must never merge their own pull requests. Ask another collaborator to review and merge. The repository owner may bypass these rules.

Run `cargo fmt --all -- --check`, `cargo test --locked` and `cargo clippy --locked --all-targets` on Windows before submitting changes.

Only repository collaborators should push to main. Prefer reviewed pull requests for normal changes.

## Releases

Update the package version in Cargo.toml and Cargo.lock, then tag the reviewed commit as `vX.Y.Z`. The release workflow builds and publishes the Windows installer.
