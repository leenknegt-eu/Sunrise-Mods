# `create::api`: kinetic parts and stress values as data

> Plan for a later PR, not written yet. Stacked on PR2. Names are sketches until the code exists.

PR2 needs Rust code for every addon part. Most addon parts are simple: a shaft through, or a half shaft with a fixed
impact or capacity. This PR lets an addon declare those in data, with no code. It is the counterpart of Create's
`BlockStressValues` and the stress values addons register in their configs.

**Ports:** content-light addons, and any port whose stress values are plain numbers.

## What

A data map on the block registry, `create:kinetic_parts`, which an addon fills in
`data/create/data_maps/block/kinetic_parts.json`:

```json
{
  "values": {
    "mymod:motor": {
      "shape": { "type": "half", "facing": "facing" },
      "impact": 0.0,
      "capacity": 8.0,
      "generated_rpm": { "from_data": "rpm", "default": 32 }
    }
  }
}
```

- `shape` is one of PR2's builders (`shaft`, `half`, `gearbox`, `with_cog`), naming the property to read its axis or
  facing from.
- `impact` and `capacity` are SU per RPM, as in `BlockStressValues`.
- `generated_rpm` is optional: a fixed number, or a key in the block entity's data.
- A part registered in code wins over one declared in data.

## How

- Create declares the data map at startup through the SDK's data maps (NeoForge's `RegisterDataMapTypesEvent`,
  `parts/data_maps.rs`), as it already ships `neoforge:oxidizables` entries for its copper (`glue/decor`). Each
  entry becomes a part function in `addon_parts`' registry when the data loads, and again on `/reload`.
- **A limit to solve first.** PR2 attaches Create's part to the addon's block entity type in `register`
  (`Registrar::block_entity_part`), which runs before any data loads. A data-only part therefore needs either one
  registration line from the addon (`kinetics::accept_data_parts(r, &kind)`), or the data map read at registration.
  The draft assumes the first.

## Cost

Only when data loads. In play, the same as PR2.

## Checks

- Unit tests: each JSON shape gives the part its builder would; a bad file is logged and skipped.
- In game: the kinetic-parts probe again, with its motor declared in data instead of code.

## Open questions

1. Is a data form worth having next to the code form, or should addons always call `register_part`?
2. Create's own stress values come from its config. Should a data value be overridable by the player's config, as
   upstream?
