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

3. Commit both files.

   ```powershell
   git add rust/Cargo.toml rust/Cargo.lock
   git commit -m "chore: set version X.Y.Z"
   ```

4. Push the commit.

   ```powershell
   git push
   ```

5. Tag it.

   ```powershell
   git tag vX.Y.Z
   ```

6. Push the tag. This starts the release in [`.github/workflows/release.yml`](workflows/release.yml).

   ```powershell
   git push origin vX.Y.Z
   ```

7. Check the result.

   ```powershell
   gh run watch
   gh release view vX.Y.Z
   ```

## Notes

- `rust/Cargo.lock` must be in the version commit, because CI runs `cargo test` and `cargo build` with `--locked`.
- Commit any other change meant for this release before you create the tag.
- `gh workflow run release` on a branch (the default branch unless you pass `--ref`) only tests, builds and uploads the artifact; it publishes nothing. With `--ref` set to a `v*` tag, it does publish.
- If CI fails after you pushed the tag, do not move the tag. Fix the problem, then release a new version.
