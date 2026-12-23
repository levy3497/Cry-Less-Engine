# Testar Systems

O projeto [Systems](../../examples/projects/systems/README.md) demonstra a composição de sistemas. Ele mostra um ator animado que atravessa um sensor, para diante de uma parede e libera uma interação que muda a cor e a posição de um objeto.

## Jogar pelo teclado

```sh
cargo run --locked -- game play --project examples/projects/systems --backend vulkan
```

Ande com WASD ou as setas e aperte E depois de entrar no sensor. O relógio começa na primeira tecla. Esta cena termina em 120 ticks (2 s); o título mostra o resultado e R reinicia. Esc ou o botão de fechar encerram, e o terminal mostra uma linha JSON.

## Abrir a janela

Na raiz do repositório, execute:

```sh
cargo run --locked -- session --project examples/projects/systems --captures target/captures --backend vulkan --role player
```

Cole os dois pedidos abaixo, **um por vez**, no mesmo terminal. A resposta de `run.start` contém `data.run_id`, o identificador da execução.

```jsonl
{"schema":1,"request_id":"1","op":"project.open"}
{"schema":1,"request_id":"2","op":"run.start","project_id":"systems","scene_id":"room","control":"commanded"}
```

## Mover, interagir e reiniciar

Substitua `RUN` pelo identificador retornado. Cole as linhas **uma por vez** e confira `ok: true` antes de avançar.

```jsonl
{"schema":1,"request_id":"3","op":"game.step","run_id":"RUN","round_id":1,"expected_step":0,"direction":"D","steps":60}
{"schema":1,"request_id":"4","op":"game.action","run_id":"RUN","round_id":1,"expected_step":60,"action":"interact","steps":1}
{"schema":1,"request_id":"5","op":"game.events","run_id":"RUN","limit":128}
{"schema":1,"request_id":"6","op":"game.reset","run_id":"RUN","round_id":1,"expected_step":61}
{"schema":1,"request_id":"7","op":"run.stop","run_id":"RUN"}
```

O primeiro passo termina perto de X = 0,65 m e retorna o sinal `entered`. A ação retorna no passo 61, atribui o material `active` ao objeto `visual-only` e emite `click`. A consulta de eventos conserva o passo e, para repetir comandos depois do reset, use a nova rodada retornada por `game.reset`.

Em `commanded`, envie `game.step` para movimentar o ator. Com `"control":"hybrid"` em `run.start`, a tecla E também aciona a interação depois de entrar no sensor. A direção ainda é enviada por `game.step`. Para validar a lógica sem janela, acrescente `"headless":true` a `run.start` e mantenha `"control":"commanded"`. Use o perfil `evaluator` se precisar solicitar uma captura por `run.capture`.
