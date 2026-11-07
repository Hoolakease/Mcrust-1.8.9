# Local validation status

The native Rust/Vulkan client builds and renders on this computer.
**The complete, behavior-identical Minecraft 1.8.9 port is not finished.**

## Verified on 7 November 2026

- `cargo test --all-targets --locked`: **36 passed**, zero failures.
- `cargo clippy --all-targets --locked -- -D warnings`: passed.
- `cargo fmt --all -- --check`: passed.
- Dry movement matches 240 ticks from three development-only Java reference
  scenarios with position tolerance 1e-10 and velocity tolerance 1e-12. This is
  a narrow flat-floor walking/sprinting/sneaking/jumping/ice comparison.
- Protocol tests cover byte vectors, NIST CFB8 encryption, fragmented TCP,
  compression limits, movement packet selection, signed positions/hashes,
  metadata types, entity lifecycle, attributes and real loopback sockets.
- Authentication checks cover callback state/parsing, a PKCE reference vector
  and a non-secret Windows DPAPI round trip. No real account was used.
- Skin tests cover texture-host restrictions, UUID model selection, legacy
  alpha conversion and rejection of delayed downloads for outdated profiles.
- The sensitivity slider accepts simulated pointer input in egui. This is not
  a native desktop input test.
- The graphical fixture negotiates protocol 47 compression, serves 25 chunks,
  player state/inventory, profiles and 12 entities. Settings/brand/keep-alive
  replies and 20 movement packets were verified.
- Actual Vulkan frames render on NVIDIA GeForce GTX 1650 SUPER. The network
  fixture includes a cached custom-skinned player, pig, armour stand, XP orb,
  item/block drops, painting, boat, minecart, crystal, wither skull and hook.
  Some entities overlap or occlude each other in the single camera view.
- Main/controls/video/accounts menu captures and the living-model gallery have
  been visually inspected. These demonstrate rendering, not pixel identity.
- All 1,987 shared JSON assets match the Java archive semantically and all 1,043
  shared PNGs match byte for byte.
- `Mcrust.exe` is packaged beside `libunwind.dll` and runs without the local
  Rust/LLVM tools in PATH. Java is not a runtime dependency.

Native desktop control was rejected by the computer-use tool's automatic
approval review: "Computer Use was not approved to use mcrust". No bypass was
attempted. UI validation uses in-app frame captures and the simulated-egui-pointer
test; real keyboard/mouse interaction remains unverified.

## Requirements and remaining parity work

| Requirement | Current implementation | Still needed |
|---|---|---|
| All entities | Spawn/lifecycle/metadata; original geometry for living species; several object renderers | Full animation, variants, layers, equipment, prediction, special renderers, AI |
| Original menus | Main, pause, connection, options, controls, video, accounts; original GUI assets/text | Full menu set/options, original panorama behavior, localization, world/save management |
| Graphics saturation | Corrected encoded-color shading; saturation slider | Lightmap/AO/biomes/night, translucency, texture animation |
| Sensitivity | Persistent slider/invert setting; original cubic multiplier | Complete original input pipeline and rebinding |
| Main hand | Empty arm with classic/slim skin; held block/item; swing/equip | All use poses, maps/bows/food/blocking, complete item geometry |
| IAS accounts | Supplied browser flow, configurable device flow, saved accounts/refresh, DPAPI | Live sign-in/refresh/session-join verification; Java account import |
| Physics and packets | Java dry-movement traces, movement packet selection, many handlers | Fluids/ladders/vehicles/special interactions; all remaining packets |

The fixture is not a production Minecraft server. Broad real-server behavior,
online-mode authentication and anticheat compatibility are unverified. The
supplied IAS application's continued service approval/availability is unverified.

Integrated singleplayer, world generation/saves, survival interactions, combat,
containers/crafting, audio, complete lighting/HUD and many other systems remain
unported. Item frames and lightning still use temporary representations.
The README describes the implemented subset and remaining work.

## Reproduce

```powershell
. ./scripts/env.ps1
cargo fmt --all -- --check
cargo test --all-targets --locked
cargo clippy --all-targets --locked -- -D warnings
./scripts/smoke.ps1
./scripts/package.ps1
./Mcrust.exe --screen main --frames 15 --screenshot artifacts/main-menu.png
./Mcrust.exe --screen controls --frames 15 --screenshot artifacts/controls.png
./Mcrust.exe --screen video --frames 15 --screenshot artifacts/video.png
./Mcrust.exe --screen accounts --frames 15 --screenshot artifacts/accounts.png
./Mcrust.exe --entity-gallery --frames 45 --screenshot artifacts/entities.png
```

`artifacts/*.png` are actual Vulkan captures; `artifacts/network-*.json` records
protocol smoke results. Frame-limited runs do not overwrite user settings. The
earlier Windows build-policy blocker no longer reproduces after the user's
environment change. The agent did not alter security settings.
