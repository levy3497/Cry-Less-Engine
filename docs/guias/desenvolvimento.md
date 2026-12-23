# Desenvolvimento — fundação Rust

Veja [sessões locais e MCP](../referencia/mcp.md) para configurar um cliente e testar as ferramentas de agentes.

O workspace contém o executável `cryless` e o módulo de importação WebAssembly `importer`. O [experimento gráfico histórico](../historico/prototipos/wgpu-window/README.md) tem manifesto e lockfile próprios e está excluído do workspace. O comando `info` roda sem display, driver gráfico ou GPU. O modo `scene --inspect` também funciona sem janela. Para renderizar, `scene` exige uma sessão gráfica e Vulkan ou, no Windows, D3D12.

## Preparação

Instale [Rust estável com rustup](https://rustup.rs/) e um linker nativo. No Windows, use o ambiente MSVC com Visual Studio Build Tools, ferramentas C++ e Windows SDK ou um ambiente GNU com MinGW-w64. Em Debian ou Ubuntu, instale `build-essential` e `libasound2-dev`. Abra um novo terminal na raiz do repositório.

```sh
rustup default stable
rustup component add rustfmt clippy
rustup target add wasm32-unknown-unknown
rustc --version
cargo build --locked
cargo run --quiet --locked -- info
cargo run --quiet --locked -- info --log info
cargo fmt --all --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
```

Para automação, use diretamente `target/debug/cryless.exe` no Windows ou `./target/debug/cryless` no Linux. O Cargo pode emitir mensagens próprias em stderr.

## Contrato de diagnóstico

`cryless info [--log off|info]` informa a versão do pacote, o sistema e a arquitetura de compilação e a configuração efetiva de log. Para `info`, a única fonte de configuração é a linha de comando. A opção é sensível a maiúsculas, aceita uma ocorrência e assume `off`. Não lê arquivos de projeto nem detecta adaptadores gráficos.

O comando `info` emite em stdout uma linha JSON UTF-8 com `schema` inteiro e `ok` booleano. A ordem dos campos é irrelevante. Exemplo de sucesso com saída 0:

```json
{"schema":1,"ok":true,"data":{"version":"0.1.0","os":"linux","arch":"x86_64","log":"off"}}
```

Com `--log info`, stderr recebe uma linha JSON com `level` igual a `info` e `event` igual a `info_requested`. Sem log, stderr fica vazio. Entradas inválidas retornam saída 2 sem logs. Em vez de `data`, a resposta contém `error` com `code`, `cause` e `action`. Use o código para decidir a recuperação. Os textos são explicativos.

| Código | Condição |
| --- | --- |
| invalid_command | Comando ausente ou diferente de info |
| invalid_config | Opção desconhecida, incompleta, repetida, valor inválido ou argumento excedente |

Este contrato cobre `info`. As interfaces de cena e sessão estão em [cenas](../referencia/cenas.md) e [MCP](../referencia/mcp.md).

## Cena Orbit

Consulte [cenas por JSON](../referencia/cenas.md) para editar objetos, câmera e transformações com `scene --stdin`.

Execute na raiz do repositório. O primeiro comando abre a janela até que ela seja fechada. O segundo termina automaticamente. Escolha um arquivo novo para cada captura.

```sh
cargo run --locked -- scene
cargo run --locked -- scene --frames 3 --capture orbit.ppm
cargo run --locked -- scene --width 641 --height 480 --frames 3 --capture orbit-641.ppm
```

- `--frames N` aceita de 1 a 1.000.000 quadros. A câmera avança a cada quadro. A velocidade em tempo real varia com o computador.
- `--capture caminho.ppm` grava PPM binário RGB8 no último quadro. Sem contagem explícita, a captura usa o quadro 3. O diretório deve existir e o arquivo deve estar livre.
- `--width N --height N` pede o tamanho físico da área cliente na abertura. Informe o par ou omita ambos para usar 768 × 512. Cada dimensão aceita de 1 a 4.096 e a área pode ter até 2.073.600 pixels. A janela aceita redimensionamento durante a execução, dentro dos mesmos limites de área e do dispositivo. Uma área vazia ou fora desses limites suspende a apresentação até retornar a um tamanho válido.
- A opção `--fullscreen` de `scene` abre em tela cheia sem bordas; o par `--width` e `--height` configura a área de abertura em modo janela. A sessão oferece esses campos em `run.start`. O modo `game play` não aceita essas opções de abertura; consulte seus argumentos em [empacotar](empacotar.md).
- `--backend vulkan` restringe a seleção a Vulkan. `--backend dx12` está disponível no Windows. Por padrão wgpu escolhe entre as APIs habilitadas, sem filtro de fabricante.
- No Linux, use uma sessão Wayland ou X11 com bibliotecas do sistema de janelas, libxkbcommon e driver Vulkan. Para testar X11 em sessão mista, remova WAYLAND_DISPLAY e WAYLAND_SOCKET apenas do ambiente do processo. Para confirmar Wayland nativo, retire DISPLAY e confira o campo `data.display`.

A resposta JSON segue o esquema 1 e sai uma vez ao encerrar. Em sucesso, `data` inclui cena, câmera, geometria, resolução, quadro, conexão de janela, backend, adaptador, driver, tipo de dispositivo e captura opcional. `width` e `height` indicam a área efetiva usada para desenhar e capturar. Se o sistema alterar o pedido, `requested_width` e `requested_height` indicam os valores solicitados. O quadro conta apresentações submetidas. Não é uma medição de FPS.

Saída 2 indica opções inválidas. Saída 1 indica falha operacional. Consulte `error.code`, `cause` e `action`. Erros de shader incluem `diagnostics` com mensagem e localização quando disponível. Erros durante o desenho podem trazer `state`. Fechar a janela antes da contagem solicitada retorna `interrupted`. O arquivo de captura não é sobrescrito. Veja os [limites do desenho](../referencia/renderizacao.md).

## Integração contínua

O [workflow](../../.github/workflows/ci.yml) responde a pull request, push em `next` e `main` e execução manual. O cache de compilação usa `actions/cache`, a action do próprio GitHub (sem terceiros), fixada por SHA; a chave inclui o sistema, a versão do compilador e o `Cargo.lock`. Só os pushes em `next` e `main` salvam esse cache; os pull requests apenas o leem. Um push novo no mesmo pull request cancela a execução anterior. Os estudos de `tools/physics-spike` só rodam quando essa pasta ou o workflow mudam, ou na execução manual. Cada combinação publica seu próprio resultado, sem cancelar as demais quando uma falha. No pull request, abra **Checks** e selecione o job para consultar o comando e os logs. Os quatro jobs são obrigatórios em `next` e `main`, além do gate de integração da branch. Quando o diff contém exclusivamente Markdown de documentação inerte, os mesmos quatro checks validam o diff e UTF-8, sem instalar toolchain, compilar ou rodar Vulkan. Fora esse caso, código, assets, configuração, o guia consumido pelo teste de schema MCP, alterações no classificador e comparações incertas seguem a CI completa, salvo a regra da engine nova abaixo. A execução manual também roda todos os checks.

Em `next`, quando a mudança só toca `crates/`, `docs/`, `Cargo.lock` e Markdown inerte, a engine antiga (raiz, `importer` e `tools/mcp`) não é compilada nem testada. Os jobs Rust rodam formatação e testes dos pacotes de `crates/`, e o Clippy só no Ubuntu; o `Cargo.toml` da raiz entra nessa regra quando apenas acrescenta um perfil `profile.dev.package`; os dois jobs Vulkan abrem uma janela de verdade com a engine nova, e o Vulkan / wayland também roda os testes de imagem dela, que não abrem janela. Qualquer arquivo fora dessa lista, inclusive os dois arquivos de `docs/` lidos pelo teste de schema MCP, volta à CI completa. Pull requests e pushes em `main` sempre rodam tudo, exceto quando só há Markdown inerte. A regra está em [`ci/docs_only.py`](../../ci/docs_only.py), com testes ao lado.

| Job | O que verifica |
| --- | --- |
| Rust / windows-2025 | Rust estável no Windows, formatação, Clippy, build, testes e execução da CLI |
| Rust / ubuntu-24.04 | Mesmos comandos em Linux nativo |
| Vulkan / wayland | Weston headless sem DISPLAY, conexão Wayland nativa e captura |
| Vulkan / x11 | Xvfb sem WAYLAND_DISPLAY, conexão X11 e captura |

Para reproduzir os jobs gráficos em Linux, use a raiz do repositório e instale Node.js LTS 22 ou superior com npm conforme o [guia de instalação](instalacao.md). O script precisa de um diretório temporário privado e do display :91 livre para X11. Ele cria o diretório e encerra o servidor iniciado pelo teste.

```sh
sudo apt-get update
sudo apt-get install -y weston xvfb libasound2-dev libvulkan1 mesa-vulkan-drivers libxkbcommon-x11-0 libxrandr2 libxi6 libxcursor1
rustup target add --toolchain stable wasm32-unknown-unknown
cargo +stable build --locked
npm ci --prefix tools/mcp --ignore-scripts
sh ci/display.sh wayland
sh ci/display.sh x11
```

Com `window` no fim, como em `sh ci/display.sh x11 window`, o script testa só a engine nova e dispensa o Node.js e o build da antiga. Ele roda [`examples/window.rs`](../../crates/engine/examples/window.rs), que abre a janela, dá 30 passos e sai com erro se nenhum quadro foi apresentado. Antes, o script confere que o mesmo programa falha sem servidor de tela. O teste não confere os pixels da janela.

O [script](../../ci/display.sh) seleciona lavapipe, verifica o backend e a conexão efetiva e exige uma captura nova. A CI executa a cena da engine e verifica o tamanho do arquivo e amostras de cor do painel e da marca clara. Também verifica os dois objetos e o vão entre eles na cena fornecida por stdin. A matriz de abertura testa 641 × 480, 1280 × 720 e 1920 × 1080 na CLI. Ela confere proporções de cubo e malha, dimensões do PPM e visibilidade de objetos do projeto. O hash das capturas padrão serve para diagnóstico. Os jobs gráficos usam CPU e uma janela de tamanho fixo. O job Windows não testa a GPU. A cobertura de hardware AMD e NVIDIA permanece separada.

Os resultados atuais estão no [workflow de CI](../../.github/workflows/ci.yml). A cobertura gráfica em Linux usa renderização por software.

Os jobs Rust executam os verificadores `verify-projects.py`, `verify-physics.py` e `verify-systems.py` (com o executável correspondente), além de testes de papéis, paridade e schema MCP. A primeira prova copia o mesmo binário e os projetos Switches/Inspection para fora do checkout, verifica os três papéis, lotes de 1/2/60 ticks, revisão, reset, reabertura e rejeição de recurso alterado. Os jobs Vulkan também executam a opção `vulkan` desse script, com timeout de 180 segundos: dois rigs independentes, dois GLBs e geometria inline atravessam a antiga fronteira de slots, com comparação de capturas após reordenação. O stress de 100 mil instâncias permanece manual.

### Executar as rotas gráficas com testes já compilados

O caminho normal da CI usa Cargo e Git. Em um convidado Linux mínimo, também é possível fornecer `CRYLESS_SESSION_TEST` com o caminho absoluto do executável Linux do teste de integração session produzido por `cargo test --locked --no-run`. Sem checkout Git, informe `CRYLESS_REVISION` com os 40 dígitos hexadecimais do HEAD usado na preparação. Registre à parte as modificações locais. O script executa o teste ignorado desse binário e passa a revisão à demonstração. As verificações de pixels, display, SDK e reinício continuam ativas.

Mantenha `target/debug/cryless`, exemplos e ferramentas no ambiente de teste. Instale as dependências com `npm ci --prefix tools/mcp --ignore-scripts` na raiz. O harness de integração usa o caminho de CARGO_BIN_EXE_cryless incorporado ao compilar. Verifique se esse caminho aponta para o mesmo executável no convidado. Rode o teste sem display e depois cada comando `sh ci/display.sh wayland` e `sh ci/display.sh x11` em ambiente isolado. Compilar para Linux ou rodar apenas cargo check não substitui esses comandos.

## Sessão e pipes

A sintaxe é `cryless session --project ROOT --captures DIR [--backend vulkan|dx12]`. Argumentos inválidos retornam código 2 e JSON com `error.code = "invalid_config"`. Quando o consumidor fecha stdout antes da resposta, a CLI termina com código 1. Falha ao escrever os logs solicitados em stderr produz `log_io` em stdout se esse canal continuar aberto. Na sessão direta, EOF normal termina com código 0. Falha de leitura, escrita ou flush do transporte termina com código 1 e um diagnóstico em stderr quando disponível. Consulte o protocolo e os exemplos no [guia MCP](../referencia/mcp.md).
