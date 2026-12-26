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

## Juntas

`Joint` prende um `Body` a outro objeto com física, num ponto. Ponha os dois no lugar e chame `join`:

```rust
use cryless::{Body, Collider, Hold, Id, Joint, Pos, Shape, World};

fn door(w: &mut World, post: Id) -> Id {
    let shape = Shape::Box([1.0, 2.0, 0.1]);
    let door = w.spawn((Pos([0.5, 1.0, 0.0]), shape, Collider::from(shape), Body::new(20.0)));
    let hold = Hold::Hinge { axis: [0.0, 1.0, 0.0], limits: Some([0.0, 100.0]) }; // graus
    w.join(door, post, [0.0, 1.0, 0.0], hold); // o ponto é do mundo
    door
}

fn chain(w: &mut World, from: Id, at: [f32; 3]) {
    let mut last = from;
    for i in 0..8 {
        let y = at[1] - 0.2 * i as f32;
        let link = Shape::Capsule { radius: 0.05, height: 0.2 };
        let id = w.spawn((Pos([at[0], y - 0.1, at[2]]), link, Collider::from(link), Body::new(1.0)));
        let hold = Hold::Ball { axis: [0.0, 1.0, 0.0], swing: 60.0, twist: 20.0 };
        w.join(id, last, [at[0], y, at[2]], hold);
        last = id;
    }
}

/// Motor: `speed` é o alvo e `strength` a força máxima. `speed` 0 com força é freio.
fn spin(w: &mut World, wheel: Id, speed: f32) {
    if let Some(joint) = w.get::<Joint>(wheel) {
        w.set(wheel, Joint { speed, strength: 200.0, ..joint });
    }
}

fn let_go(w: &mut World, id: Id) {
    w.remove::<Joint>(id);
}
```

- `Hold`: `Fixed` (uma peça só), `Hinge` (porta, roda, cotovelo), `Ball` (corrente, ombro), `Slide` (gaveta, pistão; limites em metros) e `Rope(metros)` (só não deixa afastar). O eixo é nas direções do próprio objeto.
- Os dois não colidem entre si; `collide: true` liga. Cada objeto tem um `Joint`: numa ponte, a outra ponta é um `Solid` com o `Joint` dele até a última tábua.
- Massas muito diferentes esticam a junta: evite 1 kg segurando 100 kg.

## Ragdoll

`w.ragdoll(id, massa)` solta o corpo de um modelo na pose em que está: um `Body` por osso grande, presos por `Joint`. Serve a modelo com esqueleto ou com peças separadas por osso.

```rust
use cryless::{Hold, Id, Joint, Model, Name, Pos, World};

/// Cai com o empurrão. O impulso vale depois do primeiro passo: guarde `limbs` e chame `push` no seguinte.
fn fall(w: &mut World, hero: Id) -> Vec<Id> {
    let limbs = w.ragdoll(hero, 80.0); // a raiz primeiro; tira `Walker` e `Collider` do herói
    for &id in &limbs {
        // Cada parte tem o nome do osso. Cotovelo e joelho dobram num eixo só.
        let elbow = w.get::<Name>(id).is_some_and(|n| n.0.contains("forearm"));
        if let (true, Some(joint)) = (elbow, w.get::<Joint>(id)) {
            let hold = Hold::Hinge { axis: [1.0, 0.0, 0.0], limits: Some([0.0, 130.0]) };
            w.set(id, Joint { hold, ..joint });
        }
    }
    limbs
}

fn push(w: &mut World, limbs: &[Id], speed: [f32; 3]) {
    for &id in limbs {
        let mass = w.get::<cryless::Body>(id).map_or(0.0, |b| b.mass);
        w.impulse(id, speed.map(|v| v * mass));
    }
}

/// Levanta: sem as partes, o clipe volta a mover o modelo.
fn get_up(w: &mut World, hero: Id, limbs: &[Id]) {
    if let Some(Pos([x, _, z])) = limbs.first().and_then(|id| w.get(*id)) {
        w.set(hero, Pos([x, 0.9, z]));
    }
    for &id in limbs {
        w.despawn(id);
    }
    if let Some(model) = w.get::<Model>(hero) {
        w.set(hero, Model { speed: 1.0, ..model.play("idle") });
    }
}
```

- O `Pos` do herói fica onde estava: a câmera segue `limbs[0]`.
- As partes usam o último grupo (`1 << 31`) e não colidem com ele, então pernas podem se cruzar e dois ragdolls se atravessam. Para um tiro acertar nelas, inclua esse bit no `mask`.
- Tirar o herói do mundo tira as partes.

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

fn waves(w: &mut World, color: [f32; 3]) {
    let side = 65; // cells + 1
    let at = |i: usize| ((i % side) as f32 * 0.3).sin() + 1.0;
    let map = Map { heights: (0..side * side).map(at).collect(), colors: vec![color; side * side] };
    let land = Terrain { size: 64.0, cells: 64, map: Some(map.into()), ..Terrain::default() };
    w.spawn((Pos::default(), land));
}
```

`Map::new(heights)` usa as cores de sempre.
