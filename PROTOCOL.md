# Protocol 47 (Minecraft 1.8.9) — Behavioral Spec

Status: `Researching` (Agent 25). Packet tables will be filled from that
report, confidence-marked field by field.

Non-negotiables: real Protocol 47 wire compatibility (connect to original
1.8.9 servers); VarInt framing; compression; login→play states; chunk,
entity, inventory, chat, movement sync. No custom protocol renamed as
compatibility. Golden byte-vector tests before any live claim.

Known 1.8.9 specifics to confirm in spec: KeepAlive carries an `int`
(not long), Slot = id/count/damage/NBT, chunk-data section bitmask +
sky-light presence by dimension, block-position packed long.
