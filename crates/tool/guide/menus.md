## Menus

Menus são do [`egui`](https://docs.rs/egui/0.38.1) (feature `ui`), refeitos em todo passo dentro de um `tick`: `egui::Area::new(..).show(&w.ui(), ..)`.

- `describe` lista os widgets do último passo em `ui`: `{"role":"Button","label":"Jogar","rect":[x,y,largura,altura]}`, em pixels de `frame`. Texto digitado, caixa marcada e número de barra vêm em `value`; o texto de um `Label` também. `disabled` marca o que não aceita clique.
- Janela nova leva um ou dois passos; só `click` já espera.
- A tela tem sempre 540 pontos de altura.
- O jogo também recebe as teclas e o mouse. Antes de usá-los, pergunte se o menu os quer, depois de mostrar o menu no mesmo passo: `ui.is_pointer_over_egui() || ui.egui_is_using_pointer()` para o mouse e `ui.egui_wants_keyboard_input()` para o teclado.
- Um cursor preso não chega aos menus, e o clique depois do Esc o prende de novo. Chame `w.capture_cursor(false)` enquanto o menu estiver aberto.

## Pausa e menus

A aparência do menu é do jogo. Antes do código, decida em comentário: de que material é este mundo, onde o menu fica na tela e como se vê o item escolhido. "Janela cinza no centro" não é resposta, e uma coluna de botões também é só uma das formas. Use `egui::Area`, que não tem moldura, desenhe cada item e confira com um `shot`:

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

fn pause_menu(w: &mut cryless::World, tamanho: Vec2) {
    if w.just_pressed("escape") {
        w.pause(!w.paused());
    }
    if !w.paused() {
        return;
    }
    egui::Area::new(egui::Id::unique("pausa")).show(&w.ui(), |ui| {
        if item(ui, "Continuar", tamanho, |p, area, on| {
            // O seu desenho: formas do `Painter`, texto, cores do mundo.
        })
        .clicked()
        {
            w.pause(false);
        }
    });
}
```

## Fonte própria

A fonte é parte do visual: não deixe a padrão. Ponha um `.ttf` ou `.otf` em `resources/` e registre no `setup`:

```rust
use cryless::egui::{FontData, FontDefinitions, FontFamily, FontId};

/// No `setup`: `fonte(w, include_bytes!("../resources/titulo.ttf"))`.
fn fonte(w: &mut cryless::World, arquivo: &'static [u8]) {
    let mut fontes = FontDefinitions::default();
    fontes.font_data.insert("titulo".into(), FontData::from_static(arquivo).into());
    fontes.families.insert(FontFamily::Name("titulo".into()), vec!["titulo".into()]);
    w.ui().set_fonts(fontes);
}

/// Use no `Painter` (`p.text`) ou em `RichText::font`.
fn titulo(tamanho: f32) -> FontId {
    FontId::new(tamanho, FontFamily::Name("titulo".into()))
}
```

- Use só fonte com licença livre (OFL, por exemplo) e ponha a licença num arquivo `LICENSE-fonte.txt` do projeto, que vai no pacote. **Não copie fontes do sistema.** Se não houver fonte no projeto, peça uma ao dono, sugerindo qual combina.
- Confira se ela tem os acentos.
- O componente `Text` usa sempre a fonte padrão: texto com a sua fonte é desenhado no `egui`.
