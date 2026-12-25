# ADR 0008 — Consulta resumida e histórico de erros

> **Estado da implementação:** Para observação textual seletiva da execução, veja também [0030](0030-describe-run.md); para eventos de simulação, [0016](0016-simulation-events.md).

**Aceita em 18/12/2026.** Complementa [0005](0005-local-session.md) e [0007](0007-scene-replay.md).

## Contexto

Um agente que acompanha quadros recebia a cena em toda consulta. O SDK fornece o JSON como texto e objeto estruturado. Mesmo após a correção dos decimais, o volume cresce com a malha. O histórico de 128 eventos removia etapa, ação e referência ao recurso inválido.

## Decisão

Aceitar `summary: true` na operação existente `run.state`. Gerar o resumo diretamente da cena e do quadro da sessão, sem chamar o relatório completo do renderer, materializar posições ou serializar o estado para depois filtrá-lo. Conferir o ID da execução antes de escolher a resposta. Preservar o relatório completo por padrão. O SDK apenas encaminha o novo argumento. Não há cache nem dependência do runtime em relação ao adaptador.

O histórico registra uma seleção explícita de campos de diagnóstico. Conservar mensagem controlada, ação, código, etapa e identificadores ou índices disponíveis. Excluir objetos de estado, saídas livres do driver, diagnósticos extensos do compilador e caminhos. Para falhas que podem incorporar texto de plataforma, usar mensagem genérica e preservar código e ação. A resposta imediata continua sendo a fonte detalhada. O histórico é limitado por quantidade e não é armazenamento persistente.

## Alternativas e consequências

Uma ferramenta separada duplicaria o contrato e a validação de execução. Filtrar no adaptador ainda pagaria o custo da resposta interna. Guardar todo o erro poderia reter dados privados. O [contrato atual](https://github.com/levy3497/Cry-Less-Engine/blob/c6b7a188f6f1cc2894898bb3f2c9d9bbd5ca97ab/docs/referencia/mcp.md#consultas-frequentes-e-diagnósticos) preserva os dois formatos do SDK e a consulta completa por padrão.
