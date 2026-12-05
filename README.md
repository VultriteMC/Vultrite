<div align="center">

<img src="./assets/vultrite-logo.png" alt="Vultrite MC Logo" width="520" />

# Vultrite MC

**Servidor de Minecraft escrito em Rust, focado em máxima performance, eficiência e personalização.**

[![License: GPL-3.0](https://img.shields.io/badge/License-GPLv3-purple.svg)](LICENSE)

</div>

---

## Sobre o Projeto

O **Vultrite MC** é um servidor de Minecraft de alta performance construído em Rust, desenvolvido para entregar ticks estáveis, baixo consumo de memória e escalabilidade multi-thread para Java Edition e Bedrock Edition.

## Principais Recursos

- **Alta Performance em Rust:** Arquitetura multi-thread usando Tokio (rede, I/O assíncrono e eventos) e Rayon (geração de chunks e iluminação paralela).
- **Java & Bedrock Edition:** Suporte moderno de protocolo com compressão, criptografia e proxies (BungeeCord, BungeeGuard e Velocity).
- **Sistema de Plugins (Wasm):** Host WebAssembly isolado com API dedicada (`vultrite-plugin-api` e `vultrite-plugin-wit`).
- **Configuração Simples:** Arquivos TOML limpos e customizáveis para rede, mundo e comportamento do servidor.

## Como Compilar e Executar

### Requisitos
- [Rust](https://www.rust-lang.org/) (a versão exata é gerenciada automaticamente via `rust-toolchain.toml`)

### Build de Desenvolvimento (rápido para testes)
```sh
cargo build -p vultrite --bin vultrite
```

### Build de Produção (otimizado)
```sh
cargo build --release -p vultrite --bin vultrite
```

### Executar o Servidor
```sh
cargo run -p vultrite --bin vultrite
```
Ou execute diretamente o binário gerado em `target/debug/vultrite.exe` (ou `target/release/vultrite.exe`).

## Configuração de Rede

As opções comuns de Java e Bedrock ficam juntas em `vultrite.toml`:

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
motd = "Meu servidor Vultrite"
```

Compressão e limites de pacotes também são compartilhados em
`[networking.compression]` e `[networking.packet_limiter]`. Opções específicas
continuam disponíveis em `[networking.authentication]`,
`[networking.bedrock_authentication]` e `[networking.nethernet]`.
`encryption` e `keep_alive_time` controlam o protocolo Java; o transporte Bedrock
gerencia esses mecanismos separadamente.

As antigas seções `[networking.java]` e `[networking.bedrock]` são migradas
automaticamente ao iniciar. Valores já definidos em `[networking]` têm prioridade;
para opções compartilhadas antigas, os valores Java têm prioridade sobre os
Bedrock. Endereços, opções de transporte e autenticação são preservados.

## Estrutura do Projeto

- [Documentação do Vultrite](https://github.com/VultriteMC/Vultrite-Docs).
- Templates de plugins [nativo](https://github.com/VultriteMC/Vultrite-Plugin-Template-native) e [Wasm](https://github.com/VultriteMC/Vultrite-Plugin-Template-wasm).
- `crates/vultrite` — Binário principal do servidor (`vultrite.exe`).
- `crates/vultrite-core` — Núcleo do servidor (entidades, blocos, itens, comandos, rede e tick).
- `crates/vultrite-world` — Carregamento, geração, iluminação e salvamento de chunks.
- `crates/vultrite-protocol` — Pacotes e codecs de rede (Java e Bedrock).
- `crates/vultrite-config` — Configurações do servidor.
- `crates/vultrite-wasm-host*` & `crates/vultrite-plugin-*` — Sistema e API de plugins WebAssembly.
- `tools/` — Utilitários de codegen, fuzzer e bot de teste.
- `assets/` — Dados do jogo, ícones e recursos do servidor.

## Licença e Créditos

- **Vultrite MC** é distribuído sob a licença **[GNU General Public License v3.0 (GPL-3.0)](LICENSE)**.
- As crates de API de plugins (`vultrite-plugin-api`, `vultrite-plugin-api-v0_2`, `vultrite-plugin-wit` e `vultrite-plugin-utils`) são licenciadas sob **MIT OR Apache-2.0**.
- **Base e Créditos:** Este projeto é um fork modificado baseado no **[Pumpkin (Pumpkin-MC)](https://github.com/Pumpkin-MC/Pumpkin)**. Consulte o arquivo [NOTICE](NOTICE) e [assets/NOTICE.md](assets/NOTICE.md) para detalhes completos de atribuição e licenças de terceiros.
