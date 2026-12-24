# `cle`: guia para a IA que programa o jogo

O jogo é um programa Rust que usa a engine como biblioteca. O `cle` compila, roda e confere o jogo por texto. Sem argumentos ele é um servidor MCP.

## O ciclo

1. `new` cria o jogo e `start` o abre do início, sem janela.
2. Mude `src/main.rs` e chame `reload`: ele recompila e volta ao mesmo ponto, com a mesma entrada.
3. Olhe com `describe` ou `query`. Use `shot` só quando a dúvida for de aparência.
4. Escreva o que deve acontecer em `tests/*.toml` e rode `test`.
5. `pack` gera o que vai para o jogador.

## Ferramentas

| Ferramenta | O que faz |
| --- | --- |
| `guide` | devolve este guia e a API da engine, com exemplos |
| `new` | cria um jogo mínimo numa pasta nova ou vazia |
| `start` | compila e roda o jogo desde o primeiro passo |
| `reload` | recompila e repete a entrada até o mesmo ponto; se não compilar, o jogo anterior continua |
| `input` | define as teclas e os botões segurados, move o mouse e digita texto |
| `step` | avança passos fixos, 60 por segundo, e conta em `events` o que aconteceu: batidas (`hit`, com o impulso), quem entrou (`enter`) e saiu (`leave`) de um `Sensor` e o que o jogo disser com `World::tell`. Guarda os 64 mais novos |
| `describe` | diz em texto o que a câmera vê, o que mudou, os menus e quais sons tocam |
| `query` | lê os objetos e seus componentes registrados |
| `set` | muda uma peça com o jogo rodando: `name` ou `id`, `field` (`"Walker.speed"`, `"Pos.1"`, `"Pos"`) e `value`. O código não muda: `reload` repete e avisa (`live_changes`), `start` esquece. Casos não usam |
| `files` | lê de novo os arquivos de `resources/` que mudaram, com o jogo rodando. Casos não usam |
| `shot` | devolve a imagem atual. `lines` desenha colisores, caminhos e as linhas de `World::line`; `name` ou `id` mostra só aquele objeto, de perto |
| `test` | roda os casos de `tests/*.toml` e diz qual condição falhou |
| `pack` | compila para lançamento e grava `dist/NOME/` e `dist/NOME.zip` |

Pela linha de comando: `cle guide`, `cle new PASTA`, `cle test [PASTA]` e `cle pack [PASTA]`. Sem pasta, vale a atual.

## Registro e linhas de ajuda

`w.log(Level::Warn, "sem chave")` anota com a origem (arquivo e linha): sai no stderr e em `events` de `step`, como `{"log":"warn","at":"src/main.rs:12","text":"sem chave"}`. `w.line(de, ate, cor)` desenha um raio por um passo, só no `shot` com `lines`.

## Avisos do `describe`

A lista `warnings` diz o que parece errado agora. Cada item tem um `code`:

| `code` | O que quer dizer |
| --- | --- |
| `left_world` | um `Body` saiu do mundo e foi desligado |
| `walker_off_camera` | um `Walker` está fora do quadro ou atrás da câmera |
| `overlap` | os dois objetos de `ids` estão um dentro do outro, `depth` metros. Um deles tem de ser `Body` ou `Walker`; `Sensor` não conta. Olhe antes do primeiro passo, quando mais de 1 cm já conta: depois a física separa os corpos, e só aparece o que passa de 20 cm |
| `text_overlap`, `text_shrunk`, `text_not_drawable` | textos um sobre o outro, texto reduzido para caber, letra que a fonte não tem |
| `model_ignored` | o arquivo do modelo tem recursos que a engine não mostra. Sai uma vez por modelo carregado; `model` é a posição dele em `models` de `query` |
| `no_color` | o objeto não tem `Color` |
| `no_position`, `no_collider` | falta `Pos`, ou `Collider` em quem tem física |
| `no_role` | `Collider` sem `Body`, `Walker`, `Solid` ou `Sensor` |
| `no_solid` | `Carry` sem `Solid` |
| `mesh_body` | `Collider` de malha em `Body` ou `Walker` |
| `bad_gravity` | `gravity` do mundo com número que não serve |
| `no_owner`, `attach_cycle`, `attached_physics` | `Attach` a um objeto que não existe, em círculo, ou em quem tem `Body` ou `Walker` |
| `bad_value` | número que não serve: massa ou tamanho 0 ou negativo, `NaN`. O objeto fica fora da física, ou o `Walker` não anda |
| `conflict` | duas peças que brigam em `parts`; vale a de `used` |
| `tilted_walker` | `Walker` com `Rotation` em X ou Z: a forma fica deitada |
| `no_walker`, `no_path` | `Follow` sem `Walker`, ou sem caminho |
| `no_light`, `light_off` | nada ilumina a cena; `Light` com `range` 0 |
| `bad_camera` | sem câmera (`fov_degrees` e `span` 0, como o mundo nasce), abertura fora de 0 a 180 ou `span` negativo |
| `text_off_screen` | posição de texto fora de 0 a 1 |
| `no_clip`, `no_model` | clipe que o modelo não tem (`has` lista os que há); `asset` inválido |
| `color_ignored` | `Color` não pinta `Model` |
| `not_registered` | componente sem `register`: some de `query` e do jogo salvo |

Em `describe`, um objeto com `hidden_by` tem o centro atrás de outro, mesmo com `view` `inside`. Só conta o que tem colisão.

Em `model_ignored`, `ignored` traz `normal_map`, `occlusion_map`, `emission`, `metalness`, `roughness`, `half_transparency` (recortada no meio), `second_uv`, `nearest_filter`, `morph_targets`, `more_than_4_joints`, `cubic_spline` (tocada em linha reta), `cameras` ou o nome de uma extensão glTF. Para brilho e luz própria, use o componente `Material`.

## Pausa, saída e opções

- `World::pause(true)` para a física, as rotas, a animação e os sons. As funções do jogo continuam, para o menu funcionar; as que movem coisas devem ficar em um estado (`Game::tick_in`, no guia) ou perguntar `paused()` antes.
- Esc é uma tecla comum, que também solta o cursor preso. Quem fecha o jogo é `World::quit()` ou o botão da janela: dê sempre ao jogador um jeito de sair.
- `set_master_volume` e `set_fullscreen` servem à tela de opções; `master_volume` e `fullscreen` leem.
- `query` mostra `paused`, `quit`, `volume` e `window.fullscreen`. Sem janela, `quit` só aparece ali e os passos continuam.
- Um jogo salvo não guarda nada disso. Ao carregar pelo menu de pausa, chame também `pause(false)`.

## Casos

```toml
[[case]]
name = "w anda para a frente"
steps = [{ held = ["w"], n = 60 }, { n = 30 }]
expect = [
    { object = "player", field = "Pos.2", above = 2.5, below = 3.5 },
    { object = "player", field = "Walker.grounded", is = true },
    { object = "gate", count = 0 },
]
```

- `held` são as teclas e os botões do mouse (`mouse1`, `mouse2`, `mouse3`) e vale só naquele item. `n` é o número de passos fixos.
- `moved`, `cursor` e `wheel` mexem o mouse, como em `input`. `moved` e `wheel` valem só no primeiro passo do item.
- `text` digita no campo de menu que tem o foco. Enter, Tab e Backspace são teclas e vão em `held`.
- `click` aperta e solta o item de menu com esse rótulo, no lugar onde ele está; gasta 2 passos, contados em `n`. Avance uns 3 passos antes, para o menu novo se medir. Reprova se não houver exatamente um item, se ele estiver desligado ou fora da tela.
- `object` é o `Name`. `field` é o componente e o que há dentro dele, como em `query`. Vale para todos os objetos com esse nome.
- Compare com `is`, `above` ou `below`, ou conte com `count`.
- Só com `field`, a condição é sobre o jogo: `paused`, `quit`, `volume`, `tick`, `window.fullscreen` e o resto do que `query` devolve.
- `menu` é o rótulo de um item de `ui`, ou o texto de um `Label`; `role` é o tipo dele. Use um dos dois ou ambos, com `count` ou com `field`: `value`, `label`, `role`, `disabled`.
- `sound` é o número do som, pela ordem em que o jogo os carregou, a partir de 0. Vale para cada vez que ele toca ou acabou de tocar, como em `sounds` de `describe`; `volume` só existe enquanto toca.

```toml
[[case]]
name = "o botão continua o jogo"
steps = [{ held = ["escape"], n = 3 }, { click = "Continuar", n = 2 }]
expect = [
    { field = "paused", is = false },
    { menu = "Continuar", count = 0 },
    { role = "ProgressIndicator", field = "value", above = 50 },
    { sound = 0, field = "volume", above = 0 },
]
```

- Cada caso começa de um jogo novo e roda duas vezes. Se o estado final mudar, ele reprova: tire do jogo o relógio e a ordem de `HashMap`, e sorteie com `World::random`, que repete os mesmos números.

## Menus

O jogo usa os widgets do [`egui`](https://docs.rs/egui/0.38.1), que a engine reexporta. Eles são refeitos em todo passo, dentro de um `tick`:

```rust
use cryless::{World, egui};

fn menu(w: &mut World) {
    let ui = w.ui();
    egui::Window::new("Pausa").show(&ui, |ui| {
        if ui.button("Jogar").clicked() { /* ... */ }
    });
}
```

- Os menus aparecem na janela e no `shot`, por cima da cena e dos `Text`.
- `describe` lista os widgets do último passo em `ui`: `{"role":"Button","label":"Jogar","rect":[x,y,largura,altura]}`, em pixels de `frame`. Texto digitado, caixa marcada e número de barra vêm em `value`; o texto de um `Label` também. `disabled` marca o que não aceita clique. Um item rolado para fora da área visível pode aparecer com o retângulo de onde estaria.
- Uma janela nova leva um ou dois passos para se medir. Avance antes de ler o retângulo.
- Para clicar, divida o centro do retângulo pelo tamanho de `frame`: `input` com `cursor` e `held = ["mouse1"]`, `step`, `input` com `held = []` e `step`. O clique vale ao soltar, em até 0,8 s. Num caso, use `click`.
- A tela tem sempre 540 pontos de altura, em qualquer janela.
- O jogo também recebe as teclas e o mouse. Antes de usá-los, pergunte se o menu os quer, depois de mostrar o menu no mesmo passo: `ui.is_pointer_over_egui() || ui.egui_is_using_pointer()` para o mouse e `ui.egui_wants_keyboard_input()` para o teclado.
- Um cursor preso não chega aos menus, e o clique depois do Esc o prende de novo. Chame `w.capture_cursor(false)` enquanto o menu estiver aberto.

## Pacote

- O pacote leva o executável, `THIRD-PARTY.txt` e os arquivos `LICENSE*` do projeto. Vai junto a pasta `resources/`, se houver; o resto precisa estar no executável, com `include_bytes!`.
- `pack` recusa um executável que contenha um caminho deste computador.
- `Cargo.toml` aponta para a pasta da engine neste computador. Troque o caminho se mover a engine.
