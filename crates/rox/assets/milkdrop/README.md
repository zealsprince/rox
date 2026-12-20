# Shipped Milkdrop presets

Each `.milk` file here ships in the app. At start rox copies them into the
`rox` folder under the user's own presets folder, where the preset browser,
the rotation and favourites treat them like any other preset.

That folder is the user's. A preset is written once. After that rox replaces
or removes only a copy that still matches what it wrote, so an edited or
deleted preset stays that way. `milkdrop/shipped.json` in the data folder
records what was written.

To add one: put the `.milk` file here and rebuild. A preset has to run on
projectM's built-in textures, since no texture files ship with these.

## Where these come from

Each one is a community preset with a small edit. The file keeps the name its
authors gave it, with ` - rox edit` added, so the credit stays where Milkdrop
presets have always carried it. `003` comes from projectM's
presets-cream-of-the-crop. The rest come from the MilkDrop 135k+ Presets
MegaPack 2026. None is a ShaderToy conversion.

Every file has LF line endings. Four declared a `worms` texture they never
sampled, and that declaration is gone.

| Preset | Edit |
| --- | --- |
| Serge + martin - crystal palace007c - NoWavesNoShapes | Highlights are scaled by their brightest channel, so a full-frame flash stays violet where it used to clip to white |
| MilkDrop2077.1615 | The spiral of dark shapes at the centre is off, and a warm halo from the second blur level sits around the sparks |
| Stahlregen & fiShbRaiN + flexi + Geiss + shifter - Stonecraft (dark tides mix)_2 - adm cork (v.) evil (v.) (not a verb list) | Brightness follows the bass, from 0.88 to 1.10 |
| flexi - gone wrong [visitation 34] | The background tint is cooler: (0.34, 0.5, 0.82) for (0.4, 0.5, 0.7) |
| $$$ Preset Pack Collection Mashup 73 | Gamma 2.4 for 1.84 |
| 470 | The second blur level is added as bloom at 0.7 |
| Bmelgren - Penultimate Neural Slipstream 2 | Decay 0.965 for 0.95 |
| Eo.S. + Phat - chasers 09 sentinel - couldn't not | Noise gain 3.4 for 3 |
| Flexi - alien fish pond [night mix] | Brightness is inverted over a hue field, so the fish carry the colour and the pond is dark. Glow gain 2.1 for 2.5 |
| GLAM MIX -  Badtriplands 9005 | The lava ramp is (t, t^2.2, t^4) for (t, t^2, t^5) |
| GLAM MIX -  Cog Automaton | Brightness follows the bass, from 0.92 to 1.08 |
| MilkDrop2077.16825 | The star falloff power is 1.6 for 2 |
| suksma - n19 - othello | Gain 1.3, plus a quarter of the first blur level |
| 003 | A quarter of the blurred frame sits under the edge glow |
| Stahlregen & Flexi + Geiss - Liquidity (Dynamic Swirls) - mess nz | Hue power 3.4 for 4 |
| BDRV Eo.S. + Phat - sentinel linearity BDRV et  AL  rmx | Gamma 1.55 for 1.28 |
| Geiss - Game of Life 3 | Small clumps of live cells are seeded a few times a second, more often on bass, so the grid never sits empty |
| MilkDrop2077.22149 | The core colour is (1.0, 2.15, 2.9) for (1.2, 2.3, 2.8) |
