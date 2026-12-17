<p align="center">
  <img src="app/assets/icon.png" width="96" alt="Kiln">
</p>

<h1 align="center">Kiln</h1>

<p align="center">A native Minecraft launcher written in Rust.</p>

Kiln runs every Minecraft version from Infdev to the latest release, with Fabric, Quilt, Forge and NeoForge. It is a single native window (egui + OpenGL), no browser engine or Electron inside.

## Features

- **Every version.** Infdev, Alpha, Beta, all releases and snapshots. Kiln downloads the right Java runtime from Mojang for each one.
- **Every loader.** Fabric, Quilt, Forge and NeoForge, including old Forge (1.7.10, 1.8.9, 1.12.2). Forge and NeoForge installers are run by Kiln itself, so there is no installer window.
- **Live 3D scenes.** Each instance gets a floating voxel island you pick from 16 biomes. Blocks, mobs and particles use the real textures from that instance's Minecraft version.
- **Kiln menu in Minecraft.** A custom title screen on every version and loader, without installing a mod:
  - your instance's scene streamed live as the background, with frosted glass panels
  - an account switcher that can also add offline accounts or start a Microsoft sign-in
  - Quick Join for your servers with live player counts and ping
  - menus run at 60 fps on old versions that cap them at 30
- **Mods.** Search and install from Modrinth. FPS Boost adds a tested performance pack (Sodium, Lithium, FerriteCore, EntityCulling, ImmediatelyFast, ModernFix, Dynamic FPS) in one click.
- **Per instance.** Worlds, servers, screenshots, logs, memory and JVM presets.
- **Accounts.** Offline accounts and Microsoft sign-in.

## Install

Download the [latest build](https://github.com/x7/Kiln/releases/latest).

- **Windows:** unpack `kiln-windows.zip` and run `kiln.exe`.
- **macOS:** unpack `kiln-macos.zip` and move `Kiln.app` to Applications. It runs on Apple silicon and Intel. The app isn't notarized, so macOS will ask you to allow it in Privacy & Security the first time.
- **Linux (x86-64):** unpack `kiln-linux.tar.gz` and run `kiln`, or `install.sh` to add it to your app menu.

On Apple silicon, Minecraft 1.18.2 and older run on Intel Java, so macOS needs Rosetta for those.

## Building

You need Rust 1.85 or newer.

```sh
cargo build --release -p kiln -p kiln-signin
./target/release/kiln
```

`kiln-signin` is the small sign-in window for Microsoft accounts. It has to sit next to the `kiln` binary. If it is missing, Kiln opens the sign-in page in your browser instead.

Kiln keeps its data in `~/.local/share/kiln` on Linux, `%AppData%\kiln` on Windows and `~/Library/Application Support/kiln` on macOS. Set `KILN_HOME` to use another folder.

### In-game menu agent

The in-game menu is a Java agent in `agent/`. A built copy is committed at `app/assets/kiln-agent.jar`, so you only need this if you change the Java code. It needs a JDK (any version that can target Java 8) and the ASM jar that Kiln downloads with Minecraft:

```sh
JDK=/path/to/jdk agent/build.sh
```

The agent hooks the title screen with ASM and talks to Kiln over a local socket. Class and method names for each version come from Mojang's mappings, Ornithe Feather and the loader's own runtime names (see `core/src/mappings.rs`), so one agent works on every version.

### Microsoft sign-in

Microsoft sign-in uses Kiln's Azure app, which is still waiting for Mojang's approval. Until then, signing in with a Microsoft account will fail. You can build with your own approved app ID by setting `KILN_MSA_CLIENT_ID`.

## Project layout

| Folder | What's in it |
|---|---|
| `core/` | Install and launch engine: versions, libraries, assets, Java, loaders, accounts, mappings |
| `app/` | The launcher window, the voxel scenes and the bridge to the in-game menu |
| `signin/` | The Microsoft sign-in window |
| `agent/` | The Java agent behind the in-game menu |
