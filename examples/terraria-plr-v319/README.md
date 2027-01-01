# Terraria `.plr` v319 external template example

This is an optional acceptance example for the generic JSON template engine,
not a built-in Terraria parser or an application feature. It is not registered
in FreeOrBit's template library by default.

Use [`terraria-plr-v319.json`](terraria-plr-v319.json) with **Load JSON…** in
FreeOrBit's Structure panel, **only on decrypted player-save bytes**. The template follows the
user-provided `parse_plr.py` reader for version 319: little-endian values,
`relogic` at offset 4, file type 3, and a .NET 7-bit length-prefixed UTF-8
player name at offset 24. It does not run the Python script.

The original `.plr` file is AES-CBC encrypted. FreeOrBit's JSON template
engine does not decrypt a source, and the supplied Python script intentionally
keeps plaintext in memory instead of exporting it. Loading the encrypted file
directly will not produce a valid structure. Do not overwrite the original
save with decrypted bytes; keep any working plaintext copy private.

The template maps the v319 header, attributes, colors, fixed-size item and
Buff arrays, and the sequential tail: sentinel-terminated spawn points,
settings, research, mask-selected temporary items, creative powers, three
loadouts, pending refunds and one-time dialogues. It follows one-byte or
multi-byte name-length prefixes. Unknown creative-power IDs and malformed
counts stop parsing with a diagnostic instead of shifting later fields.
Repeated 9-byte and 10-byte item layouts, plus variable-length spawn and
research records, use the generic template engine's named `definitions`/`use`
mechanism; they are not game-specific parser code.

The declarative parser imposes explicit caps: 512 UTF-8 bytes for the player
name, spawn-world names and research keys; 1024 bytes for a dialogue; 128
spawn points; 2048 research entries; 64 creative powers; and 512 entries
each for refunds and dialogues. A valid save exceeding one of these caps
requires raising the template cap and, if necessary, the parser resource
limits. This template targets **v319 only**, not v194/v279/v320+.

The template has no extension matcher: an encrypted `.plr` must not be
automatically identified as plaintext. The `relogic` plus file-type magic
matcher is checked against decrypted bytes. Validation currently uses synthetic plaintext
fixtures with both empty and populated variable sections, derived from the
supplied parser; a real save was not provided. Accordingly, real-world
compatibility remains unverified.
