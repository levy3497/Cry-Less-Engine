# Arquitetura

Um jogo é um programa Rust que usa a engine como biblioteca. Quem o escreve é um agente de IA, que o confere por texto pela ferramenta `cle`. O [ADR 0063](../decisoes/0063-rewrite-for-agents.md) registra essa decisão, as dependências e os limites conhecidos.

## Mapa do código

| Fronteira | Onde | Responsabilidade |
| --- | --- | --- |
| Mundo e jogo | `crates/engine/src/lib.rs`, `save.rs`, `random.rs`, `pause.rs` | entidades e componentes, passo fixo, pedidos em texto, jogo salvo, sorteio |
| Simulação | `physics.rs`, `navigation.rs`, `terrain.rs` | colisão, personagens, contatos, caminhos e terreno |
| Aparência | `render/`, `render.wgsl`, `model.rs`, `textures.rs`, `light.rs`, `text.rs` | cena, sombra, modelos, animação, luz e texto |
| Observação | `describe.rs` | o que a câmera vê e ouve, em texto, com avisos |
| Jogador | `input.rs`, `ui.rs`, `window.rs`, `audio.rs` | teclas, mouse, menus, janela e som |
| Ferramenta | `crates/tool` | servidor MCP e linha de comando: criar, rodar, olhar, testar e empacotar |
| Demo | `crates/demo` | jogo pequeno, usado também pelos testes da ferramenta |
| Verificação | `ci/`, `.github/` | janela real no Linux e escolha do que a CI roda |
| Prova de IA | `bench/` | pedidos de jogo com correção automática, para medir um agente |

## Fluxos

1. `Game` recebe os componentes do jogo, a montagem inicial e as funções de cada passo. `run` abre a janela ou, quando a ferramenta o inicia, responde a pedidos em JSON, um por linha.
2. Cada passo roda, nesta ordem: funções do jogo, caminhos, física, animação e som. São 60 por segundo, sem ler o relógio, então a mesma entrada dá o mesmo resultado.
3. A janela e a ferramenta alimentam o mesmo código de entrada. O que a ferramenta testa por texto é o que o jogador faz.
4. O desenho só lê o mundo. Sem janela, ele grava uma imagem quando pedida, e o resto funciona sem GPU nem dispositivo de som.
5. Depois de uma mudança no código, a ferramenta recompila e repete a entrada gravada até o mesmo ponto.

## Evolução

Uma regra específica de um jogo não entra na engine. Uma capacidade ausente é tratada como mudança geral, com critério de aceite. Os próximos passos estão no [roadmap](roadmap.md).
