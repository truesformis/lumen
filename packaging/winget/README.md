# WinGet package

Manifests for the community package `Truesformis.Lumen`, submitted to
[`microsoft/winget-pkgs`](https://github.com/microsoft/winget-pkgs) under
`manifests/t/Truesformis/Lumen/<version>/`.

The manifest files are in `manifests/`:

- `Truesformis.Lumen.yaml` — version manifest.
- `Truesformis.Lumen.installer.yaml` — NSIS (`nullsoft`) installer, x64, user scope, SHA-256 of the GitHub release asset.
- `Truesformis.Lumen.locale.en-US.yaml` — name, publisher, license and descriptions.

All three files use manifest schema 1.28.0.

## Updating for a new release

1. Change `PackageVersion` in all three files.
2. Update `InstallerUrl`, `InstallerSha256` (uppercase SHA-256 of `Lumen_<version>_x64-setup.exe`), `ReleaseDate` and `ReleaseNotesUrl`.
3. Validate with `winget validate --manifest packaging/winget/manifests`.
4. Copy the three files to `manifests/t/Truesformis/Lumen/<version>/` in a fork of `microsoft/winget-pkgs` and open a pull request (title: `Update: Truesformis.Lumen to <version>`).

After the package is merged, install it with:

```powershell
winget install --id Truesformis.Lumen -e
```
