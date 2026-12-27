## Luz, materiais e texto

```rust
use cryless::{Color, Id, Light, Material, Pattern, Pos, Shape, Sky, Text, World};

/// As cores vêm do lugar e da hora que você decidiu.
fn sky(sun: [f32; 3], sun_color: [f32; 3], ambient: [f32; 3], background: [f32; 3]) -> Sky {
    Sky {
        sun,        // direção do chão para o sol
        sun_color,  // preto apaga
        ambient,    // luz que chega a tudo, até na sombra
        background, // o que se vê atrás da cena
        linear: true, // soma a luz como no mundo real; meios-tons mais claros
        ..Sky::default() // o resto desligado; `Sky::day()` é uma luz pronta, neutra
    }
}

/// O `glow` brilha, mas não ilumina; quem ilumina é `Light`.
fn lamp(w: &mut World, at: [f32; 3], color: [f32; 3], range: f32) -> Id {
    let glow = Material { glow: color, ..Material::default() };
    w.spawn((Pos(at), Shape::Sphere(0.1), glow, Light { color, range, shadow: false }))
}

/// Há também `Pattern::Grid` (linhas ou listras) e `Pattern::Image`.
fn tiled(w: &mut World, shape: Shape, colors: [[f32; 3]; 2], size: f32, roughness: f32) -> Id {
    let pattern = Some(Pattern::Checker { size, color: colors[1] });
    let finish = Material { roughness: Some(roughness), pattern, ..Material::default() };
    w.spawn((Pos::default(), shape, Color(colors[0]), finish))
}

/// Uma linha na tela; `at` é o centro dela, em frações a partir do canto de cima à esquerda.
fn label(w: &mut World, text: &str, at: [f32; 2], size: u8, color: [f32; 3]) -> Id {
    w.spawn((Text { size, color, ..Text::new(text, at) },)) // um componente só ainda precisa da vírgula
}
```

As letras têm `16 * size` de altura numa tela de 540; a linha que não cabe na largura diminui.

### Lâmpadas

- Sombra de lâmpada: `shadow: true` no `Light` (ao vivo: `set` com `field` `Light.shadow`). Só as 16 primeiras; `describe` diz `"shadow": false` na que ficou de fora. Cada uma redesenha o que está no alcance dela: ligue só onde aparece.
- Luz de foco (holofote, lanterna, farol): ponha `cryless::Spot { way, cone, edge }` no mesmo objeto do `Light`. `way` é para onde aponta, nas direções do próprio objeto: a `Rotation` dele vira a luz, e `Attach` a leva junto. `cone` são os graus de um lado ao outro; `edge`, quanto da beira se apaga aos poucos (0 é borda dura). Com `w.sky.shafts`, o cone aparece no ar. `image: Some(p)` projeta uma imagem, como um projetor: janela, logo, sombra de folhas, filme.
- Muitas lâmpadas: podem ser centenas; cada pixel só conta as que alcançam a parte da tela em que está.

### Céu, névoa e sombra do sol

- Névoa: `w.sky.fog = cryless::Fog { color, start, end };`. Começa em `start` e cobre tudo em `end`, em metros do olho; dê ao fundo a mesma cor.
- Névoa baixa que anda: `w.sky.mist = 1.0` (altura em `mist_height`, 4 m se 0). Nuvens no céu: `w.sky.clouds = 0.5` (quanto do céu cobrem); só aparecem com câmera em perspectiva que olhe para cima.
- Céu em imagem: `w.set_panorama(include_bytes!("../resources/ceu.png"));` (PNG 2:1, panorama 360°; faça o do seu jogo). Com `exposure`, ele ilumina e os metais refletem.
- Céu com atmosfera: `w.sky.atmosphere = 1.0`. O céu vem da direção de `sky.sun`: azul de dia, vermelho com o sol baixo, escuro de noite, e toma o lugar de `background`. Com `exposure`, ilumina a cena e os metais refletem. `sun_color` e `fog.color` continuam seus: no pôr do sol, mude-os junto. Um panorama do jogo ganha dele.
- Sombra do que está por cima: `w.sky.sky_shade = 1.0` escurece a luz do ambiente debaixo de telhado, árvore e junto de parede, até 40 m do olho, sem precisar de `Probes` nem de `exposure`.
- Sombras de borda macia: `w.sky.soft`. Com `w.sky.fine_shadows`, a sombra perto fica mais nítida (um mapa a mais) e, com `soft`, a borda abre quanto mais longe está o que faz a sombra.

### Partículas, feixes e decalques

- Partículas: `cryless::Particles { rate, life, velocity, spread, fall, size, color }` num objeto com `Pos`. `rate` é quantas por segundo, `life` quanto dura cada uma, `spread` o quanto variam de `velocity` e `fall` o quanto caem (negativo sobe). `end` é o tamanho no fim, em vezes de `size` (0 encolhe até sumir, 3 abre como fumaça). Sem `image` são cubinhos que brilham. Saem sem parar até o objeto ou o componente sair; um emissor novo já aparece cheio, e movê-lo arrasta as que já saíram (efeito curto e marca que fica: página `receitas`).
  No mesmo objeto, `cryless::ParticleBody { lit: true, bounce: Some(0.3) }` faz a luz (sol, ambiente, lâmpadas) cair nelas em vez de brilharem sozinhas, e faz pousarem em caixas `Solid` e no terreno embaixo do emissor, com um quique. Paredes e outras formas elas atravessam.
- Partículas com textura (fogo, fumaça, neve, folhas, magia): `image: Some(p)`, de `w.load_image`, um PNG com transparência. Cada uma vira um quadrado virado para a câmera, que aparece e some aos poucos, na `color` que você der, sem receber luz da cena. `add: true` soma luz (fogo, faísca, magia); sem ele, cobre o que está atrás (fumaça, poeira). Com uma imagem animada, cada partícula começa a sua do primeiro desenho; para passar todos durante a vida, use `por_segundo` igual a desenhos ÷ `life`. `spin` gira, em graus por segundo. Fogo bom costuma ser dois objetos: chama com `add` e, acima, fumaça escura com `end: 3.0`. Aparecem por cima de vidro e do que é meio transparente, mesmo atrás dele.
- Feixe: um objeto com `Pos` (de onde sai) e `Beam { to: [x, y, z], ..Beam::default() }` desenha uma linha que brilha sozinha, na `Color` do objeto. Formas, misturando os campos: laser (o padrão, com `width` fino), relâmpago (`Beam::lightning(to)`; `flicker: 12.0` faz tremer, `seed` troca o desenho), arco elétrico (`jagged: 0.4, strands: 3, flicker: 20.0`), corrente torcida (`twist: 0.4, turns: 4.0, strands: 2, speed: 3.0`), tiros (`dash: 0.6, speed: 30.0`), arco de salto (`bend: 3.0`), jato que afina (`width: 0.5, tip: 0.0`), corrente ou setas (`image: Some(p)`, que se repete a cada `width` metros e anda com `speed`). Remova o objeto para acabar. Não ilumina nem faz sombra: ponha uma lâmpada junto. `sky.bloom` dá o halo.
- Decalque: um objeto com `Pos` e `Decal { image, size: [largura, alcance, comprimento] }` pinta o que está dentro da caixa (sem `image`, um disco). Olha para baixo, com o topo da imagem para +Z; em parede virada para -Z, `Rotation` de -90 em X (depois gire em Y para as outras). `Color` tinge, `Opacity` apaga aos poucos. Decalques e luzes de foco usam até 255 imagens ao todo; cada desenho de uma imagem animada conta como uma.

### Materiais e imagens

- Meio transparente: componente `cryless::Opacity(x)`, de 0 a 1, em `Shape` ou `Model` (prévia de construção, fantasma). Não faz sombra.
- A emissão de um `.glb` brilha no escuro, inteira ou só onde a textura de emissão diz (olhos, telas, janelas). O `glow` do `Material` soma por cima. Não ilumina em volta: ponha um `Light`.
- Material meio transparente num `.glb` (`BLEND`: vidro, véu, cabelo) mistura com o que está atrás pelo alfa da imagem. Duas camadas dele no mesmo modelo podem sair na ordem errada: para folha e grade, use recorte (`MASK`).
- Textura (sem feature): `let p = w.load_image(include_bytes!("../resources/textura.png"));` no `setup`; no `Material`: `pattern: Some(Pattern::Image { image: p, size, relief: Some(n) })` com `Color([1.0; 3])`. Uma imagem a cada `size` metros, em `Shape` ou `Terrain`. Faça PNGs que se repetem sem emenda, do material que o seu mundo tem: é o que mais tira a cara de brinquedo.
- Imagem animada: `let p = w.load_sheet(include_bytes!("../resources/agua.png"), [colunas, linhas], por_segundo);` no lugar de `load_image`. O PNG tem os desenhos em colunas e linhas iguais, a partir do canto de cima à esquerda. O mesmo `p` serve em tudo que recebe imagem: `Pattern::Image` (água, tela, lava), `relief` (ondas), `Decal`, `Beam`, `Spot` e `Particles`. Todos mostram o mesmo desenho ao mesmo tempo, menos as partículas; para tochas fora de compasso, carregue a folha outra vez com outra velocidade. As sondas de luz veem só o primeiro desenho.
- Imagem que brilha (tela, letreiro, lava): `glow` no mesmo `Material` do `Pattern::Image` acende a imagem com as cores dela; `[1.0; 3]` mostra como ela é.
- Mapa de relevo (normal map): `relief` acima é outra imagem de `load_image`, com o mesmo desenho e tamanho da cor; `None` fica liso. É o padrão do glTF (verde para cima; plano é `[128, 128, 255]`). A luz do sol e das lâmpadas responde a cada saliência, com ou sem `exposure`. Faça-o da altura do material (junta de tijolo, veio, amassado): em cada ponto, `normalize([altura à esquerda - à direita, altura abaixo - acima, 1 / força])`, guardado como `(v * 0.5 + 0.5) * 255`. Num `.glb`, ponha a cor e o mapa no material do modelo (no Blender, nó Normal Map ligado no Principled) e a engine os lê sozinha. Superfície grande sem textura parece plástico: dê cor e relevo ao chão, às paredes e aos personagens.
- Vidro: `Material { refraction: 0.5, ..Default::default() }` entorta o que está atrás (feature `effects`); `Opacity` diz quanto da própria superfície aparece. Só coisas sólidas aparecem através dele.

### Efeitos de imagem (feature `effects`)

- Os itens desta lista (brilho, bordas, `exposure`, `auto_exposure`, `contact`, `focus`, `reflections`, `bounce`, `Probes`, `antialias`, `msaa`, `taa`, `smaa`, `saturation`, `contrast`, `warmth`,
  `shafts`, `motion_blur`, `w.passes`) pedem a feature `effects` no `Cargo.toml` do jogo; sem ela, `describe` avisa `effects_off`.
- Em `bloom`, `exposure`, `contact` e `soft`, 0 desliga e 1 é o normal: ligue só os que servem à cena, e ache a força com `compare`.
- Brilho: `w.sky.bloom` espalha a luz do que é quase branco (lâmpada, `glow`). Bordas lisas: `w.sky.smooth = true;`. Texto e menus ficam nítidos.
- Visual realista: `w.sky.exposure`. Se a imagem ficou lavada ou sem contraste, baixe sol, ambiente e lâmpadas antes de desistir dele, e veja `contrast`. A luz passa do branco e uma curva de filme a traz de volta. Tetos, não metas: `sun_color` acima de 1.3, `ambient` acima de 0.2 ou lâmpada acima de 4.0 tende a lavar as cores. `Material` com `metal: Some(1.0)` vira metal, que reflete o céu (quanto menor `roughness`, mais espelho). O modelo usa o metal, a rugosidade (número e mapa) e a oclusão do próprio GLB; o `Material` troca só o que disser, então `Material { glow, ..Material::default() }` acende o modelo e mantém o resto. `w.sky.ambient` é a luz de cima e `w.sky.ground` a de baixo.
- Exposição automática: `w.sky.auto_exposure = 1.0`, junto com `exposure`. Lugar escuro clareia e claro escurece, até 8 vezes, em cerca de um segundo de jogo; 0.5 faz metade. `exposure` vira o ajuste por cima. Noite que deve ficar escura: use menos, ou nada. O `shot` já sai adaptado.
- Sombra nos cantos e sob o que encosta: `w.sky.contact`. Foco de câmera: `w.sky.focus`, em metros até o que fica nítido; 0 deixa tudo nítido.
- Efeitos de tela próprios: `w.passes`, veja "Passes de tela".
- Reflexo de objetos: `w.sky.reflections` espelha nas superfícies lisas (`Material` com `roughness` baixo; `metal` espelha mais) o que aparece na tela. O que está fora dela ou escondido não reflete.
- Luz rebatida: `w.sky.bounce` leva a luz e a cor de uma superfície para as vizinhas (até 2 m, só do que aparece na tela).
- Sondas de luz: um objeto com `Pos` e `Probes { size: [largura, altura, comprimento], spacing: 2.0 }` faz uma caixa de pontos que veem o que está parado em volta. Dentro dela, essa luz substitui `ambient` e `ground`: sala fechada fica escura menos onde a luz entra, e parede vermelha tinge o que está perto, mesmo fora da tela. Pede `exposure`. Só a primeira caixa vale, com até 256 pontos (o espaçamento alarga sozinho). O que tem `Walker`, `Body` ou clipe tocando recebe a luz, mas não entra nela. São refeitas quando algo que veem muda (luz, céu, objeto parado): custa cerca de um décimo de segundo num PC fraco, então não anime `sky` nem mova cenário a cada passo com elas ligadas. Com `w.sky.probes_per_frame = 8`, a janela refaz 8 pontos por quadro e mostra a luz antiga até terminar, sem parar o jogo; a primeira vez ainda é de uma só. Paredes finas podem vazar luz. Com `w.sky.local_reflections`, superfície lisa dentro da caixa espelha o que se vê do meio dela, e não o céu (junto de `reflections`, cobre o que a tela não mostra).
- Correção de cor: `w.sky.saturation`, `contrast` e `warmth` (-1 a 1; 0 não muda).
- Feixes de luz no ar: `w.sky.shafts` mostra o sol recortado pelas sombras e um halo nas lâmpadas. Só na frente de objetos, não contra o fundo.
- Borrão de movimento: `w.sky.motion_blur` borra o que anda na tela porque a câmera andou; objeto que se mexe sozinho fica nítido.

### Bordas serrilhadas

- MSAA: `w.sky.msaa = true` amostra 4 vezes a borda de cada objeto; mais barato que `antialias`.
- TAA: `w.sky.taa = true` mistura quadros seguidos; alisa borda e detalhe fino, e segue o que anda. Com `w.render_scale` abaixo de 1, reconstrói a imagem no tamanho da tela a partir da cena menor: mais nítido que só esticar, com menos pixels sombreados; o que é mais fino que um pixel da cena menor sai fraco. Pose de animação, partículas e meio transparente podem deixar rastro.
- SMAA: `w.sky.smaa = true` acha as bordas da imagem pronta e alisa ao longo delas; melhor que `smooth`, que ele substitui.
- Bordas que não tremem: `w.sky.antialias` (até 1) desenha a cena maior e reduz. Custa caro: 1 desenha quatro vezes os pixels. `smooth` é o barato.

## Superfície própria

`w.load_surface(wgsl)` no `setup` e o componente `Surfaced` num objeto com `Shape` ou `Model`: o seu shader diz o que há na superfície, e a engine continua fazendo luz, sombra, decalque e névoa.

```rust
use cryless::{Color, Id, Pos, Shape, Surfaced, World};

/// Ondas: `displace` move os vértices (em metros do mundo), `surface` pinta.
const WATER: &str = r#"
fn wave(at: Point) -> f32 { return sin(at.world.x * 2.0 + at.time * at.values.x); }
fn displace(at: Point) -> vec3f { return vec3f(0.0, wave(at) * 0.1, 0.0); }
fn surface(at: Point, base: Surface) -> Surface {
    var s = base;
    s.color = base.color * (0.8 + 0.2 * wave(at));
    s.roughness = 0.1;
    return s;
}
"#;

fn pool(w: &mut World) -> Id {
    let surface = w.load_surface(WATER);
    let own = Surfaced { surface, values: [3.0, 0.0, 0.0, 0.0] };
    w.spawn((Pos::default(), Shape::Box([8.0, 0.2, 8.0]), Color([0.1, 0.4, 0.6]), own))
}
```

- `Point`: `world` e `normal` (do mundo), `local` (do objeto, em metros), `uv`, `time` (segundos do jogo) e `values` (os quatro números do componente).
- `Surface`: `color`, `alpha`, `normal`, `roughness`, `metal`, `glow`, `through` (cor do sol que atravessa por trás ou contorna, como em folha e pele; atravessa até uns 30 cm de espessura) e `sheen` (brilho nas bordas vistas de lado, como em tecido). Chega com o que o objeto já teria (cor, textura, `Material`); mude só o que quiser.
- Prontas para chamar em `surface`: `as_water(at, base)` (ondas pequenas que correm), `as_skin`, `as_leaf` e `as_cloth`. Ex.: `return as_leaf(at, base);`.
- Alfa abaixo de 0.5 recorta, também na sombra; com `Opacity`, apaga aos poucos. A sombra não conhece `base.color` nem `base.normal`: recorte por `local`, `uv`, `time` ou `values`.
- `displace` não refaz a normal (dê a sua em `surface`) nem muda colisão, `describe` ou clique. Vértice que não existe não se move: caixa tem só os cantos; para onda use `Model` com malha densa ou esfera.
- Toma o lugar de `Pattern::Checker` e `Grid`; `Pattern::Image` e a textura do modelo chegam em `base.color`. Não vale em `Terrain`, partículas nem `Beam`; as sondas de luz veem o objeto sem ela.
- WGSL com erro não derruba o jogo: o objeto sai sem a superfície e `describe` avisa `bad_surface` com a linha. Sem `@binding` nem `override`.
- Custo: cada superfície é um desenho à parte, a cena deixa de escolher o visível na placa e, se o código usa `time`, as sombras são refeitas a cada passo.

## Passes de tela

`w.passes` é uma lista de efeitos seus sobre a imagem, na ordem, sob textos e menus (feature `effects`). Cada um lê o que o anterior desenhou.

```rust
use cryless::{ScreenPass, World};

/// O que está longe fica cinza.
fn faded(w: &mut World) {
    w.passes = vec![ScreenPass::new(
        "fn effect(uv: vec2f) -> vec3f {
            let c = color(uv);
            let far = smoothstep(value().x, value().x * 2.0, depth(uv));
            return mix(c, vec3f(dot(c, vec3f(0.33))), far);
        }",
    )];
    w.passes[0].values = [20.0, 0.0, 0.0, 0.0];
}
```

- O código define `fn effect(uv: vec2f) -> vec3f`; `uv` vai de 0 a 1, do canto de cima à esquerda. Pode chamar `color(uv)`, `depth(uv)` (metros da câmera até o sólido visto ali), `place(uv)` (o ponto no mundo), `normal(uv)` (a face ali, sem suavizar), `motion(uv)` (quanto aquele ponto andou na tela desde o quadro anterior, em `uv`), `time()`, `size()` e `value()`.
- `before_tone: true` roda antes da curva de filme e do brilho: com `sky.exposure`, `color` é a luz e passa de 1. O padrão roda na cor pronta. Todos os de antes rodam antes dos outros.
- `values` muda a cada quadro sem compilar de novo: mude os números, não o texto do código.
- Vidro e o que é meio transparente não entram em `depth`. Onde não há nada, `depth` é muito grande.
- Não pode ter `@binding` nem `override` próprios. Ache o passe ao vivo com `set` (`field` `passes`), que responde o erro com a linha; no código, um que não compila é ignorado e `describe` avisa `bad_effect`. Não entram no save.
- Cada passe desenha a tela inteira: em placa fraca, meça com `draw_time`.
