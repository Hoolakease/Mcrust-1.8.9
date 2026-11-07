# Third-party notices

## In-Game Account Switcher

The supplied `In-Game-Account-Switcher-archive-legacy.zip` identifies version
8.0.1 in gradle.properties. Its mod metadata lists The_Fireplace, The_BrainStone
and VidTu as authors, and credits 2xsaiko and Elvm.

The Rust authentication implementation adapts the Microsoft browser flow,
public application identifier, redirect URI and Xbox/Minecraft exchanges from
`shared/src/main/java/ru/vidtu/ias/MicrosoftAuthCallback.java` and
`shared/src/main/java/ru/vidtu/ias/account/Auth.java`. Account switching is
implemented in Rust menus. The Java mod is not loaded at runtime. Rust changes
add callback state validation, PKCE, bounded callback parsing and Windows DPAPI
refresh-credential storage. Java account-file import and Forge integration
have not been ported.

The archive's GNU LGPL version 3 license is retained in
[licenses/IAS-LGPL-3.0.txt](licenses/IAS-LGPL-3.0.txt). Its original archive and
extracted reference remain in the workspace. Upstream:
[In-Game Account Switcher](https://github.com/The-Fireplace-Minecraft-Mods/In-Game-Account-Switcher).

## Minecraft reference and assets

The supplied GradleMCP archive, extracted Java source and Minecraft assets retain
their original ownership and license conditions. Geometry/painting data and the
sine table/movement fixtures derive from that supplied reference. The assets
are not newly authored art. The runtime is native Rust/Vulkan.

This workspace has not been prepared or published as a redistributable release.
