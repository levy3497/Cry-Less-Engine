# Guia curto para agentes

Um projeto é uma pasta com `cryless.json`, `scene-<nome>.json` e, se precisar, `assets/`. O esquema de `scene-<nome>.json` está em [cena.schema.json](../referencia/cena.schema.json). Campo desconhecido é recusado. O esquema confere nomes e tipos; a engine confere os limites e as referências.

`cryless project new PASTA` cria um projeto mínimo.

## Exemplo completo

`cryless.json` (`id` igual ao `project_id` da cena; `startup.snapshot` é o `<nome>` do arquivo):

```json
{"schema":2,"id":"demo","assets":[],"startup":{"snapshot":"main"}}
```

`scene-main.json` (ator, chão, duas caixas empurráveis de um modelo e uma bola):

```json
{"schema":2,"project_id":"demo","state":{
 "id":"main",
 "camera":{"position":[0,8,9],"target":[0,0,0],"fov_y_degrees":45},
 "sun":{"direction":[-0.4,-1,-0.3],"color":[1,1,1],"intensity":1,"shadows":true},
 "environment":{"floor":false,
  "palette":{"ground":{"rgb":[70,120,70]},"hero":{"rgb":[60,140,230]},"wood":{"rgb":[200,150,80]},"ball":{"rgb":[200,60,60]}},
  "assignments":{"floor":"ground","actor":"hero","ball":"ball"}},
 "meshes":[{"id":"slab","box":[12,0.2,10]},{"id":"hero","box":[0.8,0.8,0.8]},{"id":"cube","box":[0.8,0.8,0.8]},{"id":"round","sphere":0.5}],
 "models":{"crate":{"mesh":"cube","finish":"wood","collider":{"kind":"dynamic","mass_kg":5,"shape":{"type":"box","half_extents_m":[0.4,0.4,0.4]}}}},
 "objects":[
  {"id":"floor","mesh":"slab","transform":{"position":[0,-0.1,0]}},
  {"id":"actor","mesh":"hero","transform":{"position":[-3,0.4,0]}},
  {"id":"crate-a","model":"crate","transform":{"position":[0,0.4,0]}},
  {"id":"crate-b","model":"crate","transform":{"position":[1.5,0.4,1]}},
  {"id":"ball","mesh":"round","transform":{"position":[2,0.5,-2]}}
 ],
 "physics":{"actor":"actor","speed_m_s":3,"colliders":[
  {"entity":"floor","kind":"static","shape":{"type":"box","half_extents_m":[6,0.1,5]}},
  {"entity":"actor","kind":"kinematic","shape":{"type":"box","half_extents_m":[0.4,0.4,0.4]}}
 ]}
}}
```

## Regras que evitam erro

- **Eixos:** Y para cima, metros. A câmera olha de `position` para `target`.
- **Rotação:** graus, aplicados em X, depois Y, depois Z. O colisor gira junto. `[0,0,20]` sobe para +X.
- **Formas:** não há cilindro. Use `box` ou `triangles`.
- **IDs:** 1 a 64 caracteres entre letras, números, `_` e `-`.
- **Malhas:** `box:[largura,altura,profundidade]`, `plane:[largura,profundidade]` (virado para cima, uma face só), `sphere: raio` com `segments` opcional (3 a 64). `center` desloca a forma. Ou `triangles`.
- **Objeto:** `mesh` ou `model`, nunca os dois. Sem nenhum, é um cubo de lado 2.
- **Cor:** `environment.palette` declara; `environment.assignments` liga o ID do objeto ao nome da cor. Objeto com `model` recebe o `finish` e o `collider` do modelo; uma atribuição ou um colisor com o ID do objeto substitui só o daquela instância.
- **`floor`:** `true` desenha um chão decorativo em y = -1, sem colisão. Para pisar ou apoiar caixas, declare um objeto e um colisor.
- **Padrões (pode omitir):** `position` e `rotation_degrees` zero, `scale` um, `cast` e `receive` verdadeiros, `offset_m` zero, `enabled` verdadeiro.
- **Física:** um só colisor `kinematic`, o do `actor`. Ele não vem de modelo. `half_extents_m` é a metade do tamanho da caixa. A escala de um objeto com colisor é igual nos três eixos. Caixas `dynamic` não começam sobrepostas. São até 32 colisores e 16 dinâmicos.
- **Ator:** `speed_m_s` é obrigatório. Ele desliza nos obstáculos e sobe rampas suaves. Sem as opções abaixo, não há pulo, queda nem diagonal.
- **Atrito e quique:** colisores `static` e `dynamic` aceitam `"friction"` (0 a 2, padrão 0,5) e `"restitution"` (0 a 1, padrão 0); no contato vale a média dos dois lados. O ator não usa.
- **Queda, pulo e diagonal:** em `physics`, `"gravity_m_s2":9.8` faz o ator cair; `"jump_m_s":4` (exige a gravidade) faz Espaço pular, só do chão; `"diagonal":true` combina duas direções sem andar mais rápido. Uma ação ligada a `Space` em `bindings` tem prioridade. Em `game.step`, use `"jump":true` e as direções `WA`, `WD`, `SA`, `SD`. A altura do pulo é cerca de `jump_m_s² / (2 × gravity_m_s2)`. Sem chão, o ator para em y = -1000: para perder ao cair, ponha um `sensor` com gatilho lá embaixo.
- **Luzes:** `sun` é a única com sombra. `ambient` e até 4 `lights` são opcionais.
- **Luz pontual:** `{"position":[0,3,0],"color":[0.2,0.4,1],"intensity":4,"range":8}`. Cores de luz vão de 0 a 1; `rgb` de cor de objeto vai de 0 a 255. `sun` é opcional e `shadows` é falso por padrão. `ambient` é 0,18 por padrão.
- **`cryless.json`:** `assets` pode ser omitido.

## Lógica

`program` declara `actions` (`move_to`, `camera`, `material`, `signal`, `requires`, `outcome`, `save`, `play`, `cue`), `bindings` de tecla para ação (`"KeyE":"abrir"`), `sensors`, `timeline`, `texts` e `duration`, em passos de 1/60 s. WASD e setas movem o ator; Espaço pula, se a cena declarar. R reinicia. Veja [cenas](../referencia/cenas.md) e os [exemplos](../../examples/projects).

Contar: `"counters":{"keys":0}`, ação `"add":["keys",1]` e condição `"at_least":["keys",3]`. Um gatilho executa uma ação quando o ator entra no sensor:

```json
"physics":{"triggers":[{"sensor":"key1","action":"take"},{"sensor":"door","action":"open"}]},
"program":{"counters":{"keys":0},
 "actions":{"take":{"add":["keys",1]},"open":{"at_least":["keys",3],"outcome":"success"}},
 "texts":[{"text":"Chaves {keys}/3","position":[0.5,0.08]}]}
```

Cada `sensor` é um objeto com colisor `"kind":"sensor"`. Para pegar uma vez, a ação tira o objeto do jogo: `"take":{"add":["keys",1],"remove":["key1"]}`. O gatilho repete a cada entrada. `run.describe` e o relatório mostram `counters`.

`remove` tira objetos do jogo: somem, não colidem, não sentem. `create` os devolve no lugar declarado. `program.absent` lista os que começam fora. Só valem objetos já declarados em `objects`, e nunca o ator.

Fases: `"actions":{"next":{"scene":"level2"}}` encerra a cena e abre `scene-level2.json`, do mesmo projeto. Contadores e objetos começam como a nova cena declara; o progresso salvo continua. R reinicia a fase atual. No MCP, a resposta já traz o novo `game_id`, `step` 0 e o novo `round_id`.

Para a câmera seguir o ator: `"physics":{"camera_follow":true,...}`. Enquadre o ator em `camera` como ele deve aparecer; a câmera anda junto.

Inimigo que anda sozinho: `"physics":{"patrols":[{"entity":"wolf","to":[[3,0.4,2]],"speed_m_s":1.5}]}`. Ele sai do lugar declarado, passa pelos pontos de `to` e volta, sem parar. Para perder ao tocar, dê a ele um colisor `"kind":"sensor"` e um gatilho: `{"sensor":"wolf","action":"caught"}` com `"caught":{"outcome":"failure"}`.

**Gatilhos:** `physics.triggers` roda uma `action` (ou levanta um `signal`) quando algo entra num objeto com colisor `sensor`. Com `"exit":"acao"`, ela roda quando o objeto sai (placa que solta); `"cancel":"acao"` numa ação desarma o temporizador dela. Sem `by`, só o ator dispara. Com `"by":["caixa","guarda"]`, só os objetos listados (ponha `actor` na lista se ele também vale). Cada um precisa de um colisor. Uma patrulha precisa de um colisor `sensor`. Dois gatilhos no mesmo sensor não repetem objeto.

**Condições:** `at_least` (>=), `equals` (=) e `below` (<) recebem `["contador",valor]`; `requires` pede um sinal. Todas precisam valer. `otherwise` nomeia a ação que roda no lugar quando falham.

**Temporizador:** `"after":[180,"fechar"]` roda `fechar` 180 passos (3 s) depois desta ação. Pedir de novo reinicia a espera. R zera.

Vidas, sem `timeline`: a ação do gatilho tira uma vida e confere no passo seguinte.

```json
"counters":{"vidas":3},
"actions":{
 "dano":{"add":["vidas",-1],"after":[1,"conferir"]},
 "conferir":{"equals":["vidas",0],"outcome":"failure"}
}
```

Trocar de câmera e voltar são duas ações e duas teclas: `"actions":{"perto":{"camera":{"position":[0,4,5],"target":[0,0,0],"fov_y_degrees":45}},"longe":{"camera":{"position":[0,8,9],"target":[0,0,0],"fov_y_degrees":45}}}` e `"bindings":{"KeyE":"perto","KeyQ":"longe"}`. `duration` é opcional.

Texto: `"texts":[{"text":"Olá","position":[0.5,0.08]}]`. `position` é o **centro** da linha, de 0 a 1, a partir do canto superior esquerdo. `size` é 2 (1 a 8), `color` é branco, `from` é 0 e sem `until` não some.

## Editar pelo MCP com poucos bytes

1. `project_open` devolve `project_id` e o nome da cena.
2. `scene_page` com `ids` lê só os objetos pedidos, com `revision` e `scene_id`.
3. `scene_edit` com `expected_revision` muda só o informado. Devolve `changed`, `removed` e a nova `revision`.
4. `run_start` e `run_describe` conferem o resultado em texto, sem captura.
5. `run_stop` e `scene_save` guardam. O nome novo do snapshot vem na resposta.

Use `scene_state` só quando precisar da cena inteira. A descrição textual é útil para verificar comportamento e enquadramento aproximado, não iluminação, oclusão ou pose deformada. Em erro, leia `code`, `cause`, `field` e `action`.
