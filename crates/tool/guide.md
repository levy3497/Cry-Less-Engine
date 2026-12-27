# API da engine

O jogo usa só o crate `cryless`. Para detalhes de um tipo, leia os comentários em `crates/engine/src`, na pasta que o `Cargo.toml` do jogo aponta.

Medidas: metros, segundos, quilos e graus. Y é para cima. Posições, cores e velocidades são `[f32; 3]`; cores vão de 0 a 1. Um passo é 1/60 de segundo, sempre.

## Exemplo não é modelo

Os exemplos deste guia só mostram nomes e chamadas da API. Tema, cor, luz, câmera, teclas, regras e nomes são do seu jogo. Por isso muitos exemplos recebem esses valores por parâmetro: quem chama decide.

1. **Decida antes de escrever.** Leia o que o dono pediu e responda num comentário do `main.rs`: que lugar é este, e a que hora? De onde se vê, e por que dali? O que o jogador tem de enxergar primeiro? Cada valor sai de uma resposta; o que o dono não disse, você escolhe e conta a ele.
2. **Prove opções distantes.** Compare ao vivo caminhos diferentes entre si, não vizinhos do primeiro que veio à cabeça.
3. **Desconfie do que veio pronto.** O jogo de `new`, `Sky::day()` e a câmera de `Camera::perspective` existem para a tela não nascer preta. Se um deles ficou, tem de ser por escolha.
4. **Faça o teste da troca.** Se a mesma tela serviria a um jogo de outro tema, falta decisão: volte ao passo 1.

## Do pedido à API

Antes de programar algo à mão, procure aqui. A engine já faz:

| O pedido fala em | Use | Página |
| --- | --- | --- |
| poeira, respingo, fumaça, fogo, neve, folhas caindo, vaga-lumes | `Particles`, `ParticleBody` | `visual`, `receitas` |
| água, lava, ondas | `load_surface` com `as_water`, `load_sheet` | `receitas`, `visual` |
| folha, pele ou tecido com a luz | `as_leaf`, `as_skin`, `as_cloth` | `visual` |
| bandeira ou grama ao vento | `displace` de `load_surface` em malha densa | `visual`, `modelos` |
| capa, corda, corrente, ponte que balança | `Joint` | `fisica` |
| céu, nuvens, névoa, pôr do sol | `sky.atmosphere`, `clouds`, `mist`, `fog` | `visual` |
| sombra suave, brilho, imagem sem serrilha | `sky.soft`, `bloom`, `taa` | `visual` |
| luz que rebate e tinge | `Probes`, `sky.bounce` | `visual` |
| lâmpada, lanterna, holofote | `Light`, `Spot` | `visual` |
| pegadas, manchas, pintura no chão | `Decal` | `visual` |
| laser, relâmpago, rastro reto | `Beam` | `visual` |
| câmera que não atravessa parede; andar para onde se olha | `sweep` | `receitas` |
| correr, pular, nadar, planar, voar | `Walker`, `Fall` | `fisica`, `receitas` |
| empurrar, derrubar, cair mole | `Body`, `ragdoll` | `fisica` |
| chegar a um lugar, pegar um item | `Sensor` | `fisica` |
| personagem que segue ou foge | `Follow`, `path` | `fisica` |
| ilha, morros, chão | `Terrain` | `fisica` |
| animação com transição, braços e pernas separados | `Model::fade_to`, `Model::over` | `modelos` |
| mapa grande | `Game::region` | `componentes` |
| diálogo, menu, pausa, volume, tela cheia | `egui`, `Game::options` | `menus`, `receitas` |
| salvar, recorde | `Game::saves` | `salvar` |
| controle e vibração | feature `gamepad` | `entrada` |
| música por lugar, som que vem de um ponto | `Sound`, `set_volume`, `move_sound` | `som` |

Se o que você precisa não está aqui nem nas páginas, procure em `crates/engine/src` antes de dizer que falta.

## Antes de dizer que terminou

1. Releia o pedido do dono frase por frase e faça uma linha para cada coisa pedida: o recurso usado e a prova.
2. Prova é algo que rodou: um teste, um `query` que mostra o componente (`Particles`, `Surfaced`, `Joint`), um `describe` com o valor (`sky.mist`, `sounds`), um `shot` para aparência.
3. O que foi feito pela metade, trocado por algo mais simples ou deixado de fora vai escrito ao dono, com o motivo. Não chame isso de falta da engine sem ter aberto a página.

## Jogo e mundo

```rust
use cryless::{Camera, Collider, Color, Game, Id, Name, Pos, Rotation, Shape, Sky, Solid, World};
use serde::{Deserialize, Serialize};

/// Um componente do jogo: qualquer tipo com estes quatro `derive`.
#[derive(Clone, Default, Serialize, Deserialize)]
struct Item {
    amount: u32,
}

/// Sem câmera e sem luz a tela é preta.
fn view(w: &mut World, eye: [f32; 3], target: [f32; 3], fov: f32, sky: Sky, shadows: f32) {
    w.camera = Camera { eye, target, ..Camera::perspective(fov) };
    w.sky = sky; // veja a página `visual`
    w.shadows = shadows; // alcance em metros; 0 desliga
}

fn block(w: &mut World, name: &str, at: [f32; 3], size: [f32; 3], color: [f32; 3]) -> Id {
    let shape = Shape::Box(size); // medidas inteiras, em volta de `Pos`
    w.spawn((Name(name.into()), Pos(at), shape, Collider::from(shape), Color(color), Solid))
}

fn spin(w: &mut World) {
    // `each` devolve cópias, na ordem de criação; `set` grava de volta.
    for (id, _) in w.each::<Item>() {
        let Rotation([x, y, z]) = w.get(id).unwrap_or_default();
        w.set(id, Rotation([x, y + 1.0, z]));
    }
}

fn take(w: &mut World, item: Id) -> u32 {
    let Some(Item { amount }) = w.get(item) else { return 0 };
    w.despawn(item); // dali em diante `get` devolve None e `set`, false
    amount
}

/// `setup` monta o começo do jogo com funções como as de cima.
fn game(title: &str, setup: fn(&mut World)) -> Game {
    Game::new()
        .title(title)
        .window_size(1280, 720)
        .register::<Item>() // para aparecer em `query` e ser salvo
        .setup(setup)
        .tick(spin) // uma vez por passo, na ordem em que foram postos
}
```

O `main` chama `game(..).run()`.

O mundo nasce com tudo desligado. Ligue só o que o jogo pede:

- `w.gravity = [0.0, -9.8, 0.0];`: sem gravidade nada cai.
- `w.detail`: abaixo desse tamanho na tela, em pixels, um modelo perde triângulos; 0 nunca.
- `w.multithread = true;`: usa todos os núcleos.
- Multidão: `w.light_crowd = true;` faz os `Walker`s só se afastarem uns dos outros, muito mais leve; `w.pose_rate` são as poses por segundo da animação, e quem está na mesma pose usa uma malha só.

- Em cada passo rodam as funções de `tick`, depois as rotas, a física e a animação. O que o jogo lê da física é do passo anterior.
- Regra pesada que só mexe em componentes: `.task(Uses::new().reads::<Vida>().writes::<Pos>(), |t| ...)`. Com `multithread`, tarefas seguidas que não gravam o que a outra usa rodam ao mesmo tempo, e o jogo se repete igual. Dentro dela há `t.each`, `t.get`, `t.has`, `t.set`, `t.tick()` e `t.delta()`; o que `set` grava só aparece quando ela termina. Não roda na pausa.
- Guarde o estado do jogo em componentes; o que é único, como o placar, em um global. Variável capturada por um `tick` não é salva nem aparece em `query`.
- Sorteio: `w.random(1..=6)`, `w.random(-1.0..1.0)`, `w.chance(0.2)`, `w.pick(&lista)` e `w.seed(n)`. Repete os mesmos números a cada execução.

### Módulos e etapas

Um módulo é uma função que recebe o `Game` e o devolve: `Game::new().with(combate)`. As da engine são features do `cryless` no `Cargo.toml`; `Game::new()` põe as ligadas e `Game::empty()`, nenhuma. **Jogo novo vem só com `drawing`**: ligue o que usar, porque o resto pesa na compilação.

Features: `drawing` (`describe`, `shot`, `Model`, `Light`, `Spot`, `Material`, `Terrain`), `ui` (`Text` e menus), `models` (`.glb`), `physics` (`Solid`, `Body`, `Walker`, `Collider`, `Sensor`), `physics-multicore` (muitos `Body` em todos os núcleos), `paths` (`Follow`, liga `physics`), `sound`, `animation`, `attach`, `effects` (visual realista, brilho, foco, efeito de tela), `gamepad`.

- `.system(cryless::Stage::After, f)` roda em uma etapa: `Input`, `Game` (a dos `tick`), `Paths`, `Physics`, `After`, `Animation`, `Sound`. Dentro da etapa vale a ordem em que entrou.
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
| `receitas` | câmera em terceira pessoa, água, sopros de partículas, fala, Bonito / Leve |
| `avisos` | entender um `warnings` do `describe` |
