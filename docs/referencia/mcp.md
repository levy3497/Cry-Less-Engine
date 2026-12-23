# Conectar um agente à Cry Less Engine

Comece pelo [guia curto para agentes](../guias/agentes.md) e pelo [esquema da cena](cena.schema.json).

Cada conexão inicia o adaptador MCP em Node.js e um processo Rust `cryless session`. Ambos usam [stdio](https://modelcontextprotocol.io/specification/2025-11-25/basic/transports). Não há porta aberta. A janela do jogo aparece na sessão gráfica do usuário que inicia o cliente.

## Preparação

Na raiz do repositório, com Rust estável e Node.js 22 ou superior com npm, execute uma vez após baixar o código ou alterar o lockfile:

```sh
rustup target add wasm32-unknown-unknown
cargo build --locked
npm ci --prefix tools/mcp --ignore-scripts
```

Cadastre um servidor stdio no cliente. Exemplo para clientes que aceitam `mcpServers`, substituindo os caminhos absolutos pelos seus:

```json
{
  "mcpServers": {
    "cryless": {
      "command": "node",
      "args": [
        "/repo/tools/mcp/server.mjs",
        "/repo/target/debug/cryless",
        "/repo/examples/projects/minimal",
        "/repo/target/captures"
      ]
    }
  }
}
```

No Windows use caminhos como `C:/repo/target/debug/cryless.exe`. Se o cliente não encontrar Node no PATH, use o caminho completo do executável em `command`. Reinicie a conexão após recompilar. Para fixar o backend, acrescente um quarto argumento após o diretório de capturas. Use "vulkan" no Windows ou no Linux e "dx12" no Windows. Omitir o argumento mantém a seleção automática.

No Linux, alguns clientes filtram o ambiente ao criar o processo. Configure o cliente para repassar `XDG_RUNTIME_DIR` e `WAYLAND_DISPLAY` da sessão atual no Wayland, ou `DISPLAY` e, se usado, `XAUTHORITY` no X11. Sem isso as operações de projeto funcionam, mas `run_start` pode retornar `display`. Evite repassar o ambiente inteiro, que pode conter credenciais.

Use somente diretórios locais confiáveis. O projeto precisa de um arquivo regular `cryless.json` como [este manifesto](../../examples/projects/minimal/cryless.json). O agente não fornece caminhos. O processo nativo tem as permissões do operador. O importador de assets é isolado em WASM; os papéis limitam operações da sessão, não o acesso de uma pessoa com shell ao sistema. Capturas podem consumir disco e não são removidas automaticamente.

## Uma sessão de exemplo

Faça uma chamada por vez. Use os IDs devolvidos em `structuredContent.data`. O resultado textual contém o mesmo JSON. Os comandos de início e consulta devolvem `status: "running"` e o encerramento devolve `status: "stopped"`. Falhas da engine trazem `isError`, `request_id` e `error` com código, causa e ação sugerida. Erros de argumentos rejeitados pelo SDK não chegam ao histórico da engine.

| Ferramenta | Argumentos | Efeito |
| --- | --- | --- |
| `project_open` | `{}` | Abre o manifesto e devolve `project_id`. A segunda abertura retorna `already_open` com `error.project_id` para recuperar uma resposta inicial perdida. |
| `scene_create` | `project_id` e `state` | Usa apenas o campo `state` do [exemplo](../../examples/scenes/pair.json), sem aplicar `ops`. Devolve o estado e a revisão da cena instalada. |
| `asset_list` | `project_id` | Lista metadados das malhas da cena, inclusive sem execução. Sem cena retorna `assets: []`. |
| `scene_state` | `project_id` | Consulta a cena instalada, a revisão e os assets. Com janela aberta, inclui o ID da execução. O status é `empty`, `stopped` ou `running`. |
| `scene_edit` | `project_id`, `scene_id`, `expected_revision` e `ops` | Aplica até 128 operações à cena parada em uma transação. Devolve nova revisão, objetos alterados, IDs removidos e câmera se mudou. |
| `scene_release` | `project_id`, `scene_id` e `expected_revision` | Descarta cena e malhas em memória. Retorna `released`. Durante execução falha com `already_running`. |
| `run_start` | `project_id`, `scene_id` e o par opcional `width` e `height` | Aguarda o primeiro quadro e devolve `run_id` e dimensões efetivas. |
| `run_state` | `run_id` e `summary` booleano opcional | Consulta completa por padrão. Com `true`, retorna quadro, status, IDs, objetos e referências sem geometria. |
| `run_describe` | `run_id`, `offset`, `limit` de 1 a 128 (padrão 64) e `changes` opcionais | [O que está na tela, em texto](#o-que-está-na-tela-sem-captura). |
| `run_capture` | `run_id` | Salva o PPM no tamanho efetivo e retorna o nome relativo, o quadro e as dimensões. A imagem não é enviada pelo MCP. |
| `run_stop` | `run_id` | Fecha a janela e mantém a cena para novo início. |
| `game_events` | `run_id`, `limit` de 1 a 128 e `cursor` opcional `{generation,seq,run_id}` | Lê o histórico lógico retido sem consumir registros. A resposta informa `previous`, `next`, `earliest`, `dropped`, `total_dropped`, `reset` e `events`. |
| `game_ray` | `run_id`, `from` e `to` em metros, `radius_m` e `ignore` opcionais | Primeiro colisor sólido no segmento, em `hit` (`entity`, `distance_m`, `point_m`), ou `null`. Com `radius_m` (0,01 a 10) varre uma esfera, e `point_m` é onde o centro dela para. Não avança o tempo ([ADR 0058](../decisoes/0058-ray-query.md)). |
| `diagnostics_list` | `{}` ou `project_id` | Lista os últimos 128 erros e a contagem de descartes, mesmo antes de abrir um projeto se o ID for omitido. |

O histórico de simulação retém até 1024 registros por execução, separados dos diagnósticos. Consulte `game_events` novamente com o mesmo cursor para reconciliar uma resposta perdida; use `next` para avançar. `dropped` informa registros sobrescritos antes do cursor. Reset invalida a geração antiga com `event_generation` e `reset:true`; cursor adiantado retorna `event_cursor`. Um cursor com `run_id` de outra execução retorna `event_run`. A forma legada sem `run_id` no cursor continua aceita. `game_state.event_cursor` aponta para a cauda atual. Os envelopes antigos de ação e passo continuam mostrando o último lote, e `expected_step` continua obrigatório para mutações. Consulte o [contrato de eventos](../decisoes/0016-simulation-events.md) para tipos, ordem e limites.

Um projeto, uma cena de autoria em memória e uma execução por vez. Um programa pode trocar a cena da execução por ação, conforme ADR 0046; a cena de autoria permanece independente. Para trocar a cena, pare a execução e chame `scene_release` com a revisão que você pretende liberar. Em seguida, crie outra cena. O salvamento e a edição exigem uma cena parada. Consulte a operação `scene_save` nesta referência. A [CLI em lote](cenas.md) continua disponível. A sessão Rust aceita até 65.536 bytes por linha JSON, excluindo LF ou CRLF. Esse limite se aplica ao pedido interno, após o SDK receber a mensagem MCP. O manifesto tem o mesmo limite em bytes.

### Resolução de abertura

Envie `width` e `height` junto de `project_id` e `scene_id` em `run_start` no MCP ou `run.start` no JSON por linha. Cada dimensão é um inteiro em pixels físicos de 1 a 4.096. A área pode ter até 2.073.600 pixels. Omitir o par usa 768 × 512.

O início e a consulta completa da execução retornam `width` e `height` do último quadro apresentado. A janela aceita redimensionamento; superfície, projeção e captura acompanham a área física válida. Durante a suspensão detectada, a captura termina com erro recuperável ao esgotar o prazo, preservando a execução. Se o sistema alterar o pedido, o relatório inclui `requested_width` e `requested_height`. O SDK rejeita campos de tipo inválido ou fora do intervalo individual. A sessão responde com `invalid_request` a tipos inválidos e com `invalid_config` a pares incompletos ou fora do orçamento. Se a área inicial concedida estiver vazia ou exceder os limites, o início retorna `surface_size`. A cena permanece instalada e parada após um início inválido.

### Tela cheia

O campo booleano opcional `fullscreen` está disponível em `run_start` no MCP e a `run.start` no JSON por linha. O valor `true` solicita abertura em tela cheia sem bordas. O atalho **F11** alterna os modos na própria janela de visualização, preservando a partida e o ID da execução. O relatório completo inclui `fullscreen`, `width` e `height` do último quadro apresentado.

## Malhas pela sessão

Use `project_open`, depois `scene_create` com `project_id` e o campo `state` de [pyramids.json](../../examples/scenes/pyramids.json). Consulte `asset_list` antes e depois de `run_start`. O ID `pyramid` deve ter duas referências e passar de `loaded` a `prepared`. Confira `uploads` em `run_state`, execute `run_capture` e `run_stop`. A geometria volta a `loaded`. Reinicie com os mesmos IDs de projeto e cena ou descarregue informando em `scene_release` a revisão devolvida pela criação ou por `scene_state`. Uma criação inválida não instala assets parciais. Veja [limites e erros](cenas.md).

Em JSON por linha, consulte a cena após abrir o projeto. Copie o valor de `data.revision` para `expected_revision` em `scene.release`.

```json
{"schema":1,"request_id":"q1","op":"scene.state","project_id":"demo"}
```

## Partida comandada

Instale uma cena com `physics` ou `program`, como a do [exemplo Reach](../../examples/projects/reach/scene-room.json), e use `run_start` com `control: "commanded"`. A janela apresenta a evolução da simulação. O teclado, a cadência de quadros, as consultas e as capturas deixam o passo comandado intacto.

| Ferramenta | Argumentos | Efeito |
| --- | --- | --- |
| `game_state` | `run_id` | Devolve `run_id`, `game_id`, `round_id`, `step`, posição, `status`, `control` e `texts`. |
| `game_step` | `run_id`, `round_id`, `expected_step`, `direction`, `steps` e `jump` opcional | Aplica de 1 a 120 passos de `W`, `A`, `S`, `D`, `WA`, `WD`, `SA`, `SD` ou `neutral`; diagonais exigem `physics.diagonal`, senão vale o eixo horizontal. `jump` pede um pulo no primeiro passo e exige `physics.jump_m_s`. Devolve o novo estado e `applied_steps`. |
| `game_reset` | `run_id`, `round_id` e `expected_step` | Inicia uma nova rodada com passo 0 e a posição inicial. |

`game_id` é o ID da cena. Movimento simples responde `status: "playing"`; uma cena com programa responde `outcome`, com `success`, `failure` ou `duration` ao encerrar. Um lote para no pulso que encerra a rodada. Novos passos nela retornam `game_finished`. Uma execução antiga retorna `run_not_found`. Uma rodada ou um passo divergente retorna `game_conflict`. Se perder a resposta, consulte primeiro `game_state`. Use a rodada e o passo consultados para decidir se ainda há trabalho a fazer.

Toda resposta de jogo traz `texts`: as linhas visíveis, cada uma com `rect` `[x, y, largura, altura]` em pixels do quadro.

`run_state` completo mostra o objeto na posição da partida. `scene_state` continua mostrando a definição instalada, incluindo a posição inicial. `run_stop` termina a partida e mantém a cena pronta para novo início. Na sessão JSON por linha, use `game.state`, `game.step` e `game.reset`.

## Verificação

Na raiz, rode `node tools/mcp/test.mjs target/debug/cryless` para testar o cliente sem GPU. Acrescente `--live` para executar o ciclo gráfico, incluindo uma rodada do exemplo Reach com capturas. No Windows acrescente `.exe` ao nome do binário. No Linux, selecione [Wayland ou X11](../guias/desenvolvimento.md) pelo ambiente.

Para usar a engine sem Node, execute `target/debug/cryless session --project examples/projects/minimal --captures target/captures` e envie os [pedidos JSON por linha](../historico/t4-sessao-local.md). Encerrar stdin termina a sessão.

## Limites e recuperação da sessão

Em `scene_create`, use as listas habituais ou `packState(state)` do [guia de cenas](cenas.md#continuar-uma-edição-perto-do-limite). A criação e a consulta completa devolvem o estado com listas de vértices. O comando de edição aceita as mesmas operações da CLI em lote. Guarde a cópia validada antes de liberar a cena. Uma substituição por liberação e nova criação envolve dois pedidos independentes. `revision_required` indica que o cliente omitiu a revisão. `revision_conflict` indica que a cena usa outra revisão. Se a resposta se perder, consulte `scene_state`. Se o estado estiver vazio, a cena já saiu da sessão. Se a revisão mudou, preserve a substituta. Reutilize a revisão original somente para repetir a mesma intenção.

O adaptador aguarda até 30 segundos pela resposta. Timeout ou cancelamento interrompem a espera do cliente. A operação pode terminar depois disso, inclusive uma captura. O adaptador rejeita chamadas concorrentes e consome a resposta pendente antes de aceitar outra. Após perder a resposta de uma edição, consulte `scene_state` e compare estado e revisão. Uma revisão nova impede o reenvio com a revisão anterior. Para recuperar uma mutação de jogo, leia `game_state` antes de decidir o próximo passo.

Se a engine não responder em 60 segundos, o adaptador encerra o processo filho e devolve um erro terminal nas chamadas seguintes. A cena em memória é perdida. Nenhuma operação é repetida automaticamente. Reconecte e recupere a cena a partir de uma cópia externa. Ao fechar o transporte, o adaptador envia EOF e dá ao filho até 5 segundos para encerrar antes de forçar sua saída. Os IDs de execução são opacos e incluem a identidade da sessão para rejeitar um ID obsoleto após reconectar.

- O SDK valida argumentos antes de chamar o adaptador. O adaptador serializa os argumentos com `schema`, `request_id` decimal em texto e `op`. Mede esse JSON compacto em bytes UTF-8 antes do LF. O tamanho externo de JSON-RPC pode diferir. Reserve espaço para o crescimento do ID.
- Uma rejeição de argumentos pelo SDK ou de tamanho pelo adaptador traz `isError` sem resposta estruturada Rust nem evento na engine. O adaptador já consumiu um ID no segundo caso. O contador pode ter lacunas. Um erro semântico Rust inclui `structuredContent.error` e ID correlacionado.
- Na sessão direta, LF e CRLF são delimitadores gratuitos. Uma linha excessiva é drenada até LF ou EOF e devolve `input_limit` com ID nulo. Não se interpreta o prefixo truncado. JSON malformado produz `invalid_json`. Campos repetidos na linha original, inclusive dentro da cena, resultam em `invalid_request` antes de qualquer mutação. Um ID válido e único é mantido quando o documento é legível. ID ambíguo resulta em nulo. Envie o próximo pedido na mesma conexão.
- Construa objetos sem chaves duplicadas desde a origem. A sessão não pode detectar repetições eliminadas por um parser anterior, inclusive no cliente MCP. O teto interno também não limita a memória consumida pelo SDK antes da validação.

## Consultas frequentes e diagnósticos

Para acompanhar o quadro sem receber as posições dos vértices, chame `run_state` com `{"run_id":"run-123-456-1","summary":true}`. Na sessão direta use a linha abaixo com o ID da execução ativa.

```json
{"schema":1,"request_id":"q2","op":"run.state","run_id":"run-123-456-1","summary":true}
```

O resumo contém `project_id`, `scene_id`, `run_id`, `status`, `frame`, `objects` e `assets`. Cada objeto indica seu ID e `mesh` (nulo para cubo neste resumo). Os assets incluem contagem de triângulos por definição, referências e preparação. A lista segue a ordem da cena. O resumo omite `state`, câmera, transformações, posições de malha, dispositivo e uploads. Use a consulta completa para obter estado reutilizável. Omitir `summary` ou enviar `false` mantém o resultado anterior. Uma execução encerrada devolve `run_not_found` em ambos os modos.

Em `diagnostics_list`, correlacione `request_id` e `op` com o pedido. `run_id` identifica a execução ativa ao receber o pedido e pode ser nulo. Quando disponível, `requested_run_id` registra a execução solicitada e `scene_id` identifica a cena mencionada no erro. Use IDs de pedido distintos na sessão direta. O histórico mantém os 128 erros mais recentes em ordem do mais antigo ao mais novo e incrementa `dropped` a cada descarte. Consultas bem-sucedidas não consomem posições.

Cada evento contém `severity`, `code`, `message` e `action`. Quando a engine fornece `stage`, `asset_id`, `mesh_index`, `triangle_index`, `operation_index` ou `reason`, o histórico mantém esses campos. Índices começam em zero. Uma falha ao preparar o destino da captura indica `stage: "file"`. O histórico evita guardar a resposta inteira, caminhos de captura e texto livre de drivers e compiladores. Preserve a resposta imediata para investigar esses erros gráficos. Uma operação que contém caracteres de caminho não é reproduzida no evento.

### Compatibilidade de diagnostics_list

Omitir `project_id` ou enviar `null` consulta o histórico da sessão. O adaptador omite o campo nulo antes de encaminhar o pedido. Essa equivalência vale apenas para esse argumento. Um ID presente precisa identificar o projeto aberto. Erros do domínio trazem `code`, `cause` e `action` em `structuredContent.error`. Se o SDK rejeitar a forma do pedido antes do envio, consulte `isError` e o texto em `content`. Nesse caso não há ID de pedido Rust nem evento na sessão.

### Catálogo local

O manifesto de projeto pode usar o esquema 2 com `{"schema":2,"id":"demo","assets":[{"id":"block","version":1,"path":"assets/block.bin"}]}`. O protocolo da sessão continua no esquema 1. A operação `asset_list` inclui `data.catalog` com ID, versão e tamanho em bytes. Use arquivos regulares independentes, inclusive para cryless.json. Arquivos com múltiplos links físicos são rejeitados mesmo quando todos os nomes estão no projeto. Consulte [limites e riscos](../decisoes/0012-project-catalog.md).

### Papéis e inspeção de assets

Acrescente `--role player`, `--role evaluator` ou `--role author` ao fim dos argumentos da sessão Rust ou de server.mjs, depois da opção de backend. Sem essa opção, permanece o perfil de autoria por compatibilidade. O operador deve fixar explicitamente o perfil ao iniciar uma sessão para terceiros.

| Perfil | Capacidades |
|---|---|
| player | Abrir o projeto e usar a inicialização declarada, consultar cena, iniciar, observar, comandar, reiniciar e parar a partida |
| evaluator | Capacidades de player mais captura e histórico de diagnósticos |
| author | Todas as operações, inclusive edição, liberação, catálogo e inspeção |

A operação `asset.inspect` no Rust ou `asset_inspect` no MCP exige `project_id` e `asset_id`. A inspeção informa formato e metadados do subconjunto suportado: PPM P6, GLB e WAV. Para formato ou arquivo não aceito, retorna erro com causa. Consulte a [decisão de isolamento](../decisoes/0013-import-isolation.md).

### Salvamento exclusivo

`scene.save` ou `scene_save` recebe `project_id`, `scene_id` e `expected_revision`. Exige uma cena parada e perfil author. A sessão verifica o manifesto e o conteúdo dos assets novamente antes de publicar. O nome relativo devolvido em `file` é escolhido pela engine. A chamada não sobrescreve um destino existente. Uma edição atrasada resulta em `revision_conflict`, uma alteração observada nos arquivos em `project_changed` e um conflito de publicação em `save_conflict`. Se a resposta se perder, confira o resultado antes de repetir. Reserve a pasta de projeto para autores confiáveis.

### GLB estático e animado

O catálogo aceita um GLB 2 autocontido como asset. Use `asset_inspect` para obter contagens e limites mundiais. Use `scene_import` com `project_id` e `asset_id` para instalar o modelo quando a sessão estiver vazia. O ID da cena é o do asset. O sistema preserva uma malha por primitiva, cria objetos por nó e primitiva e compõe as transformações dos pais em Y vertical. O carregamento valida todo o candidato antes da instalação.

O subconjunto inicial aceita triângulos com ou sem índices, posições f32, normais e UV0 f32 opcionais, materiais opacos de cor base e TRS sem reflexão ou cisalhamento. Normais ausentes usam faces planas. Um PNG embutido de 8 bits, até 1024×1024, pode ser a `baseColorTexture` com `TEXCOORD_0` e repetição; `doubleSided` duplica as faces. Recusas informam o motivo em `error.cause`. Não há URIs externas, JPEG, outros mapas, alpha, morph, compressão ou câmera importada. Os detalhes estão no [ADR 0025](../decisoes/0025-base-color-texture.md). O decodificador isolado limita cada GLB a 32.768 vértices e 32.768 faces de origem, com limites próprios de bytes, memória e trabalho. Cenas convencionais e importadas compartilham os [orçamentos de cena](cenas.md#orçamento-de-cena).

Para que o salvamento vire a cena inicial, ponha em `startup.snapshot` o nome do arquivo sem `scene-` e `.json`. O ID dentro da cena pode ser outro, e é ele que `project_open` devolve em `scenes` ([ADR 0027](../decisoes/0027-startup-snapshot.md)).

Para reabrir no perfil author, copie a pasta inteira, abra o projeto e envie `scene.load` (MCP `scene_load`) com `project_id` e `snapshot` igual à revisão usada no salvamento. A cena residente deve estar vazia. A engine lê `scene-<revisão>.json` (limitado em bytes por CRYLESS_SCENE_MIB) e gera nova revisão. O esquema 2 guarda o estado editado e referencia o GLB pelo ID relativo ao catálogo, versão e SHA-256 (crate sha2). A divergência gera `asset_changed`. O resumo identifica conteúdo, sem autenticar o autor. O esquema 1 legado aceita cenas autônomas sem referência nem vínculo de projeto. Use apenas pastas confiáveis.

### Caminhada comandada

Após criar a cena de pair.json, o autor pode enviar
```json
{"schema":1,"request_id":"walk","op":"run.start","project_id":"demo","scene_id":"studio","control":"commanded","walk":{"object":"left","speed_mm_s":3000},"headless":true}
```
Use game.step com a rodada atual, expected_step e 1 a 120 ticks a 60 Hz. Cada resposta traz posição xz e eventos do último lote. game.reset inicia outra rodada na origem. Omitir headless abre a janela. Sem janela não há captura nem opções de tela. Sem walk, a simulação depende da configuração do projeto. Para som de passo, declare `walk.step_cue` com o nome de um cue do projeto. Perfis restritos não escolhem o controlador.

O campo opcional `walk.surfaces` aceita até 32 retângulos em milímetros, como `[{"min":[100,-500],"max":[101,500],"heights":[3000,3000]}]`. Min inclui a borda XZ e max a exclui. Expanda a área pelo raio do personagem, pois a consulta usa o ponto de apoio. As alturas nas duas extremidades X definem uma rampa linear ou um patamar sobre o chão inicial. Vale a maior altura sobreposta. A partida exige chão livre. O controlador percorre até 1 mm por subpasso em X e depois Z, sobe até 250 mm e acompanha descidas sem gravidade. Sem superfícies, o chão é plano.

Para GLB com uma skin, asset.inspect inclui animation.samples com até oito posições da primeira primitiva em 0, 0,5 e 1 segundo. O subconjunto aceita até 128 juntas, matrizes inversas de ligação, JOINTS_0 u8, WEIGHTS_0 float, normais e até 16 clipes com canais LINEAR de rotação ou translação. Um canal pode ter até 4096 chaves crescentes. O rig admite até 8192 chaves no total. A malha deve estar numa raiz identidade. Os pesos são normalizados e a pose usa interpolação esférica de quaternions.

Também é aceito COLOR_0 VEC4 float com normais e canais de 0 a 1. O renderizador multiplica RGB pela cor base e mantém o material opaco. A [rua de teste](rua.md) exemplifica materiais, controle predefinido em startup.walk e os eventos de áudio. Em projetos com controlador predefinido e ID correspondente, control commanded sem walk usa a configuração do projeto. Os perfis restritos não podem substituí-la.

### Cenas em lotes

Crie uma cena com câmera e objects vazio ou com o primeiro conjunto de objetos. Em uma sessão de autor parada, use scene_batch (JSON scene.batch) para acrescentar objetos e malhas. Cada pedido exige project_id, scene_id e a última expected_revision. A linha completa deve caber em 65.536 bytes. O exemplo abaixo usa a revisão ilustrativa r1.

```json
{"schema":1,"request_id":"b","op":"scene.batch","project_id":"demo","scene_id":"studio","expected_revision":"r1","meshes":[{"id":"tile","triangles":[[[0,0,0],[1,0,0],[0,1,0]]]}],"objects":[{"id":"a","mesh":"tile","transform":{"position":[0,0,0],"rotation_degrees":[0,0,0],"scale":[1,1,1]}}]}
```

A resposta informa revision, objects e meshes como contagens, estimated_bytes e triangles. Encadeie a nova revisão a cada lote. Uma falha conserva os lotes anteriores. Se perder a resposta, consulte scene_state antes de repetir. Salve um snapshot para persistir entre processos.

- Envie meshes com extend=true para acrescentar faces a malhas existentes. Sem extend, os IDs precisam estar livres. A geometria de GLB é imutável. Seus objetos podem ser instanciados por ID de malha.
- keep_objects e keep_meshes preservam os primeiros N elementos de cada lista, na ordem de inserção atual, antes de acrescentar o conteúdo enviado. Omitir preserva todos. Zero remove toda a lista correspondente. Qualquer referência pendente rejeita a transação. O carregamento em lotes exige a cena parada.
- Acima de 512 objetos, 512 malhas ou 4.096 faces únicas, respostas da sessão que incluíam state passam a trazer paged, revision, object_count e mesh_count. A lista assets inclui no máximo as primeiras 512 definições. Para detalhes use scene_page (JSON scene.page) com project_id, offset a partir de zero e limit de 1 a 128. A resposta inclui total e next, nulo ao final. Use expected_revision em todas as páginas para detectar edições concorrentes.
- Para ler objetos específicos, envie `ids` (1 a 128) sem offset nem limit. A resposta traz só revision, scene_id e objects. `scene.edit` devolve revision, changed e removed, e não o state.
- Por padrão a página contém objects da cena de autoria. Use catalog=true para metadados de malhas ou mesh com o ID para obter triangles. Com run_id a consulta lê a apresentação da execução atual. A revisão identifica a cena de autoria, não congela o avanço da partida. Evite avançar a simulação entre páginas.

Consulte os [orçamentos do operador](cenas.md#orçamento-de-cena).

## Erros ao abrir um projeto

O erro indica `file`, relativo à pasta do projeto. Em JSON inválido ou campo desconhecido traz também `line`, `column` e `detail`, com o campo recusado. `cause` distingue arquivo ausente, identificador inválido e versão de esquema. Os códigos não mudaram. Salve os arquivos em UTF-8 sem BOM.

## Projetos com ações

Abra [Switches](../../examples/projects/switches) ou [Inspection](../../examples/projects/inspection). Um projeto sem `startup.snapshot` abre vazio. Consulte `project_open` e depois `project_capabilities` com `project_id`. O campo `input` identifica a operação declarada. Em `physics`, `gravity_m_s2`, `jump_m_s` e `diagonal` aparecem somente quando a cena os declara; a ausência indica que não há queda, pulo ou diagonal. O campo `limits` informa os limites efetivos do processo: bytes por pedido, bytes e triângulos por cena (conforme as variáveis de [orçamento](cenas.md#orçamento-de-cena)) e vértices animados. Os nomes MCP usam sublinhado no lugar do ponto das operações da sessão. Use `listTools` para obter os esquemas e permissões efetivas.

Em Switches, envie `run_start` com `{"project_id":"switches","scene_id":"room","control":"commanded","headless":true}`. Com o `run_id` devolvido, envie `game_action` com `round_id` 1, `expected_step` 0, `action` igual a `select` e `steps` 1. Aplique `open` no passo 1. Use `game_state` após perda de resposta. `game_reset` incrementa a rodada. Encerre com `run_stop`.

Uma ação aplica seu efeito uma vez no primeiro tick e avança até o limite do lote ou término. O relógio usa 60 ticks por segundo. Eventos e áudio se referem ao último lote. Um sinal permanece ativo até reset. `cue` nomeia um evento de apresentação. Um manifesto de esquema 2 pode declarar `audio_cues`, por exemplo `{"click":{"asset":"button","volume":0.7}}`, associando o nome a um ID do catálogo. O formato inicial é WAV PCM mono de 16 bits, entre 8 e 48 kHz, com até dois segundos por recurso e até 16 nomes. O importador exige um bloco `fmt ` de 16 bytes. WAV com `fmt ` de 18 bytes ou cabeçalho extensível é rejeitado. `project_capabilities.audio_cues` lista os nomes configurados. `asset_inspect` informa taxa e quadros do WAV. Ações com cue desconhecido em projeto com catálogo de áudio são rejeitadas. Sem o catálogo, o pulso sintetizado legado continua disponível. Uma voz toca por execução. O cue mais recente pode substituir o anterior, e o modo sem janela produz a mesma sequência de eventos sem abrir um dispositivo. Para permitir também as teclas declaradas em `bindings`, abra uma janela com `control` igual a `hybrid`. O programa usa códigos físicos do winit como `KeyE`.

Em Inspection, `resources` associa cada malha a um ativo, versão, SHA-256 e índice de primitiva iniciado em zero. Os objetos usam o ID local da malha. Para ativos com rig, `asset_inspect` lista `animation.clips`, com índice, nome opcional e duração em segundos.

`playback` configura uma entidade com `clip` (índice iniciado em zero ou nome exato), `phase_ticks`, `rate` (0 a 16) e `mode`. `once` mantém o último quadro, `loop` volta ao primeiro ciclo, `ping_pong` alterna o sentido e `rest` usa a pose sem animação. Se omitido, `mode` assume `ping_pong`. A taxa zero congela a fase. O tempo acompanha o tick fixo de simulação e reset restaura o quadro inicial. Sem entrada em `playback`, a entidade usa o clip 0 com taxa zero em cenas compostas e taxa um para modelos legados.

O campo `environment` controla o piso. `palette` define materiais por ID com RGB de 0 a 255, `cast`, `receive` e um xadrez UV opcional em `checker`. `assignments` relaciona IDs de objetos e materiais. Uma ação pode trocar uma atribuição existente com `material` igual a um par de IDs. Os nomes de materiais e as opções do antigo jogo de grade foram retirados pelos ADRs 0031 e 0032. Declare aparência e iluminação pelos dados.

Cada definição admite `unlit` (falso por padrão), que conserva a cor frente à iluminação, e até quatro camadas ordenadas em `layers`. O atalho `checker: true` ocupa a primeira camada, com escala UV 8 e fator 0,6. A atribuição explícita define a cor e as flags de sombra. `cast` controla projeção e `receive` controla recepção. Ambos são opcionais e assumem true.

| Tipo | Parâmetros |
| --- | --- |
| `checker` | `scale` e `factor` multiplicam a cor em células alternadas no UV. |
| `band` | `space`, `axis` (0 ou 1), `center`, `half_width` e `rgb`. `mirrored` aplica valor absoluto antes do teste. |
| `rect` | `space`, limites `min` e `max` e `rgb`. `scale` assume [1,1], `repeat` assume [false,false], `normal_y_max` assume 2 e `gap_x` assume 0. `clip` testa um par de limites antes de escalar ou repetir. `gradient_to` usa a altura normalizada do retângulo ou a coordenada Y do ladrilho quando Y repete. `unlit` pode manter apenas essa camada sem iluminação. |
| `side` | `axis` (0, 1 ou 2 no mundo), `threshold`, `positive_rgb` e `negative_rgb`. |
| `edges` | `space`, `scale`, `lower_y`, `uv_margin` e `factor` escurecem bordas. `affect_unlit` também aplica o efeito a cores sem iluminação. |
| `grid` | `space`, `scale`, `width` e `rgb` pintam linhas nas células. `absolute` espelha os eixos selecionados. |

`space` aceita `uv`, `world_xz` e `world_vertical`. Este último usa coordenadas X/Y ou Z/Y do mundo conforme a face. Escalas aceitam valores de 0,001 a 1000. Fatores, limiares de célula e larguras da grade vão de 0 a 1. O máximo é 4096 materiais, sujeito ao orçamento da cena.

Execute `python -B tools/verify-projects.py target/release/cryless.exe vulkan dx12` a partir da raiz para verificar os dois pacotes. Omita os backends para rodar só a parte sem janela.

### Marcações no tempo

`program.texts` escreve linhas sobre a cena conforme o tempo, um sinal ou o resultado; as regras estão em [cenas](cenas.md#texto-na-tela).

`program.timeline` dispara ações sozinho, por exemplo `[{"tick":60,"action":"plano_alto"}]`. Uma ação com `camera` aceita `camera_blend`, de 1 a 3600 ticks, para a câmera viajar em vez de cortar. Os ticks são crescentes, sem repetição, no máximo 256 e nunca depois de `duration`. O histórico registra `timeline_action`. As regras completas estão no [ADR 0026](../decisoes/0026-timeline-camera.md).

### Troca de clipe

Uma ação com `play` troca o clipe de uma entidade que já declara `playback`, por exemplo `{"play":{"entity":"left","clip":"reach","mode":"loop","blend":30}}`. `blend` vai de 1 a 600 ticks e mistura a pose atual com a nova; sem ele o corte é seco. `mode` e `rate` seguem os de `playback`. O estado da partida ganha `clips`, com as camadas de cada entidade que trocou. As regras completas estão no [ADR 0038](../decisoes/0038-clip-transitions.md).

## O que está na tela, sem captura

`run_describe` (`run.describe` na sessão JSON) responde com ou sem janela e nos três papéis. Use a captura só para julgar aparência.

| Campo | Conteúdo |
| --- | --- |
| `frame_size` | Largura e altura do quadro. Sem janela, 768 × 512. |
| `objects` | Por objeto: `id`; `view` (`inside`, `partial`, `outside`, `behind` ou `empty`, menor que um pixel); `rect` recortado no quadro, quando há; `color` RGB ou nome em `material`. |
| `texts` | Linhas visíveis com `rect`. |
| `warnings` | `actor_off_camera`, `no_material`, `text_overlap` e `text_shrunk`, até 32; `warnings_total` aparece quando há mais. |
| `total`, `next_offset` | Paginação de `objects`. |

Com `changes: true`, `objects` traz só o que mudou desde a última `run_describe` da mesma execução, e `removed` lista os IDs que sumiram. Uma resposta com `changes: false` é completa porque não havia anterior. Se a resposta se perder, chame sem `changes`.

Limites: o retângulo envolve as faces do objeto e não considera oclusão; malha com esqueleto usa a pose de repouso e vem com `approximate: true`; a cor é a declarada, sem iluminação.
