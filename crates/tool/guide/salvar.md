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

A física vai junto: o jogo carregado segue igual ao que continuou (velocidade, giro, contatos).

Salva componentes e globais (todos registrados, senão falha), as mudanças que o próximo passo vai ler, a câmera, o céu, a gravidade, o sorteio e as músicas em repetição (com `Sound::resume`, todo som, de onde estava).

`w.has_save("slot-1")`, num `tick`, diz se há o save, para mostrar "Continuar".

`Game::new().saves("meu-jogo").options::<Opcoes>()` lembra o volume geral, a tela cheia e o global `Opcoes` (seu: teclas, dificuldade; precisa de `Default`). Save não mexe neles; ferramenta e testes não gravam disco.

O arquivo antigo continua carregando quando o jogo muda: campo removido é ignorado, e campo novo entra em 0 (ou vazio) se tiver `#[serde(default)]` ou for `Option`. Sem isso, `save_error` diz qual. Remover ou renomear componente recusa o arquivo; para renomear um campo, use `#[serde(alias = "nome_antigo")]`.
