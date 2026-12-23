# Instalação

A engine é compilada a partir do código-fonte, no Windows ou no Linux.

## 1. Preparar o ambiente

Instale [Git](https://git-scm.com/downloads) e [Rust estável pelo rustup](https://rustup.rs/). Para abrir a janela, use um desktop com drivers Vulkan ou, no Windows, D3D12.

**Windows:** instale o [Visual Studio Build Tools](https://visualstudio.microsoft.com/downloads/) com a carga de trabalho *Desenvolvimento para desktop com C++* e o Windows SDK. Use a opção MSVC do Rust e abra um terminal novo.

**Linux:** no Ubuntu 24.04, instale o compilador e as bibliotecas de janela, som e Vulkan. Para outra distribuição, procure os pacotes equivalentes.

```sh
sudo apt update
sudo apt install git build-essential libasound2-dev libwayland-client0 libxkbcommon0 libxkbcommon-x11-0 libx11-6 libx11-xcb1 libxi6 libxrandr2 libxcursor1 libvulkan1
```

O carregador Vulkan precisa do driver que a distribuição indica para a sua GPU.

## 2. Baixar e jogar a demo

```sh
git clone --branch next https://github.com/levy3497/Cry-Less-Engine.git
cd Cry-Less-Engine
cargo run --locked -p cle-demo
```

A primeira compilação baixa as dependências. WASD anda, espaço pula e Esc abre o menu de pausa. Sem `--branch next`, o clone usa `main`, a linha de marcos.

## 3. Conectar o agente

```sh
cargo build --locked -p cle
```

O executável fica em `target/debug/cle` (`cle.exe` no Windows). Sem argumentos, ele é um servidor MCP por **stdio**. No seu cliente de IA, cadastre um servidor local chamado `cle`, com o caminho completo desse executável como comando e nenhum argumento. O cliente inicia o processo quando precisa; não há porta nem chave. No Linux, passe também as variáveis da sessão gráfica se quiser que o jogo abra uma janela.

O caminho identifica a sua máquina: não publique essa configuração.

## 4. Criar um jogo

Peça ao agente para usar a ferramenta `new`, ou crie pela linha de comando:

```sh
cargo run --locked -p cle -- new ../meu-jogo
```

O jogo criado aponta para esta pasta da engine, então não a mova depois. O [guia do `cle`](../../crates/tool/README.md) explica o ciclo de trabalho, as ferramentas e os testes.

## Se algo der errado

| Sintoma | Como resolver |
| --- | --- |
| Comando não encontrado | Reabra o terminal e confira `cargo --version`. |
| Erro de linker | Confira as ferramentas C++ e o SDK no Windows, ou `build-essential` no Linux. |
| `no window system` ou falha ao criar a janela | Rode num desktop gráfico. No Linux, confira `WAYLAND_DISPLAY` ou `DISPLAY`. |
| `no GPU adapter` | Instale o driver gráfico da sua placa. |
| Nenhuma ferramenta no cliente | Confira se ele aceita servidores locais por stdio e se o caminho do executável está completo. |

Para atualizar, feche o servidor, rode `git pull --ff-only`, compile de novo e reconecte o cliente.
