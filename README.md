# Mcrust

Native Rust/Vulkan development port using the supplied Minecraft 1.8.9 source,
assets and In-Game Account Switcher archive. **The complete 1:1 port is not
finished.** Java is a development reference, not a runtime dependency.

## Run

```powershell
./Mcrust.exe
./Mcrust.exe --demo
./Mcrust.exe --server localhost:25565
./Mcrust.exe --ping localhost:25565
./Mcrust.exe --check-vulkan
```

Keep `Mcrust.exe`, `libunwind.dll` and `assets/` together. The packaged executable
is an optimized development build with debug symbols stripped. The renderer
selects Vulkan explicitly through wgpu; no OpenGL/Direct3D fallback is selected.
`--assets PATH` accepts a folder containing `minecraft/` or that directory itself.
Default assets are also found beside the executable when launched from another
directory. Settings and account files currently live in the working directory.

## Menus, graphics and controls

Main, pause, connection, options, controls, video and account screens use original
GUI assets and bitmap text. The panorama is an approximation of the original
effect. Realms, vanilla save/world management, audio settings, localization,
key rebinding and several other original options remain unavailable.

Under **Options → Controls**, change mouse sensitivity or invert the mouse.
The sensitivity multiplier follows the original cubic formula. Under
**Options → Video Settings**, change render distance and saturation. FOV is
available in Options. Default saturation is 100%. The shader shades encoded
texture colors before conversion for the sRGB Vulkan surface, fixing the
previous washed-out shading. Complete lightmap/AO/biome/night colors remain
unported, so the graphics are not yet identical.

WASD move; mouse look; Space jump; left Shift sneak; left Ctrl sprint; F toggles
flight if the server permits it. Escape opens the menu, T opens chat, F3 toggles
debug information, 1–9 or the wheel changes hotbar slot. The empty right arm uses
the player skin; held blocks/items have swing and equip transitions. Complete
item-use poses, maps and several item transforms are still missing.

Left click removes sandbox blocks or sends a creative-mode dig. Right click
places a sandbox block or uses the server-provided stack. Survival digging is
disabled pending original tool/hardness/timing logic. The sandbox is sample
terrain, not vanilla singleplayer/world generation.

## Microsoft accounts and IAS

Open **Accounts → Microsoft Login**. With the application-ID field empty, the
client uses the browser authorization flow and public registration constants
from the supplied In-Game Account Switcher archive. It listens on loopback port
59125, validates callback state and adds PKCE. Passwords are entered only on
Microsoft's website.

The application ID remains configurable through the menu, `--client-id` or
`MCRUST_CLIENT_ID`. Supplying one selects device-code authorization:

```powershell
./Mcrust.exe --online --client-id YOUR_APPLICATION_ID --server HOST:PORT
```

Both paths implement Microsoft → Xbox Live → XSTS → Minecraft ownership/profile
verification, then Mojang session join for online-mode servers. Saved accounts
can be selected and refreshed. Switching disconnects the current server
connection. Sign out removes the selected account; Cancel Login cancels an
outstanding login. Offline names work only on servers permitting them.

Windows refresh credentials are encrypted for the current Windows user with
DPAPI in `accounts.local.json`; access tokens remain in memory. The account file
is separate from `config.local.json` and excluded from version control. Existing
IAS Java account files are not imported. Persistent encryption is Windows-only.
An unreadable saved-account file is preserved; new sessions then remain in
memory and the account screen reports the loading/saving problem.

**Live Microsoft sign-in, refresh and online-mode server join are unverified.**
The continued availability/approval of the archive's public application
registration is also unverified. Callback/PKCE/DPAPI, packet encryption and
loopback networking are tested independently. Service errors do not print token
response bodies. See [third-party notices](docs/THIRD-PARTY-NOTICES.md).

## Entities, physics and protocol

The registry handles all 1.8.9 entity spawn packet families, fixed-point relative
movement, teleportation, equipment, metadata, animation, attachment and removal.
All eight DataWatcher encodings and player-list profile actions are parsed.
Public texture properties drive asynchronous cached/custom skin loading, with
classic/slim arms and legacy alpha conversion.

Original constructor geometry for 47 model variants covers every living network
species and several object models. Basic movement-driven limb animation and
some species-specific poses are implemented. Paintings use all 26 original art
definitions, atlas and frame geometry. Boats, minecarts, crystals, armour stands,
wither skulls, arrows, projectiles, drops and XP orbs have rendering paths.
**This does not establish complete entity parity.** Animations, variants, layers,
equipment rendering, passengers, prediction, shadows and several special
renderers still need work. Item frames and lightning use temporary
representations. Entity AI is not ported.

The 20 Hz player simulation ports dry movement, float/double arithmetic stages,
the original sine table, gravity, jumping, sprinting, sneaking, step-up, collision,
ice/slime friction, jump boost, movement-speed modifiers and basic allowed flight.
A development-only Java reference produces 240 dry-movement ticks across three
scenarios, compared with strict position/velocity tolerances. These flat-floor
scenarios do not prove full physics parity. Fluids, ladders, vehicle movement
and many special interactions remain unported.

Protocol 47 support includes status/ping, login, RSA response, continuous
AES/CFB8, signed Java session hashes, zlib framing, keep-alive, settings/brand,
transactions, chunk/bulk/block updates, dimensions, position corrections,
health/abilities/inventory, chat and respawn requests. Movement packet selection
ports EntityPlayerSP's C03/C04/C05/C06 displacement and 20-tick rules.
Unsupported play packets are ignored. Broad real-server and anticheat
compatibility have not been established.

## Remaining full-game work

Major remaining systems include integrated singleplayer, world generation/saves,
entity AI, survival/combat, containers/crafting, full animations/renderers,
complete physics/protocol coverage, sound/music, particles, lighting/AO/biomes,
animated textures/translucency, resource packs, capes, scoreboards/tab list,
DNS SRV, remaining menus/HUD and OptiFine features.

Block light and biome packet arrays are validated but not rendered. Some block
states and collision connections are approximate. Unsupported models use a
checker texture. The exhaustive ID/metadata bake reports 287 fallbacks; the
sweep includes invalid metadata combinations as well as unsupported states.

## Build and validation

```powershell
. ./scripts/env.ps1
cargo fmt --all -- --check
cargo test --all-targets --locked
cargo clippy --all-targets --locked -- -D warnings
./scripts/smoke.ps1
./scripts/package.ps1
```

Workspace tools live in `.tools/`; `scripts/env.ps1` selects them without changing
system PATH. `scripts/run.ps1` builds/runs from source. Windows requires MSVC build
tools or a matching gnullvm/LLVM-MinGW toolchain. Java is used only by the model
extraction and physics-reference development scripts:

```powershell
python scripts/extract_models.py
python scripts/extract_paintings.py
./scripts/generate_physics_oracle.ps1
```

`--frames N --screenshot PATH` captures actual Vulkan frames without saving
settings. `--screen main|options|controls|video|accounts|multiplayer` selects a
menu; `--entity-gallery` shows the living-model gallery. The loopback fixture
serves a compressed static world and 12 entities; it is not a game server.
Current results and limits are in [BUILD-STATUS.md](docs/BUILD-STATUS.md).

The supplied game source and assets retain their original ownership/license
conditions. No public release or redistribution has been performed.
