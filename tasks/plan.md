# Plano de implementação

A [visão do projeto](../docs/PROJECT.md) e o [roadmap](../docs/ROADMAP.md) descrevem direção e escopo. O [checklist](todo.md) acompanha o trabalho em aberto.

## Fase 6 — Evolução audiovisual e eficiência verificável

A [especificação da T6](../docs/T6.md) define os critérios da primeira entrega e das propostas seguintes. A [issue #13](https://github.com/levy3497/Cry-Less-Engine/issues/13) acompanha a resolução de abertura.

### Sequência da T6

1. Fixar os casos funcionais da base: Orbit, Pair, replay e demonstração MCP.
2. Derivar tamanho de superfície, profundidade, projeção e layout do PPM da área cliente concedida. Verificar alinhamento de linhas e compatibilidade no padrão.
3. Conectar o par de dimensões à CLI, à sessão e ao MCP. Validar rejeições, novo início e a matriz gráfica nas três resoluções.
4. Entregar T6-04 em PR separado após a base T6-02–03: redimensionamento, DPI e retomada.
5. Executar T6-05 como calibração pública independente do ensaio reservado.
6. Avaliar T6-06a–d e T6-06f por critérios independentes; propor T6-06e somente se T6-06a revelar necessidade observável.
7. Preparar T6-07 como ensaio reservado, com avaliador independente e revisões de base, defeito e correção verificadas.
8. Investigar T6-08 de forma exploratória somente com hipótese e carga reproduzível.

## Como tratar uma mudança

Defina o caso mínimo, o comportamento esperado e os limites de cobertura. Atualize os contratos públicos na mesma mudança e siga o [fluxo de contribuição](../CONTRIBUTING.md). Não use o plano como diário de execução; vincule o trabalho aberto às issues.
