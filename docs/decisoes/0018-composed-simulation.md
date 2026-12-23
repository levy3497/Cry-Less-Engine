# 0018 — Composicao de acoes, controle cinematico e tempo

> **Estado da implementação:** O contrato original foi ampliado pelos ADRs [0031](0031-remove-grid-game.md), [0039](0039-dynamic-bodies.md), [0044](0044-counters-and-conditions.md) a [0050](0050-actor-movement.md). Não usar regras de grade ou concluir que dinâmica continua ausente.

Agenda composta integrada em #38. Complementa 0015–0017.

## Decisao

Quando physics e program estao presentes, executar uma agenda pequena de sistemas, sem variante de jogo, ECS ou runtime novo. O mesmo programa usado nos projetos anteriores oferece acoes, bindings, material/camera, teleporte visual, sinais, outcome e duracao. A fisica conserva a unica posse das poses com collider. Grid/rules e o controlador de caminhada antigo permanecem modos de compatibilidade separados.

O programa e validado antes de iniciar. Uma acao move_to que aponte para qualquer entidade com collider e rejeitada: nenhum controlador pode escrever essa pose por outra fase. Teleporte em entidade sem collider continua permitido e atravessavel. Materiais e camera sao dados de apresentacao; mudancas neles nao afetam queries.

## Agenda e eventos

Para cada pedido, validar IDs/progresso/limites e a condicao da acao antes de limpar lotes ou publicar eventos. `requires` consulta sinais existentes no inicio do pedido, antes da fisica. Aplicar a intencao uma unica vez; publicar InputAction no primeiro tick aceito. Em cada tick a60Hz:

1. Executar o controlador e produzir pose/contatos ordenados.
2. Publicar physics/physics_move no historico unico.
3. Converter sensor_enter pelos mapeamentos declarativos physics.triggers.
4. Finalizar sinais, cue, outcome e relogio do programa; extrair apresentacao depois.

`physics.triggers` e uma lista estrita e limitada32 de `{sensor,signal}`. Sensor precisa ser um collider sensor existente, uma unica vez na lista; signal precisa estar declarado no programa. O sinal e retido ate reset, como o sinal declarativo anterior. sensor_exit e um evento fisico separado e nao limpa o sinal. Um cliente que precisa saber ocupacao atual deve acompanhar enter/exit; o mapeamento representa "entrada observada", nao proximidade permanente. As condicoes de uma acao seguinte podem usar o sinal produzido no tick anterior.

game.step mantem direcao por N ticks e avanca tambem o relogio do programa, sem fabricar acoes wait. game.action aplica o edge uma vez e executa N ticks neutros de fisica, ate duracao/outcome interromper o lote. Os dois retornam applied_steps real e o mesmo step/round. Capabilities lista ambos em inputs; o campo input anterior permanece para compatibilidade. Bindings hibridos podem disparar as acoes declaradas; nao acrescentam um controlador WASD implicito.

O historico autoritativo pertence a agenda fisica e conserva o ADR0016. O programa retorna eventos tipados ao scheduler; seu historico legado permanece vazio no modo composto. Assim nao ha copias cumulativas do mesmo log. Cue e outcome sao publicados no tick correspondente, mesmo quando o lote tem muitos ticks. Condicao rejeitada, acao desconhecida, lote invalido ou progresso obsoleto nao limpam nem publicam estado parcial.

## Estado, reset e compatibilidade

O extrato combina programa e fisica depois da agenda. A cena autoral/snapshot nao muda. O relatorio conserva events fisicos do lote e acrescenta action_events, signals, materials, outcome e audio logico; status fica finished quando terminal. Reset restaura poses, camera, materiais, teleporte visual, sinais e relogios, esvazia envelopes e muda a geracao do cursor. O budget reserva1MiB fixo para a agenda alem da estimativa por collider; nao e um limite de RSS.

Projetos sem physics usam o caminho de acoes anterior, agora pelas mesmas fases de intencao/finalizacao. Nao mudam schema ou comandos de mutacao. Triggers sao opcionais, omitidos quando vazios. Persistencia conserva somente o documento de autoria; handles/log transitorios nao sao salvos.

## Prova e limites

O projeto sintetico systems combina corpo cinematico, parede, trigger, interacao, alteracao de material, teleporte visual, cue logico e temporizador. A mesma copia do binario executa kinematic e systems nos tres papeis, com historia igual para entradas mantidas1/2/60. Os gates anteriores preservam Switches/Inspection e replay. A prova grafica compara mudanca de pixels e restauracao no reset.

A prova de Systems também usa os recursos de clipes e áudio dos ADRs 0020 e 0021. Ela verifica abrir o mesmo snapshot em outra pasta, variar dados do projeto e comparar poses sem deslocar o ator. Nao ha dinamica rigida, scripting, rules de grade simultaneas, escrita concorrente de collider, HTTP/WS ou ECS obrigatorio. A interface fisica continua sem conhecer cue, vitoria ou shader; o scheduler conecta somente eventos tipados e dados declarativos.
