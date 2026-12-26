# Desenvolvimento

O workspace tem três pacotes: a biblioteca em `crates/engine`, a ferramenta `cle` em `crates/tool` e a demo em `crates/demo`. O [experimento gráfico histórico](../historico/prototipos/wgpu-window/README.md) tem manifesto e lockfile próprios e fica fora do workspace.

## Preparação

Siga a [instalação](instalacao.md) e, na raiz do repositório:

```sh
rustup component add rustfmt clippy
cargo fmt --all --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
cargo test --workspace --locked -- --ignored
```

A última linha roda os testes de imagem. Eles não abrem janela, mas precisam de uma GPU ou de um driver Vulkan por software. O teste do ciclo da ferramenta cria, compila e empacota um jogo inteiro, então demora. `WORLDS=300` aumenta a quantidade de mapas aleatórios nos testes de navegação.

Todo teste novo deve pegar um defeito plantado: quebre o código de propósito, veja o teste falhar e desfaça.

## Integração contínua

O [workflow](../../.github/workflows/ci.yml) responde a pull request, push em `next` e `main` e execução manual. Os jobs Rust e Vulkan são obrigatórios nas duas linhas, além do gate de integração da branch; o `Game / windows-2025` não trava o merge, então confira o resultado dele.

| Job | O que verifica |
| --- | --- |
| Rust / ubuntu-24.04 | formatação, Clippy, testes de unidade e exemplos do guia |
| Rust / windows-2025 | formatação e testes de unidade; o Clippy só roda aqui quando o alvo é a `main` |
| Vulkan / wayland | janela real no Weston e testes de imagem |
| Vulkan / x11 | janela real no Xvfb e o teste que cria, confere e empacota um jogo |
| Game / windows-2025 | esse mesmo teste no Windows; num pull request para `next`, só quando mudam a ferramenta, a demo, as dependências ou o workflow |

A [prova de IA](../../bench/README.md) tem um workflow próprio, que não trava o merge.

O cache de compilação usa `actions/cache`, fixada por SHA; a chave inclui o sistema, a versão do compilador e o `Cargo.lock`. Só os pushes em `next` e `main` o salvam. Um push novo no mesmo pull request cancela a execução anterior, e uma falha não cancela os outros jobs.

Quando a mudança só toca Markdown de documentação inerte, os mesmos jobs validam o diff e o UTF-8, sem compilar. Qualquer outro arquivo, uma alteração no classificador ou uma comparação incerta segue a CI completa. A regra está em [`ci/docs_only.py`](../../ci/docs_only.py), com testes ao lado.

### Janela real no Linux

```sh
sudo apt-get install -y weston xvfb libasound2-dev libvulkan1 mesa-vulkan-drivers libxkbcommon-x11-0 libxrandr2 libxi6 libxcursor1
sh ci/display.sh wayland
sh ci/display.sh x11
```

O [script](../../ci/display.sh) usa o lavapipe, um Vulkan por software, e roda [`examples/window.rs`](../../crates/engine/examples/window.rs), que abre a janela, dá 30 passos e sai com erro se nenhum quadro foi apresentado. Antes, confere que o mesmo programa falha sem servidor de tela. Para o X11, o display `:91` precisa estar livre. O teste não confere os pixels da janela, e nenhum job cobre uma GPU física.
