## Modelos

```rust
use cryless::{Collider, Id, Layer, Model, Playback, Pos, Walker, World};

/// Modelo próprio: Blender (`blender -b -P criar.py` exporta o `.glb` para `resources/`).
fn hero(w: &mut World) -> Id {
    let model = w.model_file("hero.glb"); // veja Arquivos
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

/// Atira da coluna para cima enquanto as pernas andam; sai sozinho no fim do clipe.
fn shoot(model: Model) -> Model {
    model.over(Layer::new("spine", "shoot"))
}

/// Mira enquanto segura o botão. Pode ser chamado em todo passo.
fn aim(model: Model, held: bool) -> Model {
    if !held {
        return model.lift("spine");
    }
    model.over(Layer { playback: Playback::Loop, ..Layer::new("spine", "aim") })
}
```

Camadas (`Layer`): o clipe move o osso que você der e os que estão abaixo dele; o resto do corpo segue o clipe do modelo. O nome do osso é o do arquivo; um que não existe dá `no_bone`, com a lista dos que há. Outra camada no mesmo osso toma o lugar aos poucos, em `seconds`; em ossos diferentes elas somam (acenar com um braço e mirar com o outro).

`stretch: [1.0, 2.0, 1.0]` estica o modelo por eixo, e o `Collider::mesh` ou `hull` feito dele.

`query` lista os clipes de cada modelo em `models`; pedir um que não existe deixa o modelo parado, e `describe` avisa `no_clip` com a lista dos que há. Um clipe sem nome é o seu número: `"0"`.

`Color` no objeto tinge o modelo.

Rig do Blender: exporte o `.glb` com os padrões. Ossos e pesos valem até 4 por vértice, e as curvas tocam como no arquivo. Cada clipe começa na sua primeira chave, então o laço não para no primeiro quadro. Expressões por *shape keys* não tocam (`morph_targets`).

## Arquivos

Ponha modelos e sons na pasta `resources/` do jogo: são lidos em outra thread e **recarregam com o jogo aberto**. Embutidos (`load_model(include_bytes!(..))`, `load_sound`) só mudam compilando.

```rust
use cryless::{Model, Pos, Sound, World};

/// Entra numa fase. Pedir o mesmo nome de novo devolve o mesmo modelo: nada acumula.
fn enter(w: &mut World) -> (Model, Sound) {
    let tree = w.model_file("forest/tree.glb");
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

## Cozinhar texturas

`cle cook heroi_original.glb resources/heroi.glb` grava o mesmo modelo com as texturas já comprimidas: um quarto da memória da placa e sem decodificar ao carregar. O jogo carrega igual. A cor perde um pouco, então guarde o original fora de `resources/`; o arquivo pronto é maior em disco. Placa que não lê a compressão usa as imagens originais, que continuam dentro dele.

## Cozinhar texturas

`cle cook pasta_do_jogo originais/heroi.glb resources/heroi.glb` grava o mesmo modelo com as texturas já comprimidas: um quarto da memória da placa e sem decodificar ao carregar. Os caminhos partem da pasta do jogo, e o jogo carrega o arquivo pronto como qualquer modelo. A cor perde um pouco, então guarde o original fora de `resources/`; o arquivo pronto é maior em disco. Placa que não lê a compressão usa as imagens originais, que continuam dentro dele.
