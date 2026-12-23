# Verificação funcional da Cry Less Engine

Use o [guia de instalação](instalacao.md) e uma cópia limpa da revisão em teste. A CI testa Windows e Linux; os jobs Vulkan em Wayland e X11 usam renderização por software.

```sh
cargo fmt --all --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo build --locked
cargo test --workspace --locked
npm ci --prefix tools/mcp --ignore-scripts
node --test tools/mcp/exchange.test.mjs
```

Nos comandos abaixo, substitua `BIN` por `target/debug/cryless` no Linux ou `target/debug/cryless.exe` no Windows:

```sh
python -B tools/verify-projects.py BIN
python -B tools/verify-physics.py BIN
python -B tools/verify-systems.py BIN
node tools/mcp/roles.test.mjs BIN
node tools/mcp/parity.test.mjs BIN
node tools/mcp/schema.test.mjs BIN
node tools/mcp/test.mjs BIN
```

Os três verificadores executam projetos pequenos com o mesmo binário, em cópias independentes; as provas headless não exigem GPU. `tools/verify-package.py` também testa a distribuição do executável com dados. Para a matriz gráfica, veja [desenvolvimento](desenvolvimento.md#integração-contínua).

| Fixture | O que observar |
| --- | --- |
| [Reach](../../examples/projects/reach/README.md) | Entrada, condições de resultado, reinício e progresso |
| [Systems](../../examples/projects/systems/README.md) | Movimento, colisão, sensor, ação, material, clipe e cue no mesmo runtime |
| [Crates](../../examples/projects/crates/README.md) / [Kinematic](../../examples/projects/kinematic/README.md) | Corpos dinâmicos e controlador cinemático |
| [Keys](../../examples/projects/keys/README.md) | Chaves, patrulha, condição, remoção e troca de cena |
| [Textured](../../examples/projects/textured/README.md) / [Transitions](../../examples/projects/transitions/README.md) | Importação de textura e transição entre clipes |

`game play --project DIR` abre o controle pelo teclado. `game auto --project DIR --headless` executa sem janela quando o projeto declara duração. O [guia curto para agentes](agentes.md) descreve operações seletivas por MCP. Testar lógica por estado e eventos; reservar capturas para propriedades visuais. Uma aprovação por software não verifica GPU física nem audibilidade.

## Relatar uma falha

Informe somente revisão, comando, resultado esperado e observado em um [relato mínimo](../../.github/ISSUE_TEMPLATE/bug_report.md). Para um ensaio rápido em outra máquina, siga o [guia para testadores](testadores.md). Não anexe dumps, relatórios locais, capturas do desktop ou dados do dispositivo.
