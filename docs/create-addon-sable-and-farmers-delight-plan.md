# Planned Create addons: Sable and Farmer's Delight

Research and planning only, written 2026-12-10. No port is started and no fork is made. These addons were earlier
left out as "strictly dependent on an unported mod". They are now planned, not excluded.

> **Update 2026-12-15:** the Farmer's Delight gate passed. The port is at Refabricated 3.6.31 (`3.6.31-sunrise.1`),
> re-pinned to the Create ports' SDK `814d486`, and vendored in this repo as
> [`farmersdelight-sunrise/`](../farmersdelight-sunrise/). The five addons in the table below are ported (Partial):
> Create: Slice & Dice, Create: Central Kitchen, Delightful Creators, Create: Some Assembly Required and
> Create: Ratatouille; see the [README](../README.md#farmers-delight-base-port-and-its-addons). The text below is
> kept as written on 2026-12-10; the fork trigger was not used.

## Intent

1. **Sable / Simulated addons: planned.** Popular Create addons that need Simulated or Sable will be ported once Sable
   can run on Sunrise. Sable has not been forked, so none of them can run yet.
2. **Farmer's Delight addons: proceed, gated.** Work starts only when the Farmer's Delight port is up to date and has
   parity with Java. If the port falls behind and its author has abandoned it, we fork it. Its licence is MIT, so a
   fork is permitted.

## Farmer's Delight port: where it stands

Repository `play-go/farmersdelight-sunrise` (MIT, not archived).

| Fact | Value | Source |
|---|---|---|
| Latest release | `3.6.30-sunrise.2`, 2026-11-22 | GitHub release |
| Last push | 2026-11-22, 18 days before this note | `pushedAt` |
| Java base | Refabricated **3.6.30** (ported) | README |
| Java latest | Refabricated **3.6.31**, published 2026-12-08, for 26.3 and 26.4 | Modrinth `farmers-delight-refabricated` |
| Sunrise build | Nightly `9425651` | README, RT-08 |
| Parity checks run | Layer 3 (fixtures, carry checks, unit tests), plus in-game checks per milestone | PROGRESS M10-01 |
| Parity check not run | Layer 4: a side-by-side comparison with Fabric 26.3 and the Java FD jar. Blocked: needs a user-supplied Fabric install | PROGRESS M10-01 |
| Open engine gaps | 24 `E-` gaps still open at RT-10, plus add-on gaps E-40, E-41, E-44, E-45 | PROGRESS RT-10 |
| Accepted deltas | About 50 `A-` entries. Six are player-visible and listed in the README | README, PROGRESS |
| Add-on base | Corn Delight is not released (blocked by E-45, sunrise-org/sunrise#4323). More Delight is released (`26.9.16-sunrise.2`) | PROGRESS RT-11 |

**Behind on the Java release.** The port is on 3.6.30. Java's 3.6.31 (2 days old) changes three things: translations
for Rusyn, Czech and Korean; a REI integration fix, which doesn't apply to Sunrise; and a crash when hovering over a
Skillet. The port needs the translations and must be checked for the Skillet crash.

**Not abandoned yet.** The author made at least 15 commits between 17 and 22 November and cut a release on 22 November. The port
has been quiet for 18 days and hasn't taken 3.6.31 two days after it shipped. That is behind, not abandoned.

**Parity is not yet verified against Java.** The port's own tests and in-game checks are good, but no side-by-side run
against the Java mod has happened. The "parity" the user asked about is therefore unproven, not disproven.

**Sunrise build mismatch.** The Create ports (46 of 50 directories) pin SDK `814d486a73389a36d02a4e5b1e04e43edd13a439`.
The FD port pins Nightly `9425651`. A Create addon that depends on the FD base has to build against both. Until one
build is chosen, they can't be used together. This needs to be settled before any FD-dependent Create addon starts.

## Gate for Farmer's Delight addon work

Proposed. Confirm or change before work starts.

- **G1, version:** the port is at 3.6.31. Either the author ships it or we do.
- **G2, parity:** the layer 4 run has happened for the mechanics the addons touch: feast, wild crop, cooking pot, cutting
  board, knives, and the cabinet/basket/pot containers. Until a Fabric 26.3 install is available, this stays open.
- **G3, add-on blockers:** E-45 (packaging) is resolved, or the add-on we need has a workaround. E-40, E-41 and E-44 are
  checked against the add-ons' needs.
- **G4, one Sunrise build:** the FD base and the Create ports build against the same Nightly.
- **Fork trigger (proposed):** if the author hasn't responded to a request to ship 3.6.31 within 14 days, or the
  repository has no commits for 30 days, fork it. The fork keeps MIT and the existing `NOTICE` and credits.

## Farmer's Delight addons (Create addons that need FD)

| Addon (Modrinth slug) | Downloads | Licence (code / assets) | Needs | What it does with FD |
|---|---:|---|---|---|
| Create: Slice & Dice (`slice-and-dice`) | 8,211,920 | MIT / All Rights Reserved | Create, kotlin-for-forge, FD | Automation for Farmer's Delight. Its licence text confirms the assets split. |
| Create: Central Kitchen (`create-central-kitchen`) | 5,852,799 | LGPL-3.0-or-later | Create, Create: Dragons Plus (ported, #15), FD and other food mods | Automates many food mods in Create. Most of its features are FD-specific. |
| Delightful Creators (`delightful-creators`) | 1,414,027 | CC0-1.0 | Create, FD | Automation between FD and Create. |
| Create: Some Assembly Required (`some-assembly-required`) | 567,412 | MIT | Create, FD | Sandwich design. |
| Create: Ratatouille (`create-ratatouille`) | 475,821 | All Rights Reserved (no grant) | Create, FD | Agricultural and food processing machines. Behaviour-only port under the Asset Policy. |

Suggested order: Slice & Dice, then Central Kitchen (its Dragons Plus dependency is already ported), then Delightful
Creators, Some Assembly Required and Ratatouille. None starts until the gate passes.

Not Create addons, so outside this plan unless you say otherwise: Cuisine Delight (1,797,673, LGPL-2.1, needs FD),
Delight Lib (855,106), Frights Delight (456,589), and the FD add-ons Corn Delight and More Delight.

## Sable / Simulated addons (planned, blocked on Sable)

Sable is the physics backend these addons need. It is not forked and it is not a Create addon, so it is not listed.
Nothing here can run until Sable does.

Licences below come from Modrinth, with the code and asset split checked on the source repo where one was linked.

| Addon (Modrinth slug) | Downloads | Licence | Needs | Notes |
|---|---:|---|---|---|
| Create: Aeronautics (`create-aeronautics`) | 10,009,398 | Code MIT; assets All Rights Reserved (Simulated Project licence) | Create, Sable | The core of the family. Its code licence allows a port. |
| Create Propulsion: Simulated (`create-propulsion-simulated`) | 1,190,175 | GPL-3.0 and CC-BY-NC-SA-4.0 | Create Aeronautics, Sable | Dual licence. Check how the CC-BY-NC-SA part applies to a port. |
| Copycats+ aeronautics weight (`copycats-plus-aeronautics-weight`) | 992,526 | MIT | Sable, Copycats+ (ported, #3) | Compat between Aeronautics and Copycats+. |
| Create: Aeroworks (`create-aeroworks`) | 873,321 | Custom (`LicenseRef-Create-Aeroworks-License`) | Create, Sable | Read the custom licence before planning. |
| Create Aeronautics: Encased Fluid Pipes (`create-aeronautics-encased-fluid-pipes`) | 688,002 | MIT | Create, Aeronautics | |
| Create Deep Seas (`create-deep-seas`) | 680,129 | All Rights Reserved | Aeronautics, Sable | Submarines and boats. |
| FlyHigher (`flyhigher`) | 636,089 | MIT | Aeronautics, Sable | Atmospheric pressure customisation. |
| Create Simulated Additions (`create-simulated-additions`) | 611,247 | All Rights Reserved | Create, Aeronautics | Engines and tweaks. |
| Create Aeronautics: Transmission & Linkage (`create-aeronautics-transmission-linkage`) | 541,217 | CC-BY-NC-4.0 | Aeronautics (by description) | Non-commercial licence. Check it against a GPL repo before porting. |
| Create: Coasters Simulated (`create-coasters-simulated`) | 518,710 | MIT | Simulated (by description) | Physics rollercoasters. |
| Create Aeronautics: Toolgun (`create-aeronautics-toolgun`) | 500,274 | CC-BY-NC-4.0 | Aeronautics (by description) | Same non-commercial question. |
| Climbable Ropes for Create Aeronautics (`create-aeronautics-climbable-rope`) | 383,197 | MIT | Create, Sable | |
| Create: The Air War (`create-the-air-war`) | 377,988 | MIT | Create Aeronautics, Sable (per its page) | |
| Create: Gadgets & Gizmos (`create-aeronautics-gadgets-and-gizmos`) | 301,499 | All Rights Reserved | Create Aeronautics | |
| Create: Tracks+ (`create-tracks-plus`) | 307,821 | MIT | Create, Aeronautics, Sable | A fork of Create: Tracks. |
| Physics Gantry (`create-aeronautics-physics-gantry`) | 262,571 | MIT | Create, Aeronautics, Sable | |
| Portable Engine Liquid Fuel (`create-aeronautics-portable-engine-liquid-fuel`) | 252,800 | MIT | Simulated (by description, not declared) | |
| Create Flight Control (`create-flight-control`) | 215,380 | All Rights Reserved | Geckolib, Create Aeronautics | |
| AeroEngine (`aeroengine`) | 269,085 | All Rights Reserved | Not declared; likely Aeronautics | Check before planning. |

**Left out of the Sable plan:**
- **Create Aeronautics: Compatibility** (398,954, MIT): compat for other mods, with no content of its own.
- **Jade Sable Compat**, **CC: Sable** and **SSRD**: compat or Sable-internal, not Create addons.
- **Aero Camera Sync** (`aero_cam_sync`, 295,481): CC-BY-ND-4.0. No derivatives, so a port is prohibited. A client camera mod in any case.

## Sequence and decisions

1. **Now (planning):** resolve the SDK mismatch, decide the fork trigger, and check the layer 4 setup. Do not start ports.
2. **FD addons, once the gate passes:** Slice & Dice first, then Central Kitchen.
3. **Sable addons, once Sable runs on Sunrise:** Create Aeronautics first, since most others depend on it.

Decisions for you:
- Is "Farmer's Delight addon" meant as the Create addons above, or also the FD add-ons that aren't Create (Cuisine Delight,
  Delight Lib, Frights Delight, Corn Delight, More Delight)?
- Should the fork trigger above (14 days, 30 days) be changed?
- Should someone open a request on `play-go/farmersdelight-sunrise` for 3.6.31? I can't send that for you.
- Should the probe doc's "Excluded" section be changed to point here? It is committed on `master`.

Not committed. This file is new in `docs/`, alongside the other uncommitted work from before.
