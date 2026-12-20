# Plano de implementação

A [visão do projeto](../projeto/visao.md) e o [roadmap](../projeto/roadmap.md) descrevem direção e escopo. O [checklist](checklist.md) acompanha o trabalho em aberto.

## Fase 6 — Evolução audiovisual e eficiência verificável

A [especificação da T6](../historico/t6-apresentacao.md) define os critérios da primeira entrega e das propostas seguintes. A [issue #13](https://github.com/levy3497/Cry-Less-Engine/issues/13) acompanha a resolução de abertura.

### Sequência da T6

1. Fixar os casos funcionais da base: Orbit, Pair, replay e demonstração MCP.
2. Derivar tamanho de superfície, profundidade, projeção e layout do PPM da área cliente concedida. Verificar alinhamento de linhas e compatibilidade no padrão.
3. Conectar o par de dimensões à CLI, à sessão e ao MCP. Validar rejeições, novo início e a matriz gráfica nas três resoluções.
4. Entregar T6-04 em PR separado após a base T6-02–03: redimensionamento, DPI e retomada.
5. Executar T6-05 como calibração pública independente do ensaio reservado.
6. Avaliar T6-06a–d e T6-06f por critérios independentes; propor T6-06e somente se T6-06a revelar necessidade observável.
7. Executar T6-07 como ensaio reservado, com avaliador independente e revisões de base, defeito e correção verificadas.
8. Investigar T6-08 de forma exploratória somente com hipótese e carga reproduzível.

### Validações do próximo ciclo

1. Ampliar a matriz de proporções em Windows, Wayland e X11. Incluir retrato e paisagem larga dentro dos limites da área cliente. Conferir projeção, leitura da passagem e dimensões de captura, com o estado preservado no passo 191 até vitória e reset.
2. Preparar os ensaios físicos de janela e áudio. Em Linux com GPU física, repetir a matriz de resolução. Em dois monitores com escalas diferentes, verificar a mudança da área cliente e a retomada. Em uma saída de áudio real, medir a latência entre a vitória e o início do sinal, além do custo de processamento.
3. Repetir a T6-08 em modo release no hardware de referência. Usar a cena da partida e a carga de 32 objetos com a mesma resolução. Comparar desenho, cópia, espera, conversão e publicação. Qualquer proposta de otimização deverá preservar o PPM e o estado da partida no mesmo roteiro.
4. Comparar o replay atual com um verificador de pontos de controle em casos pareados, com agentes em sessões novas e orçamento idêntico. Medir tempo até a reprodução, comandos de teste e intervenções. O verificador deverá apontar o primeiro ponto divergente, sinalizar falha pelo código de saída e aprovar o replay de referência. Manter o contrato atual da CLI como referência da comparação. Só propor integração ao runtime se a comparação demonstrar benefício.

## Como tratar uma mudança

Defina o caso mínimo, o comportamento esperado e os limites de cobertura. Atualize os contratos públicos na mesma mudança e siga o [fluxo de contribuição](../../CONTRIBUTING.md). Não use o plano como diário de execução; vincule o trabalho aberto às issues.
