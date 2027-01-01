# Embedded fonts

FreeOrBit embeds the unmodified variable fonts from Google Fonts. The local
filenames omit the axis suffixes. Each family has a matching SIL Open Font
License in this directory, also accessible in Help → About → Font licenses.

| Local file | Source | SHA-256 |
| --- | --- | --- |
| Inter.ttf | [Google Fonts](https://github.com/google/fonts/blob/main/ofl/inter/Inter%5Bopsz,wght%5D.ttf) | `29160a80ff49ddcab2c97711247e08b1fab27a484a329ce8b813d820dc559031` |
| JetBrainsMono.ttf | [Google Fonts](https://github.com/google/fonts/blob/main/ofl/jetbrainsmono/JetBrainsMono%5Bwght%5D.ttf) | `48715a42ec242c21e9f02692891e147d022299a52e48d5e413e1a942193ffeda` |
| NotoSansSC.ttf | [Google Fonts](https://github.com/google/fonts/blob/main/ofl/notosanssc/NotoSansSC%5Bwght%5D.ttf) | `a3041811a78c361b1de50f953c805e0244951c21c5bd412f7232ef0d899af0da` |

Set weight and line alignment in `src/ui/theme.rs`. Keep the Chinese face
after the primary face in both font families so paths containing Chinese
characters preserve the width of their ASCII offsets. When updating fonts,
check both the license and the checksum, then run the bilingual table and
Hex layout tests in `cargo test -p freeorbit ui::`.
