# ADR 0008 — Consulta resumida e histórico de erros

**Aceita em 18/12/2026.** Complementa [0005](0005-local-session.md) e [0007](0007-scene-replay.md).

## Contexto

Um agente que acompanha quadros recebia a cena em toda consulta. O SDK fornece o JSON como texto e objeto estruturado. Mesmo após a correção dos decimais, o volume cresce com a malha. O histórico de 128 eventos removia etapa, ação e referência ao recurso inválido.

## Decisão

Aceitar `summary: true` na operação existente `run.state`. Gerar o resumo diretamente da cena e do quadro da sessão, sem chamar o relatório completo do renderer, materializar posições ou serializar o estado para depois filtrá-lo. Conferir o ID da execução antes de escolher a resposta. Preservar o relatório completo por padrão. O SDK apenas encaminha o novo argumento. Não há cache nem dependência do runtime em relação ao adaptador.

O histórico registra uma seleção explícita de campos de diagnóstico. Conservar mensagem controlada, ação, código, etapa e identificadores ou índices disponíveis. Excluir objetos de estado, saídas livres do driver, diagnósticos extensos do compilador e caminhos. Para falhas que podem incorporar texto de plataforma, usar mensagem genérica e preservar código e ação. A resposta imediata continua sendo a fonte detalhada. O histórico é limitado por quantidade e não é armazenamento persistente.

## Alternativas e consequências

Uma ferramenta separada duplicaria o contrato e a validação de execução. Filtrar no adaptador ainda pagaria o custo da resposta interna. Guardar todo o erro poderia reter dados privados ou grandes. A opção adotada mantém os dois formatos de conteúdo do SDK e ainda percorre objetos e referências a cada consulta. Reavaliar com os ensaios da T5-07, edição da cena ou medição de impacto no quadro. Os [resultados](../T5.md#controle-de-consultas-e-diagnósticos) medem tamanho, sem inferir latência.
