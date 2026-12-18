# Desenvolvimento — fundação Rust

O workspace contém um pacote executável, `cryless`. O [experimento gráfico](../experiments/t02-wgpu/README.md) tem manifesto e lockfile próprios e está excluído do workspace. A fundação roda sem display, driver gráfico ou GPU.

## Preparação

Instale [Rust estável com rustup](https://rustup.rs/) e um linker nativo. No Windows, use o ambiente MSVC com Visual Studio Build Tools, ferramentas C++ e Windows SDK ou um ambiente GNU com MinGW-w64. Em Debian ou Ubuntu, instale `build-essential`. Abra um novo terminal na raiz do repositório.

```sh
rustup default stable
rustup component add rustfmt clippy
rustc --version
cargo build --locked
cargo run --quiet --locked -- info
cargo run --quiet --locked -- info --log info
cargo fmt --all --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
```

Para automação, use diretamente `target/debug/cryless.exe` no Windows ou `./target/debug/cryless` no Linux. O Cargo pode emitir mensagens próprias em stderr.

## Contrato inicial de desenvolvimento

`cryless info [--log off|info]` informa a versão do pacote, o sistema e a arquitetura de compilação e a configuração efetiva de log. A única fonte de configuração é a linha de comando. A opção é sensível a maiúsculas, aceita uma ocorrência e assume `off`. Não lê arquivos de projeto nem detecta adaptadores gráficos.

Cada processo emite em stdout uma linha JSON UTF-8 com `schema` inteiro e `ok` booleano. A ordem dos campos é irrelevante. Exemplo de sucesso com saída 0:

```json
{"schema":1,"ok":true,"data":{"version":"0.1.0","os":"linux","arch":"x86_64","log":"off"}}
```

Com `--log info`, stderr recebe uma linha JSON com `level` igual a `info` e `event` igual a `info_requested`. Sem log, stderr fica vazio. Entradas inválidas retornam saída 2 sem logs. Em vez de `data`, a resposta contém `error` com `code`, `cause` e `action`. Use o código para decidir a recuperação. Os textos são explicativos.

| Código | Condição |
| --- | --- |
| invalid_command | Comando ausente ou diferente de info |
| invalid_config | Opção desconhecida, incompleta, repetida, valor inválido ou argumento excedente |

Este contrato cobre a ferramenta de diagnóstico inicial. O protocolo de operação de cenas continua em aberto conforme o [ADR 0002](adr/0002-mvp-platform.md).

## Evidência da T1.1

Em 18/12/2026, com Rust 1.100.1, os três testes de integração de [tests/cli.rs](../tests/cli.rs) passaram no Windows 11 x86-64 GNU e no Linux x86-64 Debian 6.1.0-50 em QEMU. Exercitam o processo real, os dois canais de saída, a configuração padrão e explícita e seis entradas inválidas. No Windows também foram executados rustfmt e Clippy.

Os executáveis Linux foram compilados no Windows com `cargo test --locked --target x86_64-unknown-linux-gnu --no-run`, rust-lld e bibliotecas Debian. A VM executou o binário e a suíte de integração, com um link para o caminho do binário gravado pelo Cargo. Compilação nativa no Linux e MSVC aguardam validação nos runners da CI.

Somente a experiência gráfica anterior exercitou a GPU. Validar GPUs AMD e NVIDIA, integradas e dedicadas conforme disponíveis, com registro de modelo, driver e backend. Não inferir compatibilidade por fabricante a partir dos testes desta CLI.

## Integração contínua

O [workflow](../.github/workflows/ci.yml) responde a push, pull request e execução manual. Cada combinação publica seu próprio resultado, sem cancelar as demais quando uma falha. No pull request, abra **Checks** e selecione o job para consultar o comando e os logs. Exigir checks para merge depende das regras do repositório.

| Job | O que verifica |
| --- | --- |
| Rust / windows-2025 | Rust estável no Windows, formatação, Clippy, build, testes e execução da CLI |
| Rust / ubuntu-24.04 | Mesmos comandos em Linux nativo |
| Vulkan / wayland | Weston headless sem DISPLAY, conexão Wayland nativa e captura |
| Vulkan / x11 | Xvfb sem WAYLAND_DISPLAY, conexão X11 e captura |

Para reproduzir os jobs gráficos em Linux isolado, use a raiz do repositório. O script precisa de um diretório temporário privado e do display :91 livre para X11. Ele cria o diretório e encerra o servidor iniciado pelo teste.

```sh
sudo apt-get update
sudo apt-get install -y weston xvfb libvulkan1 mesa-vulkan-drivers libxkbcommon-x11-0 libxrandr2 libxi6 libxcursor1
cargo +stable build --locked --manifest-path experiments/t02-wgpu/Cargo.toml
sh ci/display.sh wayland
sh ci/display.sh x11
```

O [script](../ci/display.sh) seleciona lavapipe, verifica o backend e a conexão efetiva e exige uma captura nova. O experimento valida a área e as amostras de cor. O hash serve para diagnóstico. Os jobs gráficos usam CPU e um protótipo de tamanho fixo. O job Windows não testa a GPU. A cobertura de hardware AMD e NVIDIA permanece separada.

Em 18/12/2026, actionlint 1.7.12 validou o YAML. Os comandos da fundação passaram localmente em Windows GNU e a suíte passou em Debian sob QEMU. O script rodou com Weston 10 e Xvfb nessa VM, ambos com saída 0. O primeiro push e o primeiro pull request ainda devem confirmar os runners hospedados, incluindo Weston 13 no Ubuntu 24.04.
