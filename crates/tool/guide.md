# API da engine

O jogo usa só o crate `cryless`. Os exemplos abaixo compilam; mostram a API; a aparência é do seu jogo. Para detalhes de um tipo, leia os comentários em `crates/engine/src`, na pasta que o `Cargo.toml` do jogo aponta.

Medidas: metros, segundos, quilos e graus. Y é para cima. Posições, cores e velocidades são `[f32; 3]`; cores vão de 0 a 1. Um passo é 1/60 de segundo, sempre.

## Jogo e mundo

```rust,no_run
use cryless::{Camera, Collider, Color, Game, Id, Name, Pos, Rotation, Shape, Sky, Solid, World};
use serde::{Deserialize, Serialize};

/// Um componente do jogo: qualquer tipo com estes quatro `derive`.
#[derive(Clone, Default, Serialize, Deserialize)]
struct Coin {
    value: u32,
}

fn setup(w: &mut World) {
    // Sem câmera, luz e sombra a tela é preta.
    w.camera = Camera::perspective(50.0);
    w.sky = Sky::day(); // fundo escuro; céu claro: mude `sky.background`
    w.shadows = 60.0; // alcance em metros; 0 desliga
    w.detail = 200.0; // modelo pequeno na tela perde triângulos; 0 nunca
    w.camera.eye = [0.0, 8.0, -10.0];
    w.camera.target = [0.0, 0.0, 0.0];
    w.gravity = [0.0, -9.8, 0.0]; // sem esta linha nada cai
    w.multithread = true; // todos os núcleos
    w.light_crowd = true; // multidão: `Walker`s só se afastam, muito mais leve
    let floor = Shape::Box([20.0, 1.0, 20.0]); // medidas inteiras, em volta de `Pos`
    w.spawn((Name("floor".into()), Pos([0.0, -0.5, 0.0]), floor, Collider::from(floor), Color([0.4; 3]), Solid));
    let shape = Shape::Sphere(0.3);
    w.spawn((Name("coin".into()), Coin { value: 5 }, Pos([2.0, 0.3, 0.0]), shape, Color([1.0, 0.8, 0.1])));
}

fn spin(w: &mut World) {
    // `each` devolve cópias, na ordem de criação; `set` grava de volta.
    for (id, _) in w.each::<Coin>() {
        let Rotation([x, y, z]) = w.get(id).unwrap_or_default();
        w.set(id, Rotation([x, y + 3.0, z]));
    }
}

fn collect(w: &mut World, coin: Id) -> u32 {
    let Some(Coin { value }) = w.get(coin) else { return 0 };
    w.despawn(coin); // dali em diante `get` devolve None e `set`, false
    value
}

fn main() {
    Game::new()
        .title("Moedas")
        .window_size(1280, 720)
        .register::<Coin>() // para aparecer em `query` e ser salvo
        .setup(setup)
        .tick(spin) // uma vez por passo, na ordem em que foram postos
        .run();
}
```

- Em cada passo rodam as funções de `tick`, depois as rotas, a física e a animação. O que o jogo lê da física é do passo anterior.
- Guarde o estado do jogo em componentes; o que é único, como o placar, em um global. Variável capturada por um `tick` não é salva nem aparece em `query`.
- Sorteio: `w.random(1..=6)`, `w.random(-1.0..1.0)`, `w.chance(0.2)`, `w.pick(&lista)` e `w.seed(7)`. Repete os mesmos números a cada execução.

### Módulos e etapas

Um módulo é uma função que recebe o `Game` e o devolve: `Game::new().with(combate)`. As da engine são features do `cryless` no `Cargo.toml`; `Game::new()` põe as ligadas e `Game::empty()`, nenhuma. **Jogo novo vem só com `drawing`**: ligue o que usar, porque o resto pesa na compilação.

Features: `drawing` (`describe`, `shot`, `Model`, `Light`, `Material`, `Terrain`), `ui` (`Text` e menus), `models` (`.glb`), `physics` (`Solid`, `Body`, `Walker`, `Collider`, `Sensor`), `physics-multicore` (muitos `Body` em todos os núcleos), `paths` (`Follow`, liga `physics`), `sound`, `animation`, `attach`, `gamepad`.

- `.system(cle::Stage::After, f)` roda em uma etapa: `Input`, `Game` (a dos `tick`), `Paths`, `Physics`, `After`, `Animation`, `Sound`. Dentro da etapa vale a ordem em que entrou.
- `.system_if(etapa, condição, f)` só roda quando `condição(&World)` diz que sim, perguntada na hora.
- `.op(nome, f)` cria um pedido do `cle`, `.on_query(f)` acrescenta à resposta de `query` `.on_load(f)` roda depois de carregar um jogo salvo e `.on_warn(f)` acrescenta avisos (objetos com `code`) ao `describe`.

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
            w.tell("mais um inimigo");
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

## Entrada e câmera

```rust
use cryless::{Id, Pos, Walker, World};

fn control(w: &mut World, player: Id) {
    let axis = |plus, minus| f32::from(w.pressed(plus)) - f32::from(w.pressed(minus));
    // A câmera olha para +Z, então a direita da tela é -X.
    let (x, z) = (axis("a", "d"), axis("w", "s"));
    let Some(mut walker) = w.get::<Walker>(player) else { return };
    walker.velocity = [x * 4.0, walker.velocity[1], z * 4.0];
    if w.just_pressed("space") && walker.grounded {
        walker.velocity[1] = 5.0;
    }
    w.set(player, walker);
    if let Some(Pos([x, y, z])) = w.get(player) {
        w.camera.eye = [x, y + 6.0, z - 8.0];
        w.camera.target = [x, y, z];
    }
}

/// O que está sob o cursor quando o jogador clica.
fn clicked(w: &World) -> Option<Id> {
    let (from, to) = w.camera_ray(w.cursor()); // inverso: `screen_point`
    w.just_pressed("mouse1").then(|| w.ray(from, to, None))?.map(|hit| hit.id)
}
```

- Nomes: letras e números, `space`, `enter`, `escape`, `tab`, `backspace`, `delete`, `home`, `end`, `shift`, `control`, `alt`, `insert`, `pageup`, `pagedown`, `f1` a `f12`, `up`, `down`, `left`, `right`, `mouse1` (esquerdo), `mouse2` (direito), `mouse3` (meio), `mouse4` e `mouse5` (laterais). Outras não chegam.
- `click("nome")` também clica num objeto da cena.
- O nome é a letra sem Shift. Para andar, use `at:w`, `at:a`, `at:s`, `at:d` (posição no teclado americano).
- `w.just_released(nome)` diz que soltou (arco). `w.presses()` lista o apertado neste passo, para trocar teclas.
- `w.set_cursor_shape(Cursor::Hand)`: `Arrow`, `Hand`, `Crosshair`, `Text`, `Move`, `Hidden`. Imagem própria: `w.set_cursor_image(png, [x, y])`, onde `[x, y]` é o pixel que aponta.
- Controle: `features = ["gamepad"]` no `cryless` do `Cargo.toml`. `pressed("pad_south")` (o A), `pad_east`, `pad_west`, `pad_north`, `pad_up/down/left/right`, `pad_l1/l2/l3`, `pad_r1/r2/r3`, `pad_start`, `pad_select`; `w.left_stick()`, `w.right_stick()` (direita e cima); `w.rumble(força, segundos)`, `w.using_gamepad()`.
- `w.set_frame_limit(30)`: menos quadros; 0 segue a tela.
- Primeira pessoa: `w.capture_cursor(true)` e `w.mouse_moved()`, em pixels. `w.wheel()` é a roda.

`Camera::orthographic(12.0)` é a câmera reta, sem perspectiva, para vista de cima, de lado ou isométrica: cabem 12 m de baixo a cima do quadro (`camera.span` muda).

## Física

`Shape` só desenha. Quem colide tem `Collider` (e `Pos`) mais um destes componentes, que diz como:

| Componente | O que é |
| --- | --- |
| `Solid` | parado ou movido pelo jogo; empurra personagens do caminho |
| `Body` | cai, gira e é empurrado |
| `Walker` | personagem: o jogo dá `velocity`; a engine cuida das paredes, e da gravidade se o mundo tiver |
| `Sensor` | não bloqueia; `touching` diz quem está dentro, inclusive paredes e portas (menos o terreno) |

- `Collider::Box(medidas)`, `Collider::Sphere(raio)`, `Collider::capsule(raio, altura)` ou `Collider::from(shape)`. De um modelo: `Collider::mesh(&modelo)` (cenário; só `Solid` e `Sensor`) ou `Collider::hull(&modelo)` (casca justa; serve a todos).
- Tudo nasce desligado: `Body::new(massa)` não tem atrito nem quique; `Walker::new(massa)` não sobe degrau (`step`) nem ladeira (`slope`, em graus).
- `Walker` sem gravidade anda nos três eixos de `velocity`: voar e nadar.
- `Carry`, junto de `Solid`, leva personagens e corpos em cima, andando ou girando.
- `Fall(x)` multiplica a gravidade num objeto: 0 flutua, negativo sobe.
- `Attach { offset, turn, ..Attach::to(dono) }` prende um objeto a outro; ele não pode ser `Body` nem `Walker`.

```rust
use cryless::{Body, Collider, Groups, Id, Pos, Sensor, Shape, Walker, World};
use serde::{Deserialize, Serialize};

const HERO: u32 = 1 << 1;
const SHOT: u32 = 1 << 2;

#[derive(Clone, Serialize, Deserialize)]
struct Life(f32);

fn setup(w: &mut World) {
    let shape = Shape::Capsule { radius: 0.4, height: 1.8 }; // `Pos` no centro; há `Shape::Cylinder`, disco se baixo
    let hero = Groups { group: HERO, ..Groups::default() };
    let walker = Walker { step: 0.3, slope: 45.0, ..Walker::new(80.0) };
    w.spawn((Pos([0.0, 0.9, 0.0]), shape, Collider::from(shape), walker, hero, Life(100.0)));
    w.spawn((Pos([0.0, 1.0, 9.0]), Collider::Box([2.0; 3]), Sensor));
}

/// O tiro passa pelo herói. O impulso só vale depois do primeiro passo do corpo.
fn shoot(w: &mut World, at: [f32; 3]) -> Id {
    let body = Body { restitution: 0.3, ..Body::new(0.5) };
    let groups = Groups { group: SHOT, mask: !HERO };
    w.spawn((Pos(at), Shape::Sphere(0.1), Collider::Sphere(0.1), body, groups))
}

fn push(w: &mut World, shot: Id) {
    w.impulse(shot, [0.0, 0.0, 10.0]); // quilos vezes metros por segundo
}

fn hurt(w: &mut World) {
    for (id, Life(life)) in w.each::<Life>() {
        // Só o que começou a encostar no último passo; `c.id` é o outro objeto.
        let blow: f32 = w.contacts(id).iter().map(|c| c.impulse).sum();
        if blow > 400.0 {
            w.set(id, Life(life - blow * 0.05));
        }
    }
}

fn sees(w: &World, from: Id, to: Id) -> bool {
    let (Some(Pos(a)), Some(Pos(b))) = (w.get(from), w.get(to)) else { return false };
    w.ray(a, b, Some(from)).is_some_and(|hit| hit.id == to) // também `distance` e `point`
}

fn inside(w: &World, area: Id) -> bool {
    w.touching(area).into_iter().any(|id| w.get::<Life>(id).is_some())
}
```

- Dois objetos se veem só se o `mask` de cada um tem um bit do `group` do outro. Sem `Groups`, é o grupo 1 e colide com todos.
- Parede invisível: `Solid` e `Collider` sem `Shape`.
- `sweep` é um raio com espessura. `Sensor` não para raios.
- Corpos e personagens param a 1000 m da origem, em cada eixo.

## Caminhos

```rust
use cryless::{Collider, Follow, Id, Pos, Walker, World};

fn enemy(w: &mut World) -> Id {
    let shape = Collider::capsule(0.4, 1.6);
    let at = [6.0, 0.8, 6.0];
    let walker = Walker { step: 0.3, slope: 45.0, ..Walker::new(80.0) };
    w.spawn((Pos(at), shape, walker, Follow::new(at, 2.0)))
}

fn chase(w: &mut World, enemy: Id, player: Id) {
    if let (Some(mut follow), Some(Pos(to))) = (w.get::<Follow>(enemy), w.get(player)) {
        follow.to = to; // pode mudar em todo passo, e `speed` também; 0 espera
        w.set(enemy, follow);
    }
}

/// O caminho sem andar: raio e altura de quem passaria.
fn reachable(w: &mut World, from: [f32; 3], to: [f32; 3]) -> bool {
    w.path(from, to, 0.4, 1.6).is_some()
}
```

`Follow` contorna só `Solid` e `Terrain`, não corpos nem personagens. `path` vazio e `arrived` falso: não há caminho.

## Terreno

```rust
use cryless::{Collider, Pos, Shape, Solid, Terrain, World};

fn land(w: &mut World) {
    let hills = Terrain { seed: 7, size: 200.0, cells: 128, height: 12.0, ..Terrain::default() };
    w.spawn((Pos::default(), hills)); // já é sólido
    let y = w.ground(10.0, 5.0).unwrap_or_default(); // altura do chão ali
    w.spawn((Pos([10.0, y + 1.0, 5.0]), Shape::Box([2.0; 3]), Collider::Box([2.0; 3]), Solid));
}
```

Chão com mapa próprio: dê `map`, uma altura por canto das células, `cells + 1` em cada lado, primeiro ao longo de +Z e depois de +X, de 0 a 500 m. Desenho, física, caminhos e `ground` usam essas alturas.

```rust
use cryless::{Map, Pos, Terrain, World};

fn dunes(w: &mut World) {
    let side = 65; // cells + 1
    let at = |i: usize| ((i % side) as f32 * 0.3).sin() + 1.0;
    let map = Map { heights: (0..side * side).map(at).collect(), colors: vec![[0.8, 0.7, 0.4]; side * side] };
    let sand = Terrain { size: 64.0, cells: 64, map: Some(map.into()), ..Terrain::default() };
    w.spawn((Pos::default(), sand));
}
```

`Map::new(heights)` usa as cores de sempre.

## Modelos

```rust
use cryless::{Collider, Id, Model, Playback, Pos, Walker, World};

/// Modelo próprio: Blender (`blender -b -P criar.py` exporta o `.glb` para `resources/`).
fn hero(w: &mut World) -> Id {
    let model = w.model_file("hero.glb"); // `resources/hero.glb`; veja Arquivos
    w.finish_loading();
    let model = Model { offset: [0.0, -0.9, 0.0], scale: 1.0, ..model.play("idle") };
    // O modelo é o que aparece; o `Collider` é o que colide.
    let shape = Collider::capsule(0.4, 1.8);
    w.spawn((Pos([0.0, 0.9, 0.0]), shape, Walker::new(80.0), model))
}

fn animate(w: &mut World, hero: Id) {
    let (Some(walker), Some(model)) = (w.get::<Walker>(hero), w.get::<Model>(hero)) else { return };
    let moving = walker.velocity[0] != 0.0 || walker.velocity[2] != 0.0;
    // Pode ser chamado em todo passo: só troca quando o clipe muda.
    w.set(hero, model.fade_to(if moving { "walk" } else { "idle" }, 0.2));
}

fn once(model: Model) -> Model {
    Model { playback: Playback::Once, speed: 1.5, ..model.play("jump") }
}
```

`stretch: [1.0, 2.0, 1.0]` estica o modelo por eixo, e o `Collider::mesh` ou `hull` feito dele.

`query` lista os clipes de cada modelo em `models`; pedir um que não existe deixa o modelo parado, e `describe` avisa `no_clip` com a lista dos que há. Um clipe sem nome é o seu número: `"0"`.

`Color` no objeto tinge o modelo.

## Arquivos

Ponha modelos e sons na pasta `resources/` do jogo: são lidos em outra thread e **recarregam com o jogo aberto**. Embutidos (`load_model(include_bytes!(..))`, `load_sound`) só mudam compilando.

```rust
use cryless::{Model, Pos, Sound, World};

/// Entra numa fase. Pedir o mesmo nome de novo devolve o mesmo modelo: nada acumula.
fn enter(w: &mut World) -> (Model, Sound) {
    let tree = w.model_file("forest/tree.glb"); // resources/forest/tree.glb
    let birds = w.sound_file("forest/birds.ogg");
    w.finish_loading(); // espera o que falta; só depois aparece e toca
    w.spawn((Pos::default(), tree.clone()));
    w.play(Sound { looped: true, ..birds });
    (tree, birds)
}

fn leave(w: &mut World, tree: &Model, birds: &Sound) {
    w.unload_model(tree); // solta da memória
    w.unload_sound(birds); // e para de tocar
}
```

- O arquivo só entra no jogo em `finish_loading`: o passo é escolha do jogo, não do disco. Para uma tela de carregamento, peça os arquivos, deixe a tela uns passos e então chame.
- Um arquivo que falta ou está quebrado derruba o `finish_loading` com o nome dele.
- Para recarregar: a janela de desenvolvimento faz sozinha; no `cle`, chame `files`.
- `pack` leva a pasta `resources/` junto do executável.

## Luz, materiais e texto

```rust
use cryless::{Color, Light, Material, Pattern, Pos, Shape, Text, World};

fn scene(w: &mut World) {
    w.sky.sun = [0.4, 1.0, -0.3]; // do chão para o sol
    w.sky.sun_color = [0.6, 0.55, 0.5]; // preto apaga
    w.sky.ambient = [0.2; 3];
    w.sky.background = [0.5, 0.7, 0.9];
    w.sky.linear = true; // soma a luz como no mundo real; meios-tons mais claros
    w.spawn((Pos([0.0, 3.0, 0.0]), Light { color: [1.0, 0.6, 0.2], range: 8.0 }));
    let tiles = Pattern::Checker { size: 1.0, color: [0.2; 3] };
    let floor = Material { roughness: 0.4, pattern: Some(tiles), ..Material::default() };
    w.spawn((Pos::default(), Shape::Box([9.0, 0.1, 9.0]), Color([0.8; 3]), floor));
    let lamp = Material { glow: [1.0, 0.6, 0.2], ..Material::default() }; // brilha, mas não ilumina
    w.spawn((Pos([0.0, 3.0, 0.0]), Shape::Sphere(0.2), lamp));
    // Uma linha na tela; o centro dela, em frações a partir do canto de cima à esquerda.
    let score = Text { size: 3, color: [1.0, 1.0, 0.0], ..Text::new("Pontos: 0", [0.5, 0.06]) };
    w.spawn((score,)); // um componente só ainda precisa da vírgula
}
```

As letras têm `16 * size` de altura numa tela de 540; a linha que não cabe na largura diminui.

## Som

```rust
use cryless::{Sound, Voice, World};

/// WAV ou OGG.
fn music(w: &mut World) -> Voice {
    let sound = w.sound_file("music.ogg"); // no `setup`; guarde o `Sound` num componente
    w.finish_loading();
    w.play(Sound { looped: true, volume: 0.4, ..sound })
}

fn door(w: &mut World, sound: Sound, at: [f32; 3]) {
    w.play(Sound { at: Some(at), ..sound }); // mais longe da câmera, mais baixo
}

fn quieter(w: &mut World, voice: Voice) {
    w.set_volume(voice, 0.1); // também `move_sound` e `stop`; false se já acabou
}
```

## Salvar

```rust
use cryless::{Game, World};

fn keys(w: &mut World) {
    if w.just_pressed("k") {
        w.save("slot-1"); // no fim deste passo
    }
    if w.just_pressed("l") {
        w.load("slot-1");
    }
    if let Some(error) = w.save_error() {
        eprintln!("{error}"); // do último pedido; o jogo continua como estava
    }
}

fn game() -> Game {
    Game::new().saves("meu-jogo").tick(keys) // o nome da pasta: nunca mude
}
```

Salva componentes e globais (todos registrados, senão falha), as mudanças que o próximo passo vai ler, a câmera, o céu, a gravidade, o sorteio e as músicas em repetição.

`w.has_save("slot-1")`, num `tick`, diz se há o save, para mostrar "Continuar".

`Game::new().saves("meu-jogo").options::<Opcoes>()` lembra o volume geral, a tela cheia e o global `Opcoes` (seu: teclas, dificuldade; precisa de `Default`). Save não mexe neles; ferramenta e testes não gravam disco.

O arquivo antigo continua carregando quando o jogo muda: campo removido é ignorado, e campo novo entra em 0 (ou vazio) se tiver `#[serde(default)]` ou for `Option`. Sem isso, `save_error` diz qual. Remover ou renomear componente recusa o arquivo; para renomear um campo, use `#[serde(alias = "nome_antigo")]`.

## Pausa e menus

A aparência do menu é do jogo. Antes do código, decida em comentário: de que material é este mundo, onde o menu fica na tela e como se vê o item escolhido. "Janela cinza no centro" não é resposta. Use `egui::Area`, que não tem moldura, desenhe cada item e confira com um `shot`:

```rust
use cryless::egui::{self, Painter, Rect, Response, Sense, Ui, Vec2, WidgetInfo, Role};

/// Um item sem aparência: `desenhar` recebe a área e se está escolhido.
fn item(ui: &mut Ui, nome: &str, tamanho: Vec2, desenhar: impl FnOnce(&Painter, Rect, bool)) -> Response {
    let (area, r) = ui.allocate_exact_size(tamanho, Sense::click());
    desenhar(ui.painter(), area, r.hovered() || r.has_focus());
    // Sem isto, `describe`, `click` e os testes não veem o item.
    r.widget_info(|| WidgetInfo::labeled(Role::Button, true, nome));
    r
}

fn pause_menu(w: &mut cryless::World) {
    if w.just_pressed("escape") {
        w.pause(!w.paused());
    }
    if !w.paused() {
        return;
    }
    egui::Area::new(egui::Id::unique("pausa")).show(&w.ui(), |ui| {
        if item(ui, "Continuar", egui::vec2(200.0, 40.0), |p, area, on| {
            // O seu desenho: formas do `Painter`, texto, cores do mundo.
        })
        .clicked()
        {
            w.pause(false);
        }
    });
}
```

