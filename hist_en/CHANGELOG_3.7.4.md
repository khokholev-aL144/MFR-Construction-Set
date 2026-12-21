# MFR Construction Set 3.7.4 (21.12.2026)

Interior generator:
- A shield or other item in a leaning pose is checked after placement: if what it leaned on was removed by the check (floating or overlapping), the item is laid flat. Previously such a shield stayed standing in the air.
- A tipped-over stool, urn or bone with nothing to lean on is also laid level.
- Prayer stools stand on the floor and are lowered onto it instead of hanging on a wall.
- A sitting skeleton is moved back against the wall: contact is checked on the model itself above the waist, not on its bounding box.
