# `cle`: guia para a IA que programa o jogo

O jogo é um programa Rust que usa a engine como biblioteca. O `cle` compila, roda e confere o jogo por texto. Sem argumentos ele é um servidor MCP.

## O ciclo

1. `new` cria o jogo e `start` o abre do início, sem janela.
2. Mude `src/main.rs` e chame `reload`: ele recompila e volta ao mesmo ponto, com a mesma entrada.
3. Valor se acha ao vivo, sem compilar: veja "Ajustar ao vivo". Olhe com `describe` ou `query`. Use `shot` só quando a dúvida for de aparência.
4. Escreva o que deve acontecer em `src/tests.rs` e rode `test`.
5. `pack` gera o que vai para o jogador.

## Ferramentas

| Ferramenta | O que faz |
| --- | --- |
| `new` | cria um jogo mínimo numa pasta nova ou vazia |
| `start` | compila e roda o jogo desde o primeiro passo; `build_s` diz quantos segundos a compilação levou |
| `reload` | recompila e repete a entrada até o mesmo ponto, e diz em `build_s` o tempo da compilação; se não compilar, o jogo anterior continua |
| `input` | define as teclas e os botões segurados, move o mouse e digita texto |
| `click` | clica num botão ou item de menu pelo rótulo, esperando ele aparecer |
| `step` | avança passos fixos, 60 por segundo, e conta em `events` o que aconteceu: batidas (`hit`, com o impulso), quem entrou (`enter`) e saiu (`leave`) de um `Sensor` e o que o jogo disser com `World::tell`. Guarda os 64 mais novos. Com `until` para antes, quando vem (`porta.Door.open=true`, `heroi.Pos.1<0`, `hit` ou o texto de um `tell`), e responde `reached`; com `watch` (`["heroi.Pos"]`) lista em `watched` cada mudança |
| `profile` | anda `n` passos e diz em ms o tempo do passo, de cada etapa e de um quadro |
| `describe` | diz em texto o que a câmera vê, o que mudou, os menus, quais sons tocam e os valores atuais de `camera`, `sky`, `shadows` e `passes` |
| `query` | lê os objetos e seus componentes registrados |
| `set` | muda uma peça com o jogo rodando: `name` ou `id`, `field` (`"Pos"`, `"Pos.1"`) e `value`. O código não muda: `reload` repete e avisa (`live_changes`), `start` esquece. Os testes não veem. Sem `name` nem `id` muda o mundo: veja "Ajustar ao vivo" |
| `spawn`, `despawn` | cria (do zero ou `copy` de outro) e apaga objetos com o jogo rodando. Como `set`: o `reload` repete, o código não muda |
| `keep`, `back` | `keep` guarda este ponto com um nome (em `states/` do jogo); `back` volta a ele, ou a um `tick` anterior, repetindo a mesma entrada. Para comparar dois caminhos: `keep`, tente um, `keep`, `back` |
| `files` | lê de novo os arquivos de `resources/` que mudaram, com o jogo rodando, e os shaders da engine |
| `shot` | devolve a imagem atual. `lines` desenha colisores, caminhos e as linhas de `World::line`; `name` ou `id` mostra só aquele objeto, de perto; `eye` e `target` movem a câmera só nesta imagem |
| `compare` | uma imagem de cada variação (até 8) num pedido só; cada uma é uma lista de `set` que vale só na imagem dela |
| `test` | roda os testes do jogo (`cargo test`) e diz o que falhou |
| `pack` | compila para lançamento e grava `dist/NOME/` e `dist/NOME.zip` |

Pela linha de comando: `cle guide [PÁGINA]`, `cle new PASTA`, `cle test [PASTA]` e `cle pack [PASTA]`, na pasta atual por padrão. `cle profile PASTA n=120` mede em release. `cle describe PASTA` e `cle shot PASTA a.png` abrem o jogo, fazem na ordem `step=60`, `click=Jogar`, `set=heroi.Pos=[1,0,2]`, `set=sky.bloom=1` e `held=w,d` e olham, com `visible=true`, `map=true`, `lines=true`, `name=x`, `eye=0,9,-9`, `target=0,0,0`.

## Ajustar ao vivo

Compilar é a parte lenta. Junte o que precisa dela e faça o resto com o jogo aberto:

| Sem compilar | Pede `reload` |
| --- | --- |
| criar, copiar e apagar objetos (`spawn`, `despawn`) | regra, sistema ou componente novo |
| valor de componente registrado, céu, câmera, sombra e efeito (`set`, `compare`) | feature nova no `Cargo.toml` |
| arquivos de `resources/` pedidos com `model_file` ou `sound_file` (`files`) | arquivo posto com `include_bytes!` |

Quem mexe na engine também acerta os shaders dela (`crates/engine/src/*.wgsl`) assim: salve, chame `files` e olhe. O erro do shader vem em `failed` e o de antes continua. Mudar o que o shader recebe (`@binding`, `struct` preenchida pelo Rust) pede `reload`.

O que se faz ao vivo não vai para o código. Para guardar:

1. Dê `Name` a cada objeto que criar: o `id` pode mudar quando o código muda.
2. Chame `reload`: `live_changes` traz, em ordem, todo `set`, `spawn` e `despawn` feito.
3. Escreva o resultado no `main.rs`: de cada campo vale o último valor; o que foi criado e depois apagado não entra; um `copy` vira o objeto inteiro (leia-o com `query`).
4. Chame `start`, não `reload`, que repetiria tudo por cima do código novo. Compare `describe` e `query` com o que havia antes.

### O mundo

`set` sem `name` nem `id` muda o mundo com o jogo rodando, e o `shot` seguinte já mostra:

- `field`: `sky`, `camera`, `shadows`, `passes` ou uma parte, com os nomes do Rust: `sky.bloom`, `sky.fog.end`, `sky.sun.1`, `camera.eye`. Um campo inteiro (`sky.fog`) pede todas as partes.
- `describe` mostra os valores atuais com esses mesmos nomes: leia, mude e confira sem imagem.
- A resposta traz `was` e `now`; para desfazer, mande o `was`.
- Nome ou valor errado: vem o erro e nada muda. O que ficou ligado sem mudar nada vem em `warnings` (`effects_off`, `no_effect`), com o que falta.
- `passes` recebe a lista de passes de tela (veja a página `visual`): `[{"code": "fn effect(uv: vec2f) -> vec3f { ... }"}]`. Se um não compilar, a resposta traz o erro com a linha, e a lista de antes continua. `[]` tira todos; `passes.0.values` muda só os números.
- Se o código do jogo escreve no mesmo campo num `tick`, ele vence: `step` diz uma vez em `overwritten` o que foi posto (`set`) e o que ficou (`now`). Mude então o código.
- Para escolher entre valores, `compare`: `variations` é uma lista de listas de `set`, `[[{"field":CAMPO,"value":A}], [{"field":CAMPO,"value":B}]]`, e uma variação pode mudar vários campos. Vai com `eye`, `target`, `name` e `lines` do `shot`. O jogo fica como estava, e `reload` não repete nada disso. O texto de cada imagem diz `changed` (% dos pixels que mudaram) e `mean` (cor média, antes e depois): 0 em `changed` é mudança que não aparece.
- `keep`, `back` e `reload` repetem a mudança. `World::save` guarda o valor do momento, menos os `passes`; carregar um save traz o dele, e `step` avisa.

## Registro e linhas de ajuda

`w.log(Level::Warn, "sem chave")` anota com a origem (arquivo e linha): sai no stderr e em `events` de `step`. `w.line(de, ate, cor)` desenha um raio por um passo, só no `shot` com `lines`.

## Pausa, saída e opções

- `World::pause(true)` para a física, as rotas, a animação e os sons. As funções do jogo continuam, para o menu funcionar; as que movem coisas ou leem a entrada do jogo entram com `tick_unpaused` ou num estado (`tick_in`), e relógio soma `w.delta()`.
- Esc é uma tecla comum, que também solta o cursor preso. Quem fecha o jogo é `World::quit()` (vale no fim do passo) ou o botão da janela: dê sempre ao jogador um jeito de sair.
- `set_master_volume` e `set_fullscreen` servem à tela de opções; `master_volume` e `fullscreen` leem.
- Um jogo salvo não guarda nada disso. Ao carregar pelo menu de pausa, chame também `pause(false)`.

## Testes

Em Rust, no projeto do jogo: `#[cfg(test)] mod tests;` em `src/main.rs`, uma `fn game() -> Game` que o `main` também usa, e `src/tests.rs`:

```rust,ignore
use cryless::{Play, Pos, play};

/// Um começo comum é uma função.
fn level_two(p: &mut Play) {
    p.click("Jogar"); // item de menu pelo rótulo
    p.world().set_global(Level(2)); // mude o que quiser
    p.step(1);
}

#[test]
fn the_door_opens() {
    play(crate::game, |p| {
        level_two(p);
        p.hold(&["w"]); // teclas e botões segurados; `&[]` solta
        p.until("a porta abrir", 600, |p| p.get::<Door>("door").open);
        p.press("e");
        assert_eq!(p.played("latch"), 1);
        let save = p.save();
        p.hold(&[]);
        p.step(60);
        p.load(&save);
        assert!(p.get::<Pos>("player").0[2] > 3.0);
    });
}
```

- `play` roda o roteiro duas vezes, sem janela e sem tocar nos arquivos do jogador. Se o estado diferir depois de algum passo, reprova: tire do jogo o relógio e a ordem de `HashMap`, e sorteie com `World::random`.
- `world()` lê e muda o mundo (`go` vale no passo seguinte); `id(nome)` e `get::<T>(nome)` acham pelo `Name`; `query()` traz `paused`, `quit` e `window`.
- `step(n)`, `hold`, `press` (2 passos), `cursor`, `moved`, `wheel`, `text`, `click(rótulo)`, `shows(texto de menu)` e `events()`. `cursor` vai de 0 a 1 (também em `input` e `World`), não são pixels. `shows` só vê widgets, não o `Painter`.
- `until(o_que, limite, |p| ...)` avança até dar verdadeiro e reprova dizendo o que faltou. A função pode apertar teclas: "ande até" e "mire em" são do jogo.
- Som: `w.name_sound(&sound, "latch")` dá o nome (o de `sound_file` já é o do arquivo); `played` conta as vezes, `playing` dá o volume.
- `save()` e `load(&bytes)` pedem `Game::saves`; `saved("slot-1")` são os bytes que o jogo gravou. `include_bytes!` de um save começa dali.

## Pacote

- O pacote leva o executável, `THIRD-PARTY.txt` e os arquivos `LICENSE*` do projeto. Vai junto a pasta `resources/`, se houver; o resto precisa estar no executável, com `include_bytes!`.
- `pack` recusa um executável com caminho deste computador.
- `Cargo.toml` aponta para a pasta da engine neste computador. Troque o caminho se mover a engine.
