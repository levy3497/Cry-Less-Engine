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
