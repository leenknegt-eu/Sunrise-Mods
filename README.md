# Sunrise Mods — Create Addon Ports

Native & content ports of the **25 most popular [Create](https://modrinth.com/mod/create) mod addons** for **[Sunrise](https://playsunrise.net)** (Minecraft: Java Edition 26.3 in Rust), built to be compatible with **[`create-sunrise`](https://github.com/OlaHulleberg/create-sunrise)** (`create` `6.0.11-0.1.0`, pinned to Sunrise SDK `ba1f24e4ad41246b558230aa665539dc768b1287`).

## Asset Policy

Original Java mod jars' textures, models, sounds, and localization files are **never copied into this repository**. Each port references its upstream jar via `[[jar]]` in `sunrise-mod.toml` (verified by SHA-512), so Sunrise loads the upstream jar's assets/data passively underneath the Sunrise port's declarations and native Rust code.

## Top 25 Create Addons (Ranked by Modrinth Popularity)

Filtered to addons that are compatible with `create-sunrise` (excluding non-Create mods, loader forks/duplicates, Java shader patches, and addons strictly dependent on unported third-party mods such as Farmer's Delight, Valkyrien Skies 2, Simulated physics, KubeJS, Rechiseled, or Tom's Simple Storage).

| Rank | Directory | Addon | Mod ID | Modrinth Downloads | Status |
|---:|---|---|---|---:|---|
| 1 | [`create-steam-n-rails/`](create-steam-n-rails/) | Create: Steam 'n' Rails | `railways` | 13.75M (+2.79M 1.21.1) | Ported |
| 2 | [`create-crafts-and-additions/`](create-crafts-and-additions/) | Create Crafts & Additions | `createaddition` | 11.70M | Ported |
| 3 | [`create-copycats-plus/`](create-copycats-plus/) | Create: Copycats+ | `copycats` | 11.46M | Ported |
| 4 | [`create-big-cannons/`](create-big-cannons/) | Create Big Cannons | `createbigcannons` | 8.42M | In Progress |
| 5 | [`create-deco/`](create-deco/) | Create Deco | `createdeco` | 8.23M | Planned |
| 6 | [`create-connected/`](create-connected/) | Create: Connected | `create_connected` | 7.70M | Planned |
| 7 | [`create-diesel-generators/`](create-diesel-generators/) | Create: Diesel Generators | `createdieselgenerators` | 6.54M | Planned |
| 8 | [`create-enchantment-industry/`](create-enchantment-industry/) | Create: Enchantment Industry | `create_enchantment_industry` | 6.49M | Planned |
| 9 | [`create-new-age/`](create-new-age/) | Create: New Age | `create_new_age` | 5.90M | Planned |
| 10 | [`create-bells-and-whistles/`](create-bells-and-whistles/) | Create: Bells & Whistles | `bellsandwhistles` | 5.27M | Planned |
| 11 | [`create-design-n-decor/`](create-design-n-decor/) | Create: Design n' Decor | `dndecor` | 5.08M | Planned |
| 12 | [`create-interiors/`](create-interiors/) | Create: Interiors | `interiors` | 5.05M | Planned |
| 13 | [`create-jetpack/`](create-jetpack/) | Create Jetpack | `create_jetpack` | 4.38M | Planned |
| 14 | [`create-structures/`](create-structures/) | Create: Structures | `create_structures` | 3.80M | Planned |
| 15 | [`create-dragons-plus/`](create-dragons-plus/) | Create: Dragons Plus | `create_dragons_plus` | 3.78M | Planned |
| 16 | [`create-dreams-and-desires/`](create-dreams-and-desires/) | Create: Dreams & Desires | `dndesires` | 3.77M | Planned |
| 17 | [`create-ore-excavation/`](create-ore-excavation/) | Create Ore Excavation | `createoreexcavation` | 3.73M | Planned |
| 18 | [`create-goggles/`](create-goggles/) | Create Goggles | `creategoggles` | 3.43M | Planned |
| 19 | [`create-framed/`](create-framed/) | Create: Framed | `createframed` | 2.96M | Planned |
| 20 | [`create-stuff-n-additions/`](create-stuff-n-additions/) | Create Stuff 'N Additions | `create_sa` | 2.87M | Planned |
| 21 | [`create-power-loader/`](create-power-loader/) | Create: Power Loader | `create_power_loader` | 2.81M | Planned |
| 22 | [`create-encased/`](create-encased/) | Create Encased | `createcasing` | 2.65M | Planned |
| 23 | [`create-oxidized/`](create-oxidized/) | Create: Oxidized | `create_oxidized` | 2.48M | Planned |
| 24 | [`create-utilities/`](create-utilities/) | Create Utilities | `createutilities` | 2.34M | Planned |
| 25 | [`create-railways-navigator/`](create-railways-navigator/) | Create Railways Navigator | `createrailwaysnavigator` | 2.33M | Planned |

## Checking & Building an Addon

Each ported addon can be verified with `cargo sunrise-mod`:

```sh
cd <addon-dir>
cargo sunrise-mod check --with /path/to/create-sunrise/create
cargo test
```
