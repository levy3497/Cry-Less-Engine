# Desenvolvimento — fundação Rust

Veja [sessões locais e MCP](MCP.md) para configurar um cliente e testar as ferramentas de agentes.

O workspace contém um pacote executável, `cryless`. O [experimento gráfico histórico](../experiments/t02-wgpu/README.md) tem manifesto e lockfile próprios e está excluído do workspace. O comando `info` roda sem display, driver gráfico ou GPU. O modo `scene --inspect` também funciona sem janela. Para renderizar, `scene` exige uma sessão gráfica e Vulkan ou, no Windows, D3D12.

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

`cryless info [--log off|info]` informa a versão do pacote, o sistema e a arquitetura de compilação e a configuração efetiva de log. Para `info`, a única fonte de configuração é a linha de comando. A opção é sensível a maiúsculas, aceita uma ocorrência e assume `off`. Não lê arquivos de projeto nem detecta adaptadores gráficos.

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

Em 18/12/2026, com Rust 1.100.1, os três testes de integração de [tests/cli.rs](../tests/cli.rs) passaram no Windows e no Linux x86-64 Debian 6.1.0-50 em QEMU. Exercitam o processo real, os dois canais de saída, a configuração padrão e explícita e seis entradas inválidas. No Windows também foram executados rustfmt e Clippy.

Os executáveis Linux foram compilados no Windows com `cargo test --locked --target x86_64-unknown-linux-gnu --no-run`, rust-lld e bibliotecas Debian. A VM executou o binário e a suíte de integração, com um link para o caminho do binário gravado pelo Cargo. A validação nativa posterior está registrada na seção de integração contínua.

Os testes da fundação não exercitam a GPU. Validar GPUs AMD e NVIDIA, integradas e dedicadas conforme disponíveis, com registro de modelo, driver e backend. Não inferir compatibilidade por fabricante a partir dos testes desta CLI.

## Cena Orbit

Consulte [cenas por JSON](SCENES.md) para editar objetos, câmera e transformações com `scene --stdin`.

Execute na raiz do repositório. O primeiro comando abre a janela até que ela seja fechada. O segundo termina automaticamente. Escolha um arquivo novo para cada captura.

```sh
cargo run --locked -- scene
cargo run --locked -- scene --frames 3 --capture orbit.ppm
```

- `--frames N` aceita de 1 a 1.000.000 quadros. A câmera avança a cada quadro. A velocidade em tempo real varia com o computador.
- `--capture caminho.ppm` grava PPM binário RGB8 no último quadro. Sem contagem explícita, a captura usa o quadro 3. O diretório deve existir e o arquivo deve estar livre.
- `--backend vulkan` restringe a seleção a Vulkan. `--backend dx12` está disponível no Windows. Por padrão wgpu escolhe entre as APIs habilitadas, sem filtro de fabricante.
- No Linux, use uma sessão Wayland ou X11 com bibliotecas do sistema de janelas, libxkbcommon e driver Vulkan. Para testar X11 em sessão mista, remova WAYLAND_DISPLAY e WAYLAND_SOCKET apenas do ambiente do processo. Para confirmar Wayland nativo, retire DISPLAY e confira o campo `data.display`.

A resposta JSON segue o esquema 1 e sai uma vez ao encerrar. Em sucesso, `data` inclui cena, câmera, geometria, resolução, quadro, conexão de janela, backend, adaptador, driver, tipo de dispositivo e captura opcional. O quadro conta apresentações submetidas. Não é uma medição de FPS.

Saída 2 indica opções inválidas. Saída 1 indica falha operacional. Consulte `error.code`, `cause` e `action`. Erros de shader incluem `diagnostics` com mensagem e localização quando disponível. Erros durante o desenho podem trazer `state`. Fechar a janela antes da contagem solicitada retorna `interrupted`. O arquivo de captura não é sobrescrito. Veja os [limites do desenho](RENDERING.md).

## Integração contínua

O [workflow](../.github/workflows/ci.yml) responde a push, pull request e execução manual. Cada combinação publica seu próprio resultado, sem cancelar as demais quando uma falha. No pull request, abra **Checks** e selecione o job para consultar o comando e os logs. Exigir checks para merge depende das regras do repositório.

| Job | O que verifica |
| --- | --- |
| Rust / windows-2025 | Rust estável no Windows, formatação, Clippy, build, testes e execução da CLI |
| Rust / ubuntu-24.04 | Mesmos comandos em Linux nativo |
| Vulkan / wayland | Weston headless sem DISPLAY, conexão Wayland nativa e captura |
| Vulkan / x11 | Xvfb sem WAYLAND_DISPLAY, conexão X11 e captura |

Para reproduzir os jobs gráficos em Linux isolado, use a raiz do repositório e instale Node.js LTS (22 ou superior) com npm conforme o [guia de instalação](GETTING_STARTED.md). Os testes gráficos também executam o cliente MCP, que precisa das dependências do npm. O script precisa de um diretório temporário privado e do display :91 livre para X11. Ele cria o diretório e encerra o servidor iniciado pelo teste.

```sh
sudo apt-get update
sudo apt-get install -y weston xvfb libvulkan1 mesa-vulkan-drivers libxkbcommon-x11-0 libxrandr2 libxi6 libxcursor1
cargo +stable build --locked
npm ci --prefix tools/mcp --ignore-scripts
sh ci/display.sh wayland
sh ci/display.sh x11
```

O [script](../ci/display.sh) seleciona lavapipe, verifica o backend e a conexão efetiva e exige uma captura nova. A CI executa a cena da engine e verifica o tamanho do arquivo e amostras de cor do painel e da marca clara. Também verifica os dois objetos e o vão entre eles na cena fornecida por stdin. O hash serve para diagnóstico. Os jobs gráficos usam CPU e uma janela de tamanho fixo. O job Windows não testa a GPU. A cobertura de hardware AMD e NVIDIA permanece separada.

Em 18/12/2026, actionlint 1.7.12 validou o YAML. Os comandos da fundação passaram localmente em Windows GNU e a suíte passou em Debian sob QEMU. O script rodou com Weston 10 e Xvfb nessa VM, ambos com saída 0. A [CI do PR #1](https://github.com/levy3497/Cry-Less-Engine/actions/runs/50391570616) validou o commit `0d5d5c0` com Rust 1.100.1. Passaram sete testes no Windows MSVC e oito no Ubuntu 24.04 nativo. Os jobs gráficos de Wayland e X11 produziram hashes iguais entre si para cada uma das duas cenas.

### Executar as rotas gráficas com testes já compilados

O caminho normal da CI usa Cargo e Git. Em um convidado Linux mínimo, também é possível fornecer `CRYLESS_SESSION_TEST` com o caminho absoluto do executável Linux do teste de integração session produzido por `cargo test --locked --no-run`. Sem checkout Git, informe `CRYLESS_REVISION` com os 40 dígitos hexadecimais do HEAD usado na preparação. Registre à parte as modificações locais. O script executa o teste ignorado desse binário e passa a revisão à demonstração. As verificações de pixels, display, SDK e reinício continuam ativas.

Mantenha `target/debug/cryless`, exemplos e ferramentas no convidado. Instale também as dependências do MCP com `npm ci --prefix tools/mcp --ignore-scripts` na raiz; sem elas, os testes do SDK falham mesmo com a engine já compilada. O harness de integração usa o caminho de CARGO_BIN_EXE_cryless incorporado ao compilar. Verifique se esse caminho aponta para o mesmo executável no convidado. Rode o teste sem display e depois cada comando `sh ci/display.sh wayland` e `sh ci/display.sh x11` em ambiente isolado. Compilar para Linux ou rodar apenas cargo check não substitui esses comandos.

## Sessão e pipes

A sintaxe é `cryless session --project ROOT --captures DIR [--backend vulkan|dx12]`. Argumentos inválidos retornam código 2 e JSON com `error.code = "invalid_config"`. Quando o consumidor fecha stdout antes da resposta, a CLI termina com código 1. Falha ao escrever os logs solicitados em stderr produz `log_io` em stdout se esse canal continuar aberto. Na sessão direta, EOF normal termina com código 0. Falha de leitura, escrita ou flush do transporte termina com código 1 e um diagnóstico em stderr quando disponível. Consulte o protocolo e os exemplos no [guia MCP](MCP.md).
