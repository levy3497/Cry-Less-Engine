## Componentes, globais e mudanças

```rust
use cryless::{Game, Pos, Solid, World};
use serde::{Deserialize, Serialize};

#[derive(Clone, Serialize, Deserialize)]
struct Door;

#[derive(Clone, Default, Serialize, Deserialize)]
struct Score {
    opened: u32,
}

fn open(w: &mut World) {
    // Todos os que têm os dois componentes (de 2 a 4), na ordem de criação.
    for (id, _) in w.find::<(Door, Solid)>() {
        if w.just_pressed("e") {
            w.remove::<Solid>(id); // deixa de bloquear já neste passo
        }
    }
}

fn count(w: &mut World) {
    // Quem perdeu o `Solid` no passo anterior.
    for id in w.removed::<Solid>() {
        if w.has::<Door>(id) {
            let mut score: Score = w.global().unwrap_or_default();
            score.opened += 1;
            w.set_global(score); // um valor por tipo, para o jogo todo
        }
    }
}

fn game() -> Game {
    Game::new()
        .register::<Door>()
        .register::<Score>() // global também: aparece em `query` e é salvo
        .watch::<Solid>() // sem isso, `removed::<Solid>` para o jogo
        .setup(|w| {
            w.spawn((Door, Pos([0.0; 3]), Solid));
        })
        .tick(open)
        .tick(count)
}
```

- `query` responde `{"tick":1,"objects":[{"id":1,"Name":"a","Pos":[0,0,0]}],"globals":{}}`, com os globais pelo nome do tipo; um teste lê com `w.global()`.
- `set` também cria o componente que o objeto não tinha.
- `added`, `changed` e `removed` pedem `Game::watch`, e valem um passo: cada sistema vê cada mudança uma vez, no passo seguinte ao dela. `despawned` não pede nada.
- `changed` conta todo `set`, mesmo com valor igual, e inclui os novos. A engine só conta o que mudou de fato; o `Follow` de quem anda muda a cada passo.

## Tempo e fases

```rust
use cryless::{Game, Timer, World};
use serde::{Deserialize, Serialize};

#[derive(Clone, PartialEq, Serialize, Deserialize)]
enum Screen {
    Menu,
    Play,
    Paused,
}

#[derive(Clone, Serialize, Deserialize)]
struct Spawner(Timer);

fn menu(w: &mut World) {
    if w.just_pressed("enter") {
        w.go(Screen::Play); // vale a partir do próximo passo
    }
}

fn level(w: &mut World) {
    w.set_global(Spawner(Timer::every(2.0)));
}

fn play(w: &mut World) {
    if let Some(mut spawner) = w.global::<Spawner>() {
        if spawner.0.tick(w.delta()) {
            w.tell("deu o tempo"); // aparece em `events` de `step`
        }
        w.set_global(spawner);
    }
    if w.just_pressed("e") {
        w.set_time_scale(0.25); // câmera lenta; 1.0 volta ao normal
    }
    if w.just_pressed("escape") {
        w.pause(true);
        w.go(Screen::Paused);
    }
}

fn paused(w: &mut World) {
    if w.just_pressed("escape") {
        w.pause(false);
        w.go(Screen::Play);
    }
}

fn game() -> Game {
    Game::new()
        .register::<Spawner>()
        .state(Screen::Menu)
        .tick_in(Screen::Menu, menu)
        // Ao voltar da pausa entra de novo em `Play`: monte a fase ao sair do menu,
        // ou confira se já está montada.
        .on_enter(Screen::Play, |w| {
            if w.global::<Spawner>().is_none() {
                level(w);
            }
        })
        .tick_in(Screen::Play, play)
        .tick_in(Screen::Paused, paused)
}
```

- O estado é um `enum` seu. `global` lê, `is` compara, `go` troca quando o passo termina: a mesma tecla não vale duas vezes. É salvo e aparece em `query`, em `globals.Screen`.
- `tick_in(estado, f)` roda só naquele estado, e `on_enter(estado, f)` no primeiro passo dele. Para outra etapa, use `system_if(etapa, move |w| w.is(&estado), f)`.
- `delta` são os segundos de jogo do passo: 1/60, menos em câmera lenta e zero em pausa. Use-o em tudo que anda sozinho.
- `set_time_scale` deixa lentas a física, as rotas e a animação, de 0.01 a 1. Sons, menus e a contagem de passos não mudam.
- `Timer::once` acaba uma vez (`finished`), `Timer::every` repete. Guarde-o em um componente ou global.

## Ritmo do quadro

`w.frame_stats()` conta o último quadro da janela: `seconds` (tempo real, com a espera da tela), `draws`, `objects`, `culled`. Serve só para escolher qualidade visual:

```rust
use cryless::World;

/// Metade das faíscas quando o quadro passa de 1/50 de segundo.
fn sparks(w: &World) -> usize {
    if w.frame_stats().seconds > 0.02 { 20 } else { 40 }
}
```

Nunca use em regra, estado salvo ou sorteio: o tempo real muda de uma vez para outra. Em teste e sem janela tudo vale zero; para medir aí, use `draw_time`.

## Mundo grande: regiões

Para o que está em memória não crescer com o mapa, declare pedaços do mundo. A engine constrói o pedaço quando `camera.target` chega a `radius` metros do centro e o apaga quando passa de 1,25 vezes isso, soltando os modelos que só ele pediu.

```rust
use cryless::{Game, Pos, World};

fn game() -> Game {
    Game::new().region("vila", [200.0, 0.0, 0.0], 80.0, vila)
}

fn vila(w: &mut World) {
    let house = w.model_file("house.glb");
    w.spawn((Pos([200.0, 0.0, 0.0]), house));
}
```

- Apagado ou salvo, o pedaço volta como `vila` o constrói: guarde num global o que o jogador mudou e leia ali.
- `w.remove::<Region>(id)` tira um objeto do pedaço, para ele ficar. Se ele usa modelo, peça o arquivo no `setup`.
- Modelo cujo `Model` só está num global ou numa variável não conta como em uso: peça de novo por `model_file` ao usar.
