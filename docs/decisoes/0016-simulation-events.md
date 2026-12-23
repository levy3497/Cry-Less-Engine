# 0016 — Historico logico com cursor

> **Estado da implementação:** O cursor atual traz escopo de run além de geração e sequência. Eventos de grade saíram pelo [0031](0031-remove-grid-game.md); física e gatilhos foram ampliados por [0017](0017-entity-colliders.md), [0046](0046-scene-change.md) e [0049](0049-game-logic.md).

Histórico integrado em #35. Complementa o ADR 0015.

## Problema e decisao

Os envelopes existentes de `game.action` e `game.step` mostram o ultimo lote. Perder uma resposta perde a observacao daquele lote. Preservar esses campos e acrescentar `game.events` como leitura independente, limitada e nao destrutiva permite reconciliar respostas sem repetir uma mutacao.

Cada execucao mantem ate 1024 registros tipados com `generation`, `seq`, `tick`, `kind` e `payload`. A geracao comeca em 1; reset incrementa geracao e esvazia a retencao, sem publicar eventos antigos. A sequencia comeca em 0 e cresce dentro da geracao. O cursor sempre se refere ao proximo registro. Seu escopo e a tupla run_id + generation + seq: nao reutilizar cursor em outra execucao.

`game.events` recebe run_id, limit de 1 a 128 e cursor opcional `{generation,seq,run_id}` estrito. Omitir cursor pede desde seq 0 da geracao atual. A resposta informa previous, next, earliest, dropped, total_dropped, reset=false e events. Se o cursor precede a retencao, a leitura comeca em earliest e dropped conta exatamente a lacuna ate esse ponto. Leitores independentes recebem a mesma pagina para o mesmo cursor enquanto a retencao nao muda. Cursor adiantado retorna event_cursor; geracao diferente retorna event_generation com reset=true e earliest atual. Consultar erro nao altera estado nem consome historico. Os cursores retornados carregam run_id. Usá-los em outra execução retorna event_run. Pedidos legados sem run_id no cursor continuam aceitos dentro da execução indicada no pedido.

Os relatorios de jogo, incluindo mutacoes e `game.state`, acrescentam event_cursor, para consultar somente a cauda se desejado e manter a equivalencia de reset com a consulta seguinte. Capabilities descreve capacidade, pagina e leitura nao destrutiva. Os tres papeis podem ler eventos da execucao que ja podem consultar; papeis continuam fixados pelo operador. A nova ferramenta MCP nao introduz transporte nem muda schema 1 ou persistencia de projeto. Campos legados de mutacao continuam representando o ultimo lote.

## Semantica e ordem

InputAction ocorre uma vez no primeiro tick de uma acao aceita, mesmo com steps=120. Signal declarativo e PresentationCue sao registros distintos e nao sao contato fisico. Outcome pode ocorrer no ultimo tick de duracao. Movimento continuo em game.step produz Move por tick efetivamente movido, na ordem deterministica existente do controlador. GridContact e TerrainContact identificam os contratos antigos, sem inventar outra entidade, normal ou collider. Uma futura fisica adicionara seu proprio payload tipado de contato em outro contrato.

Uma acao edge repetida sessenta vezes nao e a mesma entrada que uma unica acao com sessenta ticks. Os testes comparam entradas mantidas de caminhada em 60x1, 30x2 e 1x60, incluindo a mesma ordem de cues e movimentos. Replay e estado logico sao comparados separadamente da apresentacao. Validacao de progresso, permissao e acao precede qualquer publicacao. Erros nao criam eventos parciais.

## Consequencias e limites

O historico e memoria transitoria por execucao; nao e event sourcing, nao guarda entradas para sempre e nao substitui expected_step. Um cliente atrasado observa a lacuna e reconcilia com game.state. Eventos de apresentacao nao autorizam reexecutar som ao reconsultar; o audio existente continua consumindo o envelope legado. Historico nao e salvo no projeto, nem altera cena autoral.

Testes cobrem resposta perdida, repeticao sem dupla mutacao, consulta idempotente, leitores independentes, overflow, reset, cursor invalido, papeis MCP e equivalencia de lotes da caminhada. O limite por registro decorre dos IDs/cues/programas validados; paginas continuam abaixo do limite do protocolo. Integrar acao+colisor, audio por recurso e persistencia de replay fica para contratos posteriores.
