# Plano de implementação

A [visão do projeto](../docs/PROJECT.md) e o [roadmap](../docs/ROADMAP.md) descrevem direção e escopo. O [checklist](todo.md) distingue capacidades disponíveis e trabalho proposto.

## Fundação

Conservar builds reproduzíveis em Windows e Linux. Validar CLI, sessão, integração MCP e funcionamento gráfico no [workflow](../.github/workflows/ci.yml). Tratar renderização por software e hardware físico como coberturas diferentes.

## Fase 6 — Evolução audiovisual e eficiência verificável

A [especificação da T6](../docs/T6.md) é uma proposta, não um recurso publicado.

### Sequência proposta para a T6

1. Fixar os casos funcionais da base: Orbit, Pair, replay e demonstração MCP.
2. Introduzir resolução configurável na abertura e validar projeção e captura juntas.
3. Tratar redimensionamento, escala e retomada de sessão em mudança separada.
4. Avaliar alterações de apresentação ou áudio a partir de critérios do jogo de referência.
5. Exercitar [regressões conduzidas por agentes](../docs/AGENT_VALIDATION.md) e incorporar as que demonstrarem valor.

## Como tratar uma mudança

Defina o caso mínimo, o comportamento esperado e os limites de cobertura. Atualize os contratos públicos na mesma mudança e siga o [fluxo de contribuição](../CONTRIBUTING.md). Não use o plano como diário de execução; vincule o trabalho aberto às issues.
