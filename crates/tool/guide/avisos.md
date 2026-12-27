## Avisos do `describe`

A lista `warnings` diz o que parece errado agora. Cada item tem um `code`:

| `code` | O que quer dizer |
| --- | --- |
| `left_world` | um `Body` saiu do mundo e foi desligado |
| `walker_off_camera` | um `Walker` fora do quadro |
| `overlap` | os dois objetos de `ids` estão um dentro do outro, `depth` metros. Um deles tem de ser `Body` ou `Walker`; `Sensor` não conta. Olhe antes do primeiro passo, quando mais de 1 cm já conta: depois a física separa os corpos, e só aparece o que passa de 20 cm |
| `text_overlap`, `text_shrunk`, `text_not_drawable` | textos um sobre o outro, texto reduzido para caber, letra que a fonte não tem |
| `model_ignored` | o arquivo do modelo tem recursos que a engine não mostra. Sai uma vez por modelo carregado; `model` é a posição dele em `models` de `query` |
| `memory_high` | os arquivos carregados passam de 1 GB; `bytes` diz quanto de cada tipo. Carregue por `model_file` e `sound_file` e use `unload` no que não está em uso |
| `no_color` | o objeto não tem `Color` |
| `no_position`, `no_collider` | falta `Pos`, ou `Collider` em quem tem física |
| `no_role` | `Collider` sem `Body`, `Walker`, `Solid` ou `Sensor` |
| `no_solid` | `Carry` sem `Solid` |
| `mesh_body` | `Collider` de malha em `Body` ou `Walker` |
| `bad_joint` | um `Joint` que não vale; `why` diz o motivo |
| `bad_gravity` | `gravity` do mundo com número que não serve |
| `no_owner`, `attach_cycle`, `attached_physics` | `Attach` a um objeto que não existe, em círculo, ou em quem tem `Body` ou `Walker` |
| `bad_value` | número que não serve: massa ou tamanho 0 ou negativo, `NaN`. O objeto fica fora da física, ou o `Walker` não anda |
| `conflict` | duas peças que brigam em `parts`; vale a de `used` |
| `tilted_walker` | `Walker` com `Rotation` em X ou Z: a forma fica deitada |
| `no_walker`, `no_path` | `Follow` sem `Walker`, ou sem caminho |
| `no_light`, `light_off` | nada ilumina a cena; `Light` com `range` 0 |
| `bad_camera` | sem câmera (`fov_degrees` e `span` 0, como o mundo nasce), abertura fora de 0 a 180 ou `span` negativo |
| `text_off_screen` | posição de texto fora de 0 a 1 |
| `no_clip`, `no_model` | clipe que o modelo não tem (`has` lista os que há); `asset` inválido |
| `no_bone` | uma `Layer` num osso que o modelo não tem; `has` lista até 64 dos que há |
| `not_registered` | componente sem `register`: some de `query` e do jogo salvo |

Em `describe`, um objeto com `hidden_by` tem o centro atrás de outro, mesmo com `view` `inside`. Só conta o que tem colisão.

`bad_effect`: o passe `pass` de `World::passes` não compila e não é desenhado; `error` traz o erro do shader.

`effects_off`: o jogo ligou um efeito sem a feature `effects`, e nada dele é desenhado.

`no_effect`: `what` está ligado e não muda a imagem; `needs` diz do que ele precisa. Quando é de objetos, `ids` traz até 5 deles e `total` quantos são. `set` também responde com ele. Ligue o que falta ou tire a opção.

Em `model_ignored`, `ignored` traz `second_uv`, `nearest_filter`, `morph_targets`, `more_than_4_joints`, `cameras` ou o nome de uma extensão glTF.
