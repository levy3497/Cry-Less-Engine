# API da engine

O jogo usa só o crate `cryless`. Os exemplos mostram a API; a aparência é do seu jogo. Para detalhes de um tipo, leia os comentários em `crates/engine/src`, na pasta que o `Cargo.toml` do jogo aponta.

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
    w.pose_rate = 15.0; // multidão animada: poses por segundo; na mesma pose, uma malha só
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

Features: `drawing` (`describe`, `shot`, `Model`, `Light`, `Material`, `Terrain`), `ui` (`Text` e menus), `models` (`.glb`), `physics` (`Solid`, `Body`, `Walker`, `Collider`, `Sensor`), `physics-multicore` (muitos `Body` em todos os núcleos), `paths` (`Follow`, liga `physics`), `sound`, `animation`, `attach`, `effects` (visual realista, brilho, foco, efeito de tela), `gamepad`.

- `.system(cle::Stage::After, f)` roda em uma etapa: `Input`, `Game` (a dos `tick`), `Paths`, `Physics`, `After`, `Animation`, `Sound`. Dentro da etapa vale a ordem em que entrou.
- `.system_if(etapa, condição, f)` só roda quando `condição(&World)` diz que sim, perguntada na hora.
- `.op(nome, f)` cria um pedido do `cle`, `.on_query(f)` acrescenta à resposta de `query`, `.on_load(f)` roda depois de carregar um jogo salvo e `.on_warn(f)` acrescenta avisos (objetos com `code`) ao `describe`.

## Páginas

O resto está em páginas. **Antes de programar um destes assuntos, abra a página** (ferramenta `guide` com `page`, ou `cle guide NOME`): os nomes da API estão lá, não os adivinhe.

| Página | Abra quando for |
| --- | --- |
| `componentes` | guardar estado, fases do jogo ou tempo |
| `entrada` | ler teclado, mouse ou controle, ou mexer a câmera |
| `fisica` | colisão, quedas, personagens, rotas ou terreno |
| `modelos` | modelos `.glb`, animação ou arquivos em `resources/` |
| `visual` | luz, sombra, material, céu ou texto na tela |
| `menus` | qualquer menu ou tela com botões |
| `som` | tocar música ou efeito |
| `salvar` | salvar o jogo ou lembrar opções |
| `avisos` | entender um `warnings` do `describe` |
