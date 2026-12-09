<div align="center">

<img src="./assets/vultrite-logo.png" alt="Vultrite MC Logo" width="520" />

# Vultrite MC

**A Minecraft server written in Rust, built for performance, efficiency, and customization.**

[![License: GPL-3.0](https://img.shields.io/badge/License-GPLv3-purple.svg)](LICENSE)

</div>

---

## About

**Vultrite MC** supports Minecraft Java Edition and Bedrock Edition and aims to keep tick times stable and memory usage low while scaling across threads.

## Features

- Tokio handles networking, asynchronous I/O, and events. Rayon parallelizes chunk generation and lighting.
- Java and Bedrock protocol support includes compression, encryption, and proxy support for BungeeCord, BungeeGuard, and Velocity.
- An isolated WebAssembly plugin host uses a dedicated API (`vultrite-plugin-api` and `vultrite-plugin-wit`).
- TOML files configure networking, worlds, and server behavior.

## Build and Run

### Requirements

- [Rust](https://www.rust-lang.org/). The `rust-toolchain.toml` file selects the required version automatically.

### Development Build

```sh
cargo build -p vultrite --bin vultrite
```

### Optimized Release Build

```sh
cargo build --release -p vultrite --bin vultrite
```

### Run the Server

```sh
cargo run -p vultrite --bin vultrite
```

On Windows, you can also run the executable directly from `target/debug/vultrite.exe` or `target/release/vultrite.exe`.

## Network Configuration

Java Edition and Bedrock Edition share network settings in `vultrite.toml`.

```toml
[networking]
java_enabled = true
java_address = "0.0.0.0:25565"
bedrock_enabled = true
bedrock_address = "0.0.0.0:19132"
online_mode = true
encryption = true
max_players = 10000
view_distance = 10
simulation_distance = 8
keep_alive_time = 15
motd = "My Vultrite server"
```

Both editions use `[networking.compression]` and `[networking.packet_limiter]`.
Individual settings are available under `[networking.authentication]`,
`[networking.bedrock_authentication]`, and `[networking.nethernet]`.
Bedrock always requires Xbox Live authentication. Set `online_mode = false`
under `[networking]` to allow offline Java clients. Existing
`bedrock_online_mode` and `[networking.bedrock_authentication].enabled`
entries are ignored and can be removed from existing configuration files.

The `encryption` and `keep_alive_time` settings apply to Java Edition. The Bedrock
transport manages encryption and keep-alive separately. Bedrock 1.26.65 shares
the server's native protocol `2225` and needs no version setting. Additional
Bedrock protocol numbers use `bedrock_enabled`, `bedrock_min_protocol`,
`bedrock_max_protocol`, and `allow_unknown_future_versions` under
`[networking.multiversion]`. Allowing a protocol through the version check does
not translate incompatible packets. Protocols with different packet layouts
can require a translation plugin.

NetherNet uses TCP for HTTP signaling and UDP for WebRTC on the configured
`bedrock_address`. Forward both protocols for players connecting from outside
your network. Vultrite-Proxy advertises its Bedrock endpoint automatically.
For direct connections through NAT, you can override the advertised IP or UDP
port in `[networking.nethernet]`.

```toml
[networking.nethernet]
external_ip = "203.0.113.7"
external_port = 19132
```

On startup, the server adds missing options and registered command permissions to
`vultrite.toml`, preserving existing values and comments. If the file is missing
or empty, the server generates a complete default configuration. Use
`cargo run -p vultrite --bin vultrite -- --init-settings` to generate or update it
without starting the server.

The server copies legacy `[networking.java]` and `[networking.bedrock]` values
into missing unified settings and keeps the original sections. Existing values
in `[networking]` take precedence. For legacy settings shared by both editions,
Java values take precedence over Bedrock values.

## Project Structure

- [Vultrite documentation](https://github.com/VultriteMC/Vultrite-Docs).
- [Native plugin template](https://github.com/VultriteMC/Vultrite-Plugin-Template-native) and [Wasm plugin template](https://github.com/VultriteMC/Vultrite-Plugin-Template-wasm).
- `crates/vultrite` builds the server executable (`vultrite.exe` on Windows).
- `crates/vultrite-core` implements entities, blocks, items, commands, networking, and the tick loop.
- `crates/vultrite-world` handles chunk loading, generation, lighting, and saving.
- `crates/vultrite-protocol` defines network packets and codecs for Java Edition and Bedrock Edition.
- `crates/vultrite-config` defines the server configuration.
- `crates/vultrite-wasm-host*` and `crates/vultrite-plugin-*` contain the WebAssembly plugin host and API.
- `tools/` contains code generation tools, a fuzzer, and a test bot.
- `assets/` contains game data, icons, and server resources.

## Contributing

See the [contribution guide](CONTRIBUTING.md) for development setup, bug reports, and pull requests.

## License and Credits

- Vultrite MC is licensed under the [GNU General Public License v3.0 (GPL-3.0)](LICENSE).
- The plugin API crates (`vultrite-plugin-api`, `vultrite-plugin-api-v0_2`, `vultrite-plugin-wit`, and `vultrite-plugin-utils`) are licensed under **MIT OR Apache-2.0**.
- Vultrite MC is a fork of [Pumpkin (Pumpkin-MC)](https://github.com/Pumpkin-MC/Pumpkin). See [NOTICE](NOTICE) and [assets/NOTICE.md](assets/NOTICE.md) for attribution and third-party licenses.
