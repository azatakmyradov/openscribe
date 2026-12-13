# Release checklist

## Prepare

- [ ] Choose a higher `MAJOR.MINOR.PATCH` version (MSI limits are 255.255.65535).
      Set the workspace version in `Cargo.toml` and the version in `extension/manifest.json`.
      Run `cargo metadata --format-version 1 > /dev/null` and include any workspace version changes in `Cargo.lock`.
- [ ] Open a PR. Changes to either version file, the release workflow or `packaging/` run the Release workflow
      without publishing. Check CI and download the Release artifacts from the Actions run.
- [ ] On an Apple Silicon Mac, mount `openscribe-macos-arm64.dmg`, drag OpenScribe to Applications,
      then launch it. If macOS blocks an unverified developer, first confirm the download came from the
      expected GitHub run or release. Follow [Apple’s Open Anyway instructions](https://support.apple.com/en-us/102445)
      in System Settings → Privacy & Security. Grant Accessibility and Screen Recording access.
- [ ] On Windows x64, run `openscribe-windows-x64.msi` and approve the elevation prompt. Launch OpenScribe from Start.
      If a previous MSI exists, also install that version first on a clean system and upgrade it.
      Before upgrading or uninstalling, choose **Quit OpenScribe** from the tray. Closing the window can leave it running.
- [ ] On both platforms, record a short workflow, save it and reopen it after restarting.
      Check that upgrades preserve existing guides and can still capture clicks and screenshots.
      If macOS loses access after replacing the app, quit OpenScribe, remove its entries from Accessibility
      and Screen Recording, grant access to the new app and relaunch it.
- [ ] Unzip `openscribe-extension-<version>.zip`, [load it unpacked](../extension/README.md),
      pair it with the app and record a browser step.
- [ ] Test uninstall on Windows and removal on macOS.

The Mac app uses an ad hoc signature. There is no Developer ID signing, notarization or Windows
publisher signature. Expect OS trust warnings and disclose these limitations in the release notes.

## Publish

- [ ] Merge the reviewed changes and confirm CI passed for the intended commit on `main`.
      Fetch the remote and confirm the commit and version before tagging. For example, in Bash:

  ```bash
  git fetch origin --tags
  git log -1 origin/main
  git show origin/main:Cargo.toml | grep '^version ='
  ```

- [ ] Set the actual version below. Pushing this tag **publishes immediately** once the builds pass.
      The workflow checks the tag against both version files.

  ```bash
  version=0.1.0
  git tag -a "v$version" origin/main -m "OpenScribe $version" &&
    git push origin "refs/tags/v$version"
  ```

- [ ] Watch **Actions → Release**. Check the generated GitHub Release notes, add the trust warning, Apple’s Open Anyway link
      and the macOS permission recovery steps,
      and verify that the DMG, MSI and extension ZIP download and match the tested version.
      Chrome Web Store submission is separate. Use the [store listing](chrome-web-store.md) and the released ZIP.
- [ ] If a job fails transiently, confirm no release was published before rerunning it.
      For a code or packaging fix, repeat the checklist with a higher version. Never move a published tag.
