# Create addons ranked 51–100: research probe

Probe run on 2026-12-10 against Modrinth: download counts, licence IDs, declared dependencies, and each project's page text (for porting wording). Ranks 1–50 are in the [main README](../README.md) and are not repeated here. This file is the next 50, so the README's list continues at #51. It is not linked from the README.

## Result

- **50 addons**, ranked 51–100 by Modrinth downloads, using the README's filter (see [Method](#method)).
- **Porting is permitted for 47.** 36 have an open licence (MIT, LGPL, GPL, AGPL, CC0), so the port keeps that licence. 11 are All Rights Reserved with no grant, so they fall under the Asset Policy: behaviour only, with the `[[jar]]` reference and no upstream material.
- **Blocked for 3:** #65 and #92 need written approval from their authors first (Lambda License), and #67 is ruled out by its author's clause against using its contents in other projects.
- Two of the 47 need a check before they start: #84 Petrol's Parts (the author says port requests will be ignored) and #87 Create Cafe (GPL-2.0-only, so its port keeps GPL-2.0).

## Ranks 51–100

Licence is Modrinth's licence ID. *Porting prohibited?* says whether the licence or the author's text rules out a port. *Needs* lists required mods other than Create. *Newest file* is the newest Modrinth file's Minecraft version and loader, which matters for stale projects.

| Rank | Addon (Modrinth slug) | Downloads | Licence | Porting prohibited? | Needs | Newest file | Notes |
|---:|---|---:|---|---|---|---|---|
| 51 | Create: Compatible Storage (`create-compatible-storage`) | 1,200,394 | GPL-3.0-or-later | No | None declared | 1.21.1 neoforge | Lets contraptions use modded chests and barrels through tags. Works without the mods it supports. |
| 52 | Create: Ballast (`create-ballast`) | 1,103,018 | ARR (no grant) | No licence grant; behaviour only | None declared | 1.21.1 neoforge | Layerable mass block. Its textures came from unused-textures and are not ours to copy. |
| 53 | Create: Bitterballen (`create-bitterballen`) | 1,096,039 | MIT | No | None declared | 1.21.1 neoforge | Dutch snack foods. |
| 54 | Create: Vibrant Vaults (`create-vibrant-vaults`) | 1,052,808 | MIT | No | None declared | 1.20.1 fabric | More item vaults. Newest file is Fabric only. |
| 55 | Create: Components and Additions (`create-ca`) | 1,047,273 | LGPL-3.0-or-later | No; port keeps LGPL | None declared | 1.21.1 neoforge | Brass Gearbox with blockable sides. |
| 56 | Create Sifting (`create-sifting`) | 1,035,206 | LGPL-3.0-only | No; port keeps LGPL | Mechanical's Lib (library) | 1.21.1 neoforge | Sifter block. |
| 57 | Create: High Pressure (`create-high-pressure`) | 1,004,197 | MIT | No | None declared | 1.19.2 forge | Self-sustaining diamond factory. Newest file is stale (1.19.2). |
| 58 | Create: Shuffle Filter (`create-shuffle-filter`) | 1,003,071 | MIT | No | None declared | 1.21.1 neoforge | Random block placement for deployers on contraptions. |
| 59 | Create: Storage [Neo/Forge] (`create-storage-neo-forge`) | 990,659 | GPL-3.0-or-later | No | None declared | 1.21.1 neoforge | Storage boxes and backpacks. |
| 60 | Create: Trimmed (`create-trimmed`) | 989,668 | MIT | No | None declared | 1.21.1 fabric/forge/neoforge/quilt | Create's materials as armour trim materials. |
| 61 | Create: Cardboarded Conveynience (`create-cardboarded-conveynience`) | 981,136 | MIT | No | None declared | 1.21.1 neoforge | Players disguise themselves as packages on chain conveyors. |
| 62 | Create: Ender Transmission (`create-ender-transmission`) | 961,551 | ARR (no grant) | No licence grant; behaviour only | None declared | 1.21.1 neoforge | Undimensional machines. The page has no permissions text. |
| 63 | Create Mechanical Extruder (`create-mechanical-extruder`) | 955,298 | LGPL-3.0-only | No; port keeps LGPL | Mechanical's Lib (library) | 1.21.1 neoforge | Makes blocks and items from adjacent blocks and fluids. |
| 64 | Create Mechanical Spawner (`create-mechanical-spawner`) | 955,196 | LGPL-3.0-only | No; port keeps LGPL | Mechanical's Lib (library) | 1.21.1 neoforge | Rotation-powered mob spawner, meant for modpacks. |
| 65 | Create More: Parallel Pipes (`create-more-parallel-pipes`) | 936,240 | Lambda License | **Yes, until written approval** | None declared | 1.20.1 forge | Pipes that don't auto-connect, like encased pipes. Lambda License: a port would have to stay under Lambda (not GPL-3), and binaries need the authors' written approval. Kept in the ranking, not ported. |
| 66 | Create Cobblestone (`create-cobblestone`) | 897,748 | CC0-1.0 | No (CC0) | Architectury (library) | 1.21.1 neoforge | Stress-driven cobblestone generator that stops frames being eaten. |
| 67 | Create Compressed (`create-compressed`) | 886,796 | ARR (no grant) | **Yes**: author bars use of its contents in other projects | None declared | 1.21.1 neoforge | Full blocks for raw materials. The Permissions section forbids reuploads and any use of "contents ... in other projects". Not ported. |
| 68 | Create: Garnished (`create-garnished`) | 869,216 | MIT | No | None on Forge/NeoForge (Fabric build needs Create Fabric) | 1.20.1 forge/neoforge | Nut food items. |
| 69 | Create: Molten Vents (`create-molten-vents`) | 852,611 | MIT | No | None declared | 1.21.8 neoforge | Renewable source of orestones. |
| 70 | Create Big Cannons: Advanced Technologies (`create-big-cannons-advanced-technologies`) | 820,873 | MIT | No | Create Big Cannons (ported, #4) | 1.21.1 neoforge | New cannons and mechanics. |
| 71 | Create: Easy Structures (`create-easy-structures`) | 769,831 | ARR (no grant) | No licence grant; behaviour only | None declared | 1.21.1 neoforge | Structures that contain Create blocks. No permissions text. |
| 72 | Create Confectionery (`create-confectionery`) | 755,082 | MIT | No | None declared | 1.20.1 fabric | Food made with Create machines (chocolate factory). Newest file is Fabric only. |
| 73 | CBC: Compact Mount (`cbc-compact-mount`) | 718,777 | MIT | No | None declared | 1.21.1 neoforge | Big Cannons' Compact Mount as one item. |
| 74 | Create: Sound of Steam (`create-sound-of-steam`) | 714,195 | MIT | No | None declared | 1.21.1 neoforge | Pipe organs. The sound files are upstream's and are not copied. |
| 75 | Create: Mobile Packages (`create-mobile-packages`) | 696,022 | MIT | No | None declared | 1.21.1 neoforge | Makes Create packages mobile. |
| 76 | Create: Curios Jetpack & Backtank (`create-curios-jetpack`) | 660,372 | ARR (no grant) | No licence grant; behaviour only | Curios (library) | 1.21.1 neoforge | Create jetpack and backtanks in Curios slots. The page allows use in modpacks, which is not a porting grant. |
| 77 | Create: Aquatic Ambitions (`create-aquatic-ambitions`) | 657,935 | MIT | No | None declared | 1.21.1 neoforge | Bulk processing for prismarine, coral and copper. |
| 78 | Create: Molten Metals (`create-molten-metals`) | 650,723 | LGPL-3.0-only | No; port keeps LGPL | Moonlight (library) | 1.20.1 forge | Melting, casting and metallurgy. Newest file is 1.20.1 Forge. |
| 79 | Create: Extra Gauges (`extra-gauges`) | 643,592 | MIT | No | Deployer API (Create library addon) | 1.21.1 neoforge | Logic, maths and text gauges for factory panels. |
| 80 | Create: Vintage Improvements (`create-vintage-improvements`) | 619,251 | MIT | No | None declared | 1.18.2 forge | Machines and compats. Newest file is stale (1.18.2). |
| 81 | Create Train Parts (`create-train-parts`) | 611,185 | MIT | No | None declared | 1.20.1 forge | Decorative blocks that work as train parts. |
| 82 | Create Factory Logistics (`create_factory_logistics`) | 604,191 | ARR (no grant) | No licence grant; behaviour only | None declared | 1.21.1 neoforge | Logistics jars, for packages. |
| 83 | Create: Rainbow Compound (`rainbowcompound`) | 589,432 | ARR (no grant) | No licence grant; behaviour only | Curios, Caelus (libraries) | 1.21.9 neoforge | Chromatic recipe and an advanced compound. |
| 84 | Petrol's Parts (`petrols-parts`) | 542,574 | ARR (no grant) | No licence grant; behaviour only. **Author says port requests will be ignored** | Petrolpark's Library (library) | 1.21.1 neoforge | Kinetic components for Create. Ask the author before starting. |
| 85 | Create: Integrated Farming (`create-integrated-farming`) | 530,187 | LGPL-3.0-only | No; port keeps LGPL | Create: Dragons Plus (ported, #15) | 1.21.1 neoforge | Farming automation for Create. |
| 86 | Create: Enchantable Machinery (`create-enchantable-machinery`) | 526,080 | MIT | No | Kotlin for Forge (library) | 1.20.1 forge | Applies vanilla enchantments to Create blocks. |
| 87 | Create Cafe (`create-cafe`) | 472,157 | GPL-2.0-only | No; port keeps GPL-2.0-only | None declared | 1.21.1 neoforge | Drinks made with Create machines. GPL-2.0-only, so the port cannot take this repo's GPL-3 licence. |
| 88 | Create: Armory (`create-armory`) | 463,999 | ARR (no grant) | No licence grant; behaviour only | GeckoLib (library) | 1.20.1 forge | Guns. |
| 89 | Create: Rustic Structures (`create-rustic-structures`) | 456,577 | ARR (no grant) | No licence grant; behaviour only | None declared | 1.21.1 neoforge | Structures that contain Create blocks. Modpacks allowed; no porting grant. |
| 90 | Create: Copies & Cats (`create-copies-cats`) | 450,322 | ARR (no grant) | No licence grant; behaviour only | None declared | 1.19.2 forge | More copycats. Newest file is stale (1.19.2). No declared Copycats+ dependency. |
| 91 | Create: Harmonics (`create-harmonics`) | 421,294 | MIT | No | Kotlin for Forge (library) | 1.20.1 forge | Audio reproduction blocks. |
| 92 | Create More: Package Couriers (`create-more-package-couriers`) | 413,518 | Lambda License | **Yes, until written approval** | None declared | 1.21.1 neoforge | Cardboard plane for package logistics. Same Lambda License as #65. |
| 93 | Create: Gears n' Kinetics (`gears-n-kinetics`) | 403,411 | ARR (no grant) | No licence grant; behaviour only | None declared | 1.21.1 neoforge | Custom cogs, gears and kinetics. No permissions text. |
| 94 | Create: Additional Logistics (`create-additional-logistics`) | 400,167 | MIT | No | None declared | 1.21.1 neoforge | Logistics blocks and behaviour tweaks. |
| 95 | Liquid Burner (`liquid-burner`) | 391,646 | LGPL-3.0-only | No; port keeps LGPL | None declared | 1.20.2 fabric | Blaze burners accept liquids. Newest file is Fabric only. |
| 96 | Create: Gunsmithing (`cgs`) | 371,327 | GPL-2.0-or-later | No; port may be GPL-3.0-or-later | NTGL (library) | 1.21.1 neoforge | Steampunk guns. |
| 97 | Create: Dynamic Village (`dynamic-village`) | 358,020 | GPL-3.0-only | No; port keeps GPL-3.0-only | None declared | 1.21.1 neoforge | Villagers and structures for Create worlds. |
| 98 | Create Train Utilities (Create Train Doors) (`create-trainutilities`) | 355,989 | AGPL-3.0-only | No; port keeps AGPL-3.0 | Architectury, DragonLib (libraries) | 1.21.1 neoforge | Sliding train doors and platforms. AGPL-3.0-only, so the port keeps AGPL. |
| 99 | Create Horse Power (`create-horse-power`) | 354,474 | MIT | No | JEI (library) | 1.20.1 forge | Animals power Create contraptions. |
| 100 | Create Optical (`create-optical`) | 351,072 | MIT | No | None declared | 26.1.2 neoforge | Rotational energy carried a new way. |

**Just outside the cut:** #101 Create: Metallurgy (`create-metallurgy`, 342,897, MIT, no declared dependencies).

## Not ported (3)

- **#65 Create: More Parallel Pipes** and **#92 Create More: Package Couriers** (`create-more-parallel-pipes`, `create-more-package-couriers`). Both use the Lambda License. It permits modifying the source, but a port would have to stay under the Lambda License, not this repo's GPL-3 licence. Sharing binaries needs the authors' written approval. The licence treats silence for 60 days after a good-faith request as agreement, so a request can go out now, but the port waits until one of those applies.
- **#67 Create: Compressed** (`create-compressed`). All Rights Reserved, and its Permissions section says: "You are not allowed to ... use any contents of this mod (textures, models, recipes, tags, etc) in other projects." Read literally, a port is a use of its contents in another project, so it is ruled out unless the author says otherwise.

## Excluded above the cut

Create-related projects with more downloads than #100 (342,897) that the filter removes, each with its reason. Non-Create projects in the search results are not listed.

| Reason | Addons (Modrinth downloads) |
|---|---|
| Strictly depends on Simulated / Sable (Create Aeronautics family) | Create Aeronautics (`create-aeronautics`, 10,009,398); Create Propulsion: Simulated (`create-propulsion-simulated`, 1,190,175); Copycats+ aeronautics weight (`copycats-plus-aeronautics-weight`, 992,526); Create: Aeroworks (`create-aeroworks`, 873,321); Create Aeronautics: Encased Fluid Pipes (`create-aeronautics-encased-fluid-pipes`, 688,002); Create Deep Seas [BETA] (`create-deep-seas`, 680,129); Create: FlyHigher-直上九霄 (`flyhigher`, 636,089); Create Simulated Additions (`create-simulated-additions`, 611,247); Create Aeronautics: Transmission & Linkage (`create-aeronautics-transmission-linkage`, 541,217); Create: Coasters Simulated (`create-coasters-simulated`, 518,710); Create Aeronautics: Toolgun (`create-aeronautics-toolgun`, 500,274); Separate Sable Render Distance (Create Aeronautics Addon) (`ssrd`, 498,791); Create Aeronautics: Compatibility (`create-aeronautics-compatability`, 398,954); Jade Sable Compat (`jade-sable-compat`, 394,005); Climbable Ropes for Create Aeronautics (`create-aeronautics-climbable-rope`, 383,197); Create: The Air War (`create-the-air-war`, 377,988) |
| Strictly depends on Farmer's Delight | Create Slice & Dice (`slice-and-dice`, 8,211,920); Create: Central Kitchen (`create-central-kitchen`, 5,852,799); Delightful Creators (`delightful-creators`, 1,414,027); Create: Some Assembly Required (`some-assembly-required`, 567,412); Create Ratatouille (`create-ratatouille`, 475,821) |
| Strictly depends on another unported mod | Rechiseled: Create (`rechiseled-create`, 3,069,275); Create Contraption Terminals (`create-contraption-terminals`, 2,815,777); Clockwork (`create-clockwork`, 2,236,857); KubeJS Create (`kubejs-create`, 2,180,912); Create Questing (`create-questing`, 1,608,450); Ponder for KubeJS (`ponder-kjs`, 1,607,259); Create Ultimine (`create-ultimine`, 1,602,346); Create: Interactive (`interactive`, 1,103,026); CTOV - Create: Structures (`ctov-create-structures`, 919,598); MaidUseHandCrank (`maidusehandcrank`, 917,491); CC:C Bridge (`cccbridge`, 812,188); Carry On + Create Aeronautics Compat (`carryon-aeronautics-compat`, 776,721); Create: Estrogen (`create-estrogen`, 701,685); Create Man of Many Planes (`create-man-of-many-planes`, 624,535); EMI: Create Schematics (`emi-create-schematics`, 523,063); [TACZ] Create: Precise Manufacturing (`precise-manufacturing`, 493,380) |
| Compatibility layer for a third-party mod (no content of its own) | (Legacy) Create Support for Open Parties and Claims (`opac-fabric-create-support`, 1,357,397); Sophisticated Backpacks Create Integration (`sophisticated-backpacks-create-integration`, 1,110,851); Sophisticated Storage Create Integration (`sophisticated-storage-create-integration`, 857,356); Create: Sophisticated Backpacks Compat (`create-sophisticated-backpacks-compat`, 555,651); Create: Applied Kinetics (`create-applied-kinetics`, 526,059); Create: Wizardry (`create-wizardry`, 485,025); Every Compat (Stone Zone) (`stone-zone`, 350,559); Create: Addon Compatibility (`createaddoncompatibility`, 343,781) |
| Duplicate, deprecated or Fabric port of an addon or Create itself | Create (`create`, 28,869,229) (Create itself); Create Fabric (`create-fabric`, 11,068,369); Steam 'n' Rails Neoforge (`create-steam-n-rails-1.21.1`, 2,826,413); [DEPRECATED]Create Enchantment Industry - Fabric Legacy (`create-enchantment-industry-fabric-legacy`, 2,513,472); Create Fabric Sodium Fix (`create-fabric-sodium-fix`, 1,362,160); Create: Power Loader (Fabric) (`create-power-loader-fabric`, 1,153,632); Create: Diesel Generators [Fabric] (`create-diesel-generators-fabric`, 1,102,949); Create Fly (`create-fly`, 693,330) |
| Performance patch or client-only tool, no Create content | CreateBetterFps (`createbetterfps`, 2,792,610); Create: Big Contraptions (`big-contraptions`, 1,012,177); Create: Threaded Trains (`create-threaded-trains`, 994,748); Create: LazyTick (`createlazytick`, 958,745); Create Smart Bounds (`create-smart-bounds`, 937,855); Create: FastSchematicCannon (`create-fast-schematic-cannon`, 784,062); Create: Dynamic Lights (`create-dynamic-lights`, 765,395); Create: Cyber Goggles (`create-cyber-goggles`, 518,897); Create Track Map (`create-track-map`, 453,945); Create: SchematicChecker (`createschematicchecker`, 447,599); Create: EntityControl (`create-entity-control`, 396,847); Create: Train Perspective (`create-train-perspective`, 381,951) |


## Method

- **Pool.** Modrinth search for `create`, `create addon`, `create addition`, `create mod` and `kinetic`, each with the top 1,000 results by downloads (1,964 unique projects), plus projects from 200k–400k downloads whose name, description or dependencies mention Create. Downloads are Modrinth's counts on 2026-12-10.
- **Is it a Create addon?** Title, description and page text, with the declared dependency on Create (`LNytGWDc`) as one signal. Modrinth's dependency lists are incomplete: Create: Deco declares none, so the page text decided several cases.
- **Filter.** The README's rule: drop non-Create projects, loader duplicates and forks, shader or performance patches, and addons that cannot work without an unported third-party mod (Simulated, Valkyrien Skies 2, KubeJS, Rechiseled, Tom's Simple Storage, Farmer's Delight and the rest). Libraries (Architectury, Curios, GeckoLib, Mechanical's Lib, Kotlin for Forge, JEI, Deployer API) are not strict dependencies, as with Bits 'n' Bobs (#26), which needs Azimuth API. Three judgement calls go beyond the README's list: performance patches, client-only tools and compatibility-only layers are excluded, since they carry no content to port.
- **Licence.** Modrinth's licence ID, then each project page checked for porting, derivative, redistribution and permission wording. The two Lambda projects' full licence was read from the author's gist. Open licences were checked for compatibility with this repo's Licence section. This is research, not legal advice.
- **Ranking.** Modrinth downloads, descending, the same basis as the README.

## Decisions for you

1. **Ranks 51–53 sit above the README's #50 (1.09M).** Create: Compatible Storage (1.20M), Create: Ballast (1.10M) and Create: Bitterballen (1.10M) have more downloads than #50. The README excluded some addons I could not reconstruct, so these three are ranked on this probe's rule, not the README's. Compatible Storage in particular works without its listed mods. If the README's exclusion was deliberate, drop these and the list shifts.
2. **Judgement calls on what counts as an addon.** Performance patches, client-only tools and compatibility layers are excluded. Adding Create: Dynamic Lights (765k, client-only) would push Create: Optical (#100) out to #101.
3. **Blocked licences keep their rank,** as #28, #29 and #32 do in the README. They are not ported.
4. **Stale newest files.** Vintage Improvements (1.18.2), High Pressure (1.19.2), Copies & Cats (1.19.2) and Armory/Garnished/Molten Metals/Enchantable Machinery (1.20.1) are older than current Create. Vibrant Vaults, Liquid Burner and Confectionery are Fabric-only. A port should follow the Create version it targets, and these may need a second look.
5. **Coverage limit.** The pool came from searches on create, kinetic and related words. An addon that names neither in its title, description or dependencies would be missed. A broader search would be a separate pass.
6. **Counts are a snapshot** from 2026-12-10 and will drift.

Not committed; `docs/` already has uncommitted changes from other work, and this file is new.
