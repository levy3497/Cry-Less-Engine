# Cenas por JSON

A CLI em lote e os pedidos da sessão usam esquema 1. Manifestos e snapshots de projeto usam esquema 2, com referências ao catálogo. Para começar, use o [guia curto](../guias/agentes.md) e o [JSON Schema](cena.schema.json).

## Compatibilidade

Uma versão de `schema` que o binário não lê é recusada com `file`, `field`, `found` e `expected`. Manifestos aceitam 1 (sem cena de startup, assets ou cues) e 2; snapshots de projeto usam 2. A forma longa (triângulos e valores padrão escritos) continua abrindo. Contratos removidos são recusados com o campo em `detail`:

| Recusado | Migração |
| --- | --- |
| `state.rules` e `game replay` | [ADR 0031](../decisoes/0031-remove-grid-game.md) |
| `material` `barrier`, `goal`, `asphalt`, `sidewalk`, `facade` | [ADR 0032](../decisoes/0032-remove-named-materials.md) |

O campo opcional `state.physics` associa formas primitivas a IDs de entidades, independentemente das malhas. O projeto [kinematic](../../examples/projects/kinematic/README.md) e o [contrato de colisores](../decisoes/0017-entity-colliders.md) descrevem metros, offset local, escala uniforme, filtros, limites, controle a60Hz e eventos. `physics` e `program` podem compor uma agenda conforme o [ADR 0018](../decisoes/0018-composed-simulation.md). O formato `rules` foi removido pelo ADR 0031; a caminhada simples ainda existe como controlador separado.

`kind: "dynamic"` cria um corpo que o ator empurra, com gravidade e `mass_kg` opcional de 0,1 a 1000 (padrão 10). São no máximo 16, dentro dos 32 colisores. Corpos `static` e `dynamic` aceitam `friction` (0 a 2, padrão 0,5) e `restitution` (0 a 1, padrão 0); no contato vale a média dos dois lados. O ator e os sensores não usam esses valores ([ADR 0052](../decisoes/0052-surface-values.md)). Veja o projeto [crates](../../examples/projects/crates/README.md) e o [ADR 0039](../decisoes/0039-dynamic-bodies.md).

`physics.patrols` leva um objeto em laço pelos pontos de `to`, a `speed_m_s` ([ADR 0048](../decisoes/0048-patrol.md)). Com colisor `sensor`, só avisa quem entra. Com colisor `kinematic`, é uma plataforma ou porta móvel: leva o ator que está em cima, empurra o ator e as caixas no caminho, e não carrega caixas apoiadas nela ([ADR 0061](../decisoes/0061-kinematic-patrols.md)).

`cryless scene --stdin` recebe um documento JSON em UTF-8 até o fim da entrada. `--inspect` aplica e valida as operações sem abrir janela. A resposta é uma única linha JSON. Não existe sessão persistente entre processos. Para continuar uma edição, envie `data.state` como o próximo `state`.

## Editar a cena em sessão

Com a execução parada, envie `scene.edit` com `project_id`, `scene_id`, `expected_revision` e a mesma lista `ops` da CLI. Obtenha a revisão em `scene.page` ou `scene.state`. A engine valida a sequência numa cópia e só instala o resultado ao final. Uma falha de operação informa `operation_index` (base zero). Uma falha ou conflito preserva estado, revisão e referências.

A resposta traz só a nova `revision`, os objetos em `changed`, os IDs em `removed` e `camera` se mudou ([ADR 0043](../decisoes/0043-read-and-edit-parts.md)). Para mudar um objeto, leia-o com `scene.page` e `ids`, e use a `revision` e o `scene_id` da resposta. Não é preciso `scene.state`.

A edição mantém as definições das malhas ao remover a última referência. Ao iniciar novamente, o renderer prepara as malhas usadas. Para liberar todas as definições da cena parada, use `scene.release`. O [guia MCP](mcp.md) descreve como consultar uma edição após perder a resposta.


### Materiais de objeto

O campo opcional `material` está disponível nos objetos e na operação de adicionar objeto. Os valores aceitos são `panel` para o painel texturizado, `fur_shell` e `fur_cards`. Sem `material`, cor de asset ou acabamento atribuído, o objeto é cinza liso ([ADR 0033](../decisoes/0033-neutral-defaults.md)). Outras aparências usam `environment.palette`. Os nomes `barrier`, `goal`, `asphalt`, `sidewalk` e `facade` saíram ([ADR 0032](../decisoes/0032-remove-named-materials.md)).

## Executar

Na raiz, depois de `cargo build --locked`, use o [exemplo de dois objetos](../../examples/scenes/pair.json). Escolha um destino novo para a captura.

PowerShell:

```powershell
$scene = Get-Content examples/scenes/pair.json -Raw
$result = $scene | .\target\debug\cryless.exe scene --stdin --inspect | ConvertFrom-Json
if (-not $result.ok) { throw $result.error.cause }
$request = @{
    schema = 1
    state = $result.data.state
    ops = @(@{ op = 'remove'; id = 'left' })
}
$request | ConvertTo-Json -Depth 12 | .\target\debug\cryless.exe scene --stdin --capture single.ppm
```

Linux:

```sh
target/debug/cryless scene --stdin --inspect < examples/scenes/pair.json
target/debug/cryless scene --stdin --capture pair.ppm < examples/scenes/pair.json
```

Omitir `--stdin` mantém a demonstração Orbit. `cryless scene --inspect` devolve o estado inicial dela. Cenas fornecidas pelo agente usam a câmera estática especificada. As opções de captura, contagem, backend e [resolução](../guias/desenvolvimento.md#cena-orbit) pertencem à execução gráfica e são rejeitadas com `--inspect`.

## Entrada

```json
{
  "schema": 1,
  "state": {
    "id": "principal",
    "camera": {"position":[3,3,6],"target":[0,0,0],"fov_y_degrees":40},
    "objects": []
  },
  "ops": [
    {"op":"add","object":{"id":"alvo","transform":{"position":[0,0,0],"rotation_degrees":[0,0,0],"scale":[1,1,1]}}},
    {"op":"transform","id":"alvo","transform":{"position":[0,0,0],"rotation_degrees":[0,30,0],"scale":[1,1,1]}},
    {"op":"camera","camera":{"position":[4,2,6],"target":[0,0,0],"fov_y_degrees":50}}
  ]
}
```

- `ops` é opcional. A ordem é significativa. `add` exige um ID livre. `transform` altera somente os campos informados. `camera` substitui a câmera completa. `{"op":"remove","id":"alvo"}` remove pelo ID. Índices da lista não são identificadores.
- IDs da cena e dos objetos aceitam 1 a 64 caracteres ASCII alfanuméricos, hífen e sublinhado. IDs de objetos são únicos por cena e distinguem maiúsculas de minúsculas.
- Registros como cena, câmera, transformação e malha exigem objetos JSON com campos nomeados. Use listas para coleções, vetores e faces.
- Vetores XYZ usam f32, com Y para cima. Os limites numéricos se aplicam após converter o número para f32. A CLI, a sessão e o MCP delegam essa validação à engine. Sem `mesh` nem `model`, cada objeto é um cubo com lado inicial 2 e origem no centro. Aplica-se escala local, rotações em graus nos eixos X, Y e Z nessa ordem e, por último, translação. Posições e alvo aceitam componentes entre −1000 e 1000, rotações entre −360 e 360 e escalas entre 0,001 e 100.
- A câmera é perspectiva. O campo vertical aceita de 10 a 120 graus. A distância no plano XZ entre posição e alvo deve ser pelo menos 0,001 para definir o eixo horizontal.
- Cada pedido admite até 65.536 bytes, com até 128 operações em `ops`. Campos desconhecidos, referências ausentes e estados inválidos interrompem o lote inteiro antes da criação da janela. Nenhuma operação lê caminhos, executa comandos ou carrega shaders externos.

## Resultado e recuperação

Em sucesso, saída 0, `data.state` é o estado efetivo. A inspeção devolve `frame: 0`. Na renderização, a resposta inclui o último quadro e os [diagnósticos gráficos](../guias/desenvolvimento.md#cena-orbit). A captura é definida pelo chamador na CLI, fora do JSON. O arquivo deve ser novo e estar em diretório confiável.

Falhas de entrada saem com código 2 e `error.stage` igual a `input`. Verifique `error.code` (input, input_limit, invalid_json, schema, invalid_scene, invalid_id, invalid_transform, invalid_camera ou not_found), causa e ação. Erros de leitura do JSON incluem linha e coluna. Erros semânticos de operação incluem `operation_index` a partir de zero. Reenvie o pedido corrigido com o último estado válido. Nenhum estado parcial é devolvido.

## Malhas opcionais

Em `state.meshes`, declare definições como `{"id":"face","triangles":[[[0,0,0],[1,0,0],[0,1,0]]]}`. Cada objeto pode usar `"mesh":"face"`, inclusive em `add`. Omitir o campo seleciona o cubo. O valor nulo é inválido. A lista de definições é fixa durante o lote.

### Formas prontas

Uma entrada pode trocar `triangles` por uma forma ([ADR 0040](../decisoes/0040-ready-shapes.md)). Salvar e `scene.state` devolvem a forma curta. `extend` sobre uma forma a converte em triângulos.

| Campo | Valor | Resultado |
| --- | --- | --- |
| `box` | `[largura, altura, profundidade]` | 12 triângulos |
| `plane` | `[largura, profundidade]` | 2 triângulos, virados para +Y |
| `sphere` | raio | 224 triângulos com o padrão de 16 segmentos |
| `segments` | 3 a 64, só em `sphere` | mais ou menos faces |
| `center` | `[x, y, z]`, padrão na origem | desloca a forma dentro da malha |

```json
{"id":"wall","box":[8.4,0.4,0.2],"center":[0,0.2,0]}
```

Cada malha usa exatamente um entre `triangles`, `box`, `plane` e `sphere`. Tamanho zero, negativo ou acima de 2000 retorna `invalid_mesh`. Os vértices e o orçamento seguem as regras abaixo.

- IDs únicos entre malhas seguem a sintaxe dos objetos. Cada triângulo usa três posições locais XYZ de −1000 a 1000. A frente segue a ordem anti-horária vista de fora. A engine calcula o produto vetorial em f64 a partir das posições f32, com a mesma origem para as três permutações cíclicas. O quadrado do comprimento deve ser pelo menos 1e−12. A normal plana é normalizada na CPU e enviada à GPU.
- Exige-se pelo menos um triângulo por malha e a cena deve respeitar o orçamento do operador. O teto de 65.536 bytes continua valendo, inclusive ao reenviar o estado. A representação decimal da resposta pode ser maior que a entrada. Veja a [recuperação sem perda](#continuar-uma-edição-perto-do-limite).
- `invalid_asset_id` sinaliza ID inválido ou duplicado, `asset_not_found` indica referência ausente, `invalid_mesh` sinaliza lista vazia ou face inválida e `asset_limit` indica excesso de definições ou faces. Quando aplicável, consulte `asset_id` e `triangle_index` a partir de zero. Tipos e dimensões incorretos seguem os erros de estrutura do transporte.
- `data.assets` traz ID, tipo, triângulos por definição, referências e estado. `loaded` indica dados validados em CPU. `prepared` indica preparação das malhas usadas pela execução. `data.mesh.triangles` conta as faces da cena com multiplicidade, sem o piso. `data.mesh.draws_per_pass` conta os desenhos de base antes do descarte, incluindo o piso. `data.uploads` informa bytes lógicos de posições e escritas e bytes dos parâmetros de cena acumulados por execução. A textura não integra esses contadores.

No PowerShell, após compilar, execute na raiz com um destino novo.

```powershell
$doc = Get-Content examples/scenes/pyramids.json -Raw
$doc | target/debug/cryless.exe scene --stdin --inspect
$doc | target/debug/cryless.exe scene --stdin --frames 3 --capture twins.ppm
```

No Linux use `target/debug/cryless scene --stdin --inspect < examples/scenes/pyramids.json`. Para renderizar substitua `--inspect` por `--frames 3 --capture twins.ppm`.

## Modelos reusáveis

`state.models` declara uma vez o que várias instâncias usam ([ADR 0041](../decisoes/0041-reusable-models.md)). O objeto diz `"model"` e só repete o que é dele.

```json
"models": {"crate": {"mesh":"cube","finish":"wood","collider":{"kind":"dynamic","mass_kg":5,"shape":{"type":"box","half_extents_m":[0.5,0.5,0.5]}}}},
"objects": [{"id":"a","model":"crate","transform":{"position":[2,0,0],"rotation_degrees":[0,0,0],"scale":[1,1,1]}}]
```

| Campo do modelo | Uso |
| --- | --- |
| `mesh` | ID de `meshes` ou de `resources`. Sem ele, o cubo |
| `finish` | entrada de `environment.palette`. `environment.assignments` do objeto tem prioridade |
| `collider` | `kind` (`static`, `dynamic` ou `sensor`), `shape` e, se preciso, `offset_m`, `group`, `mask`, `mass_kg`, `friction` e `restitution`. Exige `physics` na cena |

Cada objeto é uma instância com ID e `transform` próprios. Para ajustar só uma, declare em `environment.assignments` outro acabamento, ou em `physics.colliders` um colisor com o ID dela: ele substitui o do modelo por inteiro, sem misturar campos ([ADR 0053](../decisoes/0053-instance-overrides.md)).

São até 64 modelos. Um objeto com `model` não aceita `mesh`. Nome inexistente retorna `invalid_model` com o campo em `field`; ao abrir um projeto, também `file`. Os colisores vindos de modelos contam nos limites de física. Salvar, `scene.state` e `scene.page` devolvem a forma curta.

## Valores padrão

Campos com o valor padrão podem ser omitidos e não são escritos de volta ([ADR 0042](../decisoes/0042-default-values.md)).

| Campo | Padrão |
| --- | --- |
| `transform` e suas partes | `position` e `rotation_degrees` zero, `scale` um |
| acabamento `cast`, `receive` | `true` |
| acabamento `checker`, `unlit` | `false` |
| colisor `offset_m`, `enabled`, `group`, `mask` | zero, `true`, 1, todos os bits |

Na operação `transform`, só os campos informados mudam. Para voltar ao padrão, informe o valor.

## Continuar uma edição perto do limite

O limite de 65.536 bytes vale para o **pedido inteiro**. Na CLI conte o JSON UTF-8, inclusive espaços e quebras de linha até EOF. Uma resposta pode ser maior. Conserve o último estado válido até receber sucesso. Para reenviar, use somente `{"schema":1,"state":...}` e, quando necessário, acrescente `ops`. Não inclua os metadados da resposta.

A saída continua usando listas. Os decimais recuperam o valor f32 armazenado. A escrita original e a precisão extra de um número de entrada f64 não fazem parte do estado. Preserve o sinal de zero se precisar de igualdade bit a bit. Por exemplo, JSON.stringify converte −0 em 0. Uma reescrita de expoentes também pode aumentar o documento.

Se o pedido exceder o teto, use a opção de entrada `"triangles":"f32le:..."` em cada malha. Após o prefixo, envie Base64 padrão sem espaços dos nove f32 little-endian por face, em ordem de face, vértice e componente XYZ. Cada face ocupa exatamente 36 bytes binários ou 48 caracteres, sem padding. Continuam valendo os limites agregados, finitude, área e referências. O formato usa posições explícitas. Um bloco malformado indica etapa `input` e pode identificar `asset_id`, `mesh_index`, `triangle_index` e `reason`. Os motivos incluem `missing_prefix`, `incomplete_triangle` e `invalid_base64`.

Exemplo Node.js na raiz, com `state` retirado de uma resposta bem-sucedida. O [helper](../../tools/benchmarks/replay.mjs) recebe o estado com listas e preserva o original.

```js
import { packState } from "./tools/benchmarks/replay.mjs";

function request(state, ops = []) {
  const encode = state => JSON.stringify({ schema: 1, state, ...(ops.length ? { ops } : {}) });
  let text = encode(state);
  if (Buffer.byteLength(text) > 65536) text = encode(packState(state));
  if (Buffer.byteLength(text) > 65536) throw Error("Reduza o lote de operações");
  return text; // enviar sem acrescentar LF
}
```

O [ADR 0007](../decisoes/0007-scene-replay.md) delimita a garantia para estado sem operações. Nenhum cliente deve presumir que 128 edições cabem. Se faltar espaço, reduza o lote. Dividir um lote muda a fronteira de atomicidade. Se todas as operações precisam ser indivisíveis, mantenha o original e reformule o pedido. Um erro de entrada não instala estado nem inicia renderização. Se uma escrita excessiva encontrar o pipe fechado, leia também stdout e o código de saída.

### Luz direcional opcional

O exemplo [solar.json](../../examples/scenes/solar.json) usa `state.sun`. O vetor `direction` aponta no sentido de propagação da luz, com Y para cima. Seu comprimento deve ficar entre 1e-6 e 1e6. A direção é normalizada para o cálculo difuso. `color` contém RGB linear em [0, 1] e `intensity` aceita de 0 a 10000. Os três campos são obrigatórios quando o sol está presente. Valores fora dos limites geram invalid_sun. Omitir o sol conserva a iluminação padrão quando ambiente e luzes também estão ausentes. Para trocar o sol, recrie a cena parada com os novos valores. O campo opcional `shadows` ativa a sombra geométrica no piso com valor `true`. O valor padrão `false` é omitido ao serializar. Com sol explícito, a sombra de contato antiga fica desativada.

### Espaço de cor

`state.color_space` aceita `"srgb"` (padrão) ou `"linear"` ([ADR 0057](../decisoes/0057-color-space.md)). Em `"linear"`, texturas, paleta, acabamentos e cores padrão são decodificados de sRGB, a luz é calculada em valores lineares e o resultado volta codificado. `sun.color`, `ambient`, as cores das luzes, o fator de cor e as cores de vértice do GLB já são lineares. Os meios-tons ficam mais claros que em `"srgb"`: reveja `ambient` e `intensity` ao ativar. O texto na tela não muda.

## Texto na tela

`state.program.texts` declara até 32 linhas desenhadas sobre a cena, na janela, na captura e no pacote.

```json
{"text": "Você venceu!", "position": [0.5, 0.45], "size": 4, "color": [90, 230, 120], "outcome": "success"}
```

| Campo | Padrão | Regra |
| --- | --- | --- |
| `text` | obrigatório | 1 a 64 caracteres ASCII imprimíveis ou Latin-1 (inclui os acentos do português). Sem quebra de linha, travessão, aspas curvas ou emoji |
| `position` | obrigatório | centro da linha em frações do quadro, de 0 a 1, a partir do canto superior esquerdo |
| `size` | 2 | 1 a 8 |
| `color` | branco | RGB de 0 a 255 |
| `from` | 0 | primeiro tick em que aparece |
| `until` | sem fim | primeiro tick em que já não aparece |
| `signal` | nenhum | sinal de `program.sensors` que precisa estar ativo |
| `outcome` | nenhum | `success`, `failure` ou `duration`. Sem ele a linha some quando a rodada termina |
| `saved` | nenhum | Nome que uma ação guardou com `save`, nesta abertura ou em outra |

Todas as condições presentes precisam valer ao mesmo tempo. Cada linha recebe uma sombra preta. Ela encolhe para caber na largura da janela e encosta na borda em vez de sair do quadro. Erros usam `invalid_text` e indicam o campo, por exemplo `state.program.texts[1].text`. O texto só aparece durante uma execução. Veja o projeto [texts](../../examples/projects/texts/README.md) e o [ADR 0029](../decisoes/0029-screen-text.md).

## Gatilhos, condições e temporizador

Um gatilho em `state.physics.triggers` tem `sensor`, `action` ou `signal`, e `exit` e `by` opcionais (`exit` sozinho também vale). `by` lista até 32 objetos com colisor que o disparam; sem `by`, só o ator. `action` e `signal` valem na entrada; `exit` nomeia a ação rodada na saída. Cada um dispara uma vez por objeto, e de novo na próxima travessia. Tirar de cena o objeto ou o sensor (`remove`) não conta como saída. Com vários objetos, cada saída dispara `exit`, mesmo que outro continue no sensor; conte com `add` se a regra for “vazio”. O sensor não pode estar em `by`, e cada par sensor e objeto aparece num só gatilho. Os filtros `group` e `mask` dos colisores valem.

`impulse: ["caixa", [x, y, z]]` empurra uma vez um corpo `dynamic`, em newton-segundos (até 10000 por eixo), pelo centro de massa; o movimento aparece no tick seguinte ([ADR 0059](../decisoes/0059-impulse-action.md)).

`control: "outro"` passa a entrada, os gatilhos sem `by`, o `jump` e a câmera que segue para outro objeto com colisor `kinematic`, a partir do tick seguinte. Quem espera fica onde parou e é um obstáculo sólido ([ADR 0062](../decisoes/0062-switched-control.md)).

Uma ação aceita as condições `requires`, `at_least`, `equals` e `below`; todas precisam valer. Se uma falhar, roda a ação de `otherwise`, que pode ter a sua própria cadeia, sem ciclos. Sem `otherwise`, uma tecla é recusada e um gatilho, marco ou temporizador é ignorado.

`after: [ticks, ação]` agenda outra ação, de 1 a 216000 ticks. Há um temporizador por ação agendada: pedir de novo reinicia a espera, e uma ação que se agenda se repete. `cancel: "ação"` desarma o temporizador dela, se houver, antes do `after` da mesma ação. As condições são conferidas na hora de rodar. No mesmo tick a ordem é tecla, gatilhos (entradas e saídas na ordem da física), temporizadores (por nome) e `timeline`; assim uma saída cancela um temporizador que venceria no mesmo tick. O relatório mostra `timers` com os ticks que faltam, o histórico registra `timer_action` e reiniciar zera tudo. Veja o [ADR 0049](../decisoes/0049-game-logic.md) e o [ADR 0051](../decisoes/0051-exit-and-cancel.md).

## O que é dado e o que é comando

- **Dados da cena** descrevem o comportamento: gatilhos, ações, condições, contadores, temporizadores, presença, patrulhas e troca de cena. Não há script nem expressões.
- **Comandos tipados** dirigem a execução (`game.step`, `game.action`, `game.reset`) e, com ela parada, a autoria (`scene.edit`, `scene.save`). Cada um é validado antes de mudar o estado.
- **Eventos** e o estado são só leitura (`game.events`, `game.state`, `run.describe`). Um evento não executa nada no cliente.

Uma regra que não caiba nisso é uma capacidade geral ausente: registre uma issue com o caso, em vez de colocar lógica de um jogo no runtime.

## Orçamento de cena

O operador pode definir duas variáveis de ambiente antes de iniciar a engine ou o servidor MCP. Os clientes não ajustam essas variáveis por pedido. A configuração é lida uma vez pelo processo. Valores inválidos bloqueiam a admissão de cenas com `asset_limit`.

| Variável | Padrão | Faixa inteira |
| --- | ---: | ---: |
| CRYLESS_SCENE_MIB | 128 MiB | 1 a 512 |
| CRYLESS_TRIANGLES | 4.000.000 | 1 a 32.000.000 |

A estimativa soma 512 bytes por objeto ou definição de malha e 256 por face única. Por instância animada, acrescente 128 bytes por vértice e 64 por face ou nó da hierarquia. A segunda cota soma as faces das instâncias, com 12 por cubo. As estimativas não garantem consumo máximo de RAM ou VRAM. Os limites reais dos buffers gráficos e do importador continuam independentes. O orçamento de bytes também limita o tamanho do snapshot em disco.

O teto de vértices posados é 250.000 e o orçamento de texturas é 32 MiB. Divida cargas maiores em [lotes da sessão](mcp.md#cenas-em-lotes). No Windows, após `cargo build --release --locked`, execute `python tools/benchmarks/scene_scale.py target/release/cryless.exe dx12`. Repita com vulkan e com --shared para comparar cubos com instâncias de uma malha. O programa cria, salva, reabre e captura grades com 100, 1.000, 10.000 e 100.000 objetos. Mede a carga incluindo geração dos pedidos, memória residente do processo e quadros apresentados em uma janela curta. A sincronização vertical pode limitar a taxa. Execute sem outras cargas de GPU e repita antes de comparar máquinas.

## Progresso salvo

`"save": "nome"` numa ação guarda o nome. `"saved": "nome"` num texto mostra a linha enquanto ele estiver guardado. Só o jogo com teclado lê e grava o arquivo, na pasta de dados do usuário ([ADR 0036](../decisoes/0036-saved-progress.md)).

## Ambiente e luzes

```json
"ambient": [0.06, 0.06, 0.1],
"lights": [{"position": [2, 1, 0], "color": [1, 0.6, 0.2], "intensity": 2, "range": 6}]
```

Até 4 luzes pontuais, sem sombra. A sombra continua só em `sun`. Erros usam `invalid_light` ([ADR 0037](../decisoes/0037-ambient-and-point-lights.md)).
