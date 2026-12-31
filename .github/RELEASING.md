# Releasing by hand

How to publish a release without Gandalf. Replace `X.Y.Z` with the new version.

## Steps

1. Change `version` in `rust/Cargo.toml`.
2. Test, then build. The build also updates `rust/Cargo.lock`.

   ```powershell
   cd rust
   cargo test --release
   cargo build --release
   cd ..
   ```

3. Write the notes in [`CHANGELOG.md`](../CHANGELOG.md), above the previous version, under a heading of exactly this form:

   ```markdown
   ## X.Y.Z - YYYY-MM-DD
   ```

   Group the changes under `### Added`, `### Changed` and `### Fixed` (leave out empty groups), written for the people who use the program. `git log --oneline vPREVIOUS..HEAD` lists what went in. This section, up to the next `## ` heading, becomes the text of the GitHub release, so use full URLs for links in it.

4. Commit all three files.

   ```powershell
   git add CHANGELOG.md rust/Cargo.toml rust/Cargo.lock
   git commit -m "chore: set version X.Y.Z"
   ```

5. Push the commit.

   ```powershell
   git push
   ```

6. Tag it.

   ```powershell
   git tag vX.Y.Z
   ```

7. Push the tag. This starts the release in [`.github/workflows/release.yml`](workflows/release.yml).

   ```powershell
   git push origin vX.Y.Z
   ```

8. Check the result.

   ```powershell
   gh run watch
   gh release view vX.Y.Z
   ```

## Notes

- `rust/Cargo.lock` must be in the version commit, because CI runs `cargo test` and `cargo build` with `--locked`.
- Commit any other change meant for this release before you create the tag.
- CI stops before building if the tagged commit's `CHANGELOG.md` has no section for the version.
- `gh workflow run release` on a branch (the default branch unless you pass `--ref`) only tests, builds and uploads the artifact; it publishes nothing. With `--ref` set to a `v*` tag, it does publish.
- If CI fails after you pushed the tag, do not move the tag. Fix the problem, then release a new version.
