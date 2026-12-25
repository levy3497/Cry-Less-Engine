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

- Névoa: `w.sky.fog = cryless::Fog { color: [0.1; 3], start: 10.0, end: 40.0 };`, em metros do olho; dê ao fundo a mesma cor.
- Meio transparente: componente `cryless::Opacity(0.4)` em `Shape` ou `Model` (prévia de construção, fantasma). Não faz sombra.
- Partículas: `cryless::Particles { rate: 30.0, life: 0.8, velocity: [0.0, 1.5, 0.0], spread: 0.5, fall: 2.0, size: 0.08, color: [1.0, 0.6, 0.2] }` num objeto com `Pos`: faíscas, fumaça, neve. Saem sem parar até o objeto ou o componente sair.
- A emissão de um `.glb` brilha no escuro (sem textura de emissão).
- Os itens abaixo (brilho, bordas, `exposure`, `contact`, `focus`, `w.effect`) pedem a feature `effects` no `Cargo.toml` do jogo; sem ela, `describe` avisa `effects_off`.
- Brilho: `w.sky.bloom = 1.0;` espalha a luz do que é quase branco (lâmpada, `glow`). Bordas lisas: `w.sky.smooth = true;`. Texto e menus ficam nítidos.
- Visual realista: `w.sky.exposure = 1.0;` (0 desliga). A luz passa do branco e uma curva de filme a traz de volta (de dia: `sun_color` perto de 1.3, `ambient` perto de 0.2; lâmpadas de 2.0 a 4.0; mais que isso lava as cores), `Material { metal: 1.0, roughness: 0.3, .. }` vira metal que reflete o céu, e o mapa de relevo do GLB aparece. `w.sky.ambient` é a luz de cima e `w.sky.ground` a de baixo.
- Sombra nos cantos e sob o que encosta: `w.sky.contact = 1.0;`. Foco de câmera: `w.sky.focus = 6.0;` (metros até o que fica nítido).
- Efeito de tela próprio (crie o do seu jogo, não copie este): `w.effect` recebe WGSL com `fn effect(uv: vec2f) -> vec3f`, e pode chamar `color(uv)`, `time()` e `size()`. Ex.: `"fn effect(uv: vec2f) -> vec3f { return color(uv) * (1.0 - distance(uv, vec2f(0.5))); }"`. Não pode ter `@binding` nem `override` próprios. Ache o efeito ao vivo com `set` (`field` `effect`), que responde o erro com a linha; no código, um que não compila é ignorado e `describe` avisa `bad_effect`. Não entra no save.
- Sombras de borda macia: `w.sky.soft = 1.0;`.
- Céu em imagem: `w.set_panorama(include_bytes!("../resources/ceu.png"));` (PNG 2:1, panorama 360°; faça o do seu jogo). Com `exposure`, ele ilumina e os metais refletem.
- Textura (sem feature): `let p = w.load_image(include_bytes!("../resources/madeira.png"));` no `setup`; no `Material`: `pattern: Some(Pattern::Image { image: p, size: 2.0, relief: None })` com `Color([1.0; 3])`. Uma imagem a cada `size` metros, em `Shape` ou `Terrain`. Faça PNGs que se repetem sem emenda (madeira, pedra, grama): é o que mais tira a cara de brinquedo.
