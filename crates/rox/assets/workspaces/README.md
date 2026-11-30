# Shipped workspaces

Each `.json` file here is a workspace that ships in the app: the `workspace.json` from inside a `.roxw`, holding layout presets, the palette and the appearance. Its file name, without `.json`, names it when the bundle has no name of its own. Files that don't parse, or come from a newer bundle format, are skipped.

A bundle whose asset table lists files reads them from a folder named like it: `Critters.json` reads `Critters/assets/`. Each file has to match the size and SHA-256 in its table entry, or applying the look fails.

To add one:

1. Set it up in the app and export it from Settings > Workspace.
2. Unpack the `.roxw`. Put its `workspace.json` here as `<Name>.json`, and its `assets/` folder beside it as `<Name>/assets/`.
3. Add `<Name>_Dark.png` and `<Name>_Light.png` for the welcome window's tiles, which pick the one matching the live theme. A plain `<Name>.png` covers a missing side, and without any the tile shows a placeholder.
4. Rebuild.
