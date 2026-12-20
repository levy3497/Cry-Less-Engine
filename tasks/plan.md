# Plano de implementação

A [visão do projeto](../docs/PROJECT.md) e o [roadmap](../docs/ROADMAP.md) descrevem direção e escopo. O [checklist](todo.md) acompanha o trabalho em aberto.

## Fase 6 — Evolução audiovisual e eficiência verificável

A [especificação da T6](../docs/T6.md) define os critérios da primeira entrega e das propostas seguintes. A [issue #13](https://github.com/levy3497/Cry-Less-Engine/issues/13) acompanha a resolução de abertura.

### Sequência da T6

1. Fixar os casos funcionais da base: Orbit, Pair, replay e demonstração MCP.
2. Derivar tamanho de superfície, profundidade, projeção e layout do PPM da área cliente concedida. Verificar alinhamento de linhas e compatibilidade no padrão.
3. Conectar o par de dimensões à CLI, à sessão e ao MCP. Validar rejeições, novo início e a matriz gráfica nas três resoluções.
4. Tratar redimensionamento, escala e retomada de sessão em mudança separada.
5. Avaliar alterações de apresentação ou áudio a partir de critérios do jogo de referência.
6. Exercitar [regressões conduzidas por agentes](../docs/AGENT_VALIDATION.md) e incorporar as que demonstrarem valor.

## Como tratar uma mudança

Defina o caso mínimo, o comportamento esperado e os limites de cobertura. Atualize os contratos públicos na mesma mudança e siga o [fluxo de contribuição](../CONTRIBUTING.md). Não use o plano como diário de execução; vincule o trabalho aberto às issues.
