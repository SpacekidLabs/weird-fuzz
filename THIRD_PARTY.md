# Third-party material

| What | Where | License |
|---|---|---|
| Anton Regular, © 2020 The Anton Project Authors (github.com/googlefonts/AntonFont) | `assets/fonts/anton-regular.ttf`, built into the editor (the big words) | SIL Open Font License 1.1 |
| Oswald Regular, © 2016 The Oswald Project Authors | `assets/fonts/oswald-regular.ttf`, built into the editor (preset names) | SIL Open Font License 1.1 |
| Space Mono 400 (latin subset), by Colophon Foundry (the SpaceKidLabs wordmark) | `assets/fonts/space-mono-latin-400-normal.ttf`, built into the editor | SIL Open Font License 1.1 |
| JetBrains Mono 500, © 2020 The JetBrains Mono Project Authors | `assets/fonts/jetbrains-mono-latin-500-normal.ttf`, built into the editor | SIL Open Font License 1.1 |
| Engines from other SpaceKidLabs plugins: WOUND (`src/wound.rs`), ODD DIODE (`src/od/`), BITCRUSH (`src/crush/`) | copied into this repo | own code |
| ab_glyph | Cargo dependency (already in egui), draws the Words window's letters | Apache-2.0 |
| nih-plug, nih_plug_egui | Cargo dependency; patched copy in `vendor/nih_plug_egui` | ISC |
| egui-baseview | patched copy in `vendor/egui-baseview` | MIT |
| baseview | patched copy in `vendor/baseview` | MIT or Apache-2.0 |
| the AU (macOS): clap-wrapper crate 0.3.1, which compiles free-audio clap-wrapper, the CLAP headers, Apple's AudioUnitSDK and ghc::filesystem; patched copy in `vendor/clap-wrapper` | Cargo dependency, built into the library | clap-wrapper, CLAP, ghc::filesystem: MIT; AudioUnitSDK: Apache-2.0 |

The OFL text: https://openfontlicense.org/open-font-license-official-text/
