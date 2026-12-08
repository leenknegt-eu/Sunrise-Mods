# `create::api`: the order of the PRs

Drafted by an agent for the Sunrise-Mods addon ports. Each PR has its own file. PR1 is open (#815) and PR2 waits for
it; PR3 and the railway reads are drafted as code, still to be tried in game; the rest are plans whose names and
signatures are sketches.

| PR | File | Needs | Size | Unblocks |
|---|---|---|---|---|
| 1. Kinetic reads | `create-addon-api-pr1.md` | | Small, open as #815 | Every port that reads a shaft's speed from NBT today |
| 2. Other mods' blocks as kinetic parts | `create-addon-api-pr2.md` | 1 | Medium, done | New Age, Crafts & Additions, Diesel Generators, Connected, Utilities, Power Loader, Dreams & Desires (rotation) |
| 3. Kinetic parts on the client: drawing, goggles | `create-addon-api-pr3.md` | 2 | Medium, drafted | Every port in PR2, visually |
| 4. Blocks that act as one of Create's | `create-addon-api-pr4.md` | 1 | Large (see its file) | Encased, Copycats+, Interiors, Extended Cogwheels |
| 5. Kinetic parts and stress values as data | `create-addon-api-pr5.md` | 2 | Small | Content-light addons |
| 6. Fan processing types | `create-addon-api-pr6.md` | 1 | Medium | Dragons Plus, Dreams & Desires (fans) |
| 7. Feeding a blaze burner; boiler heaters | `create-addon-api-pr7.md` | 1 | Small | Crafts & Additions (liquid burner), Liquid Fuel |
| 8. Display link sources and targets | `create-addon-api-pr8.md` | 1 | Medium | Railways Navigator |
| 9. Other mods' blocks on moving contraptions | `create-addon-api-pr9.md` | 1, 4 | Large, likely two PRs | Interiors, Bells & Whistles, Power Loader, Tweaked Controllers |
| 10. Railway reads, then trains | `create-addon-api-pr10.md` | 1 | Reads small; the rest large | Railways Navigator, Steam 'n' Rails, Blocks & Bogies. The reads are drafted: `create-addon-api-railway-reads.md` |

Suggested order: 1, 2, 3 and 4 first, because they cover the most ports. The railway reads (10, round 1) are small
and can go at any time. After those come 6, 7, 8, 5 and 9, then the rest of 10.

Each PR follows PR1 and PR2:
- engine and glue unit tests;
- a probe mod run in game on the pinned build;
- a timing of the hot paths it touches, against main.

Each also gets its first consumer port updated in Sunrise-Mods.

Not covered here: the 25 ports only scaffolded so far haven't been checked for what they need from create-sunrise.
