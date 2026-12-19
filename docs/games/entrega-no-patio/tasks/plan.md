# Plano de execução

Use o [design](../DESIGN.md) como contrato de partida e a [validação](../VALIDACAO.md) como referência de testes. Os arquivos sugeridos pertencem à Cry Less Engine. As entregas futuras começam com regressões pequenas e fecham com build e evidência. A pasta de planejamento não precisa virar um segundo repositório.

## Ordem e frentes

```text
T5-09 → T5-12 → T5-13 → T5-14 → T5-15 ─┐
                                        ├→ T5-16 → T5-17
        T5-10 → T5-11 ──────────────────┘
```

T5-12 depende do cenário. T5-13 usa a medição T5-07. T5-14 também usa diretamente T5-09 e T5-12. A frente T5-10/11 preserva as dependências da engine em integridade e reenvio de cena, anteriores a este projeto. T5-17 inclui as evidências de plataforma e recuperação das T5-06 e T5-08 como base, e exige nova execução para este jogo.

Priorizar um caminho de teste sem janela. T5-10 e T5-11 podem ser planejadas ou desenvolvidas em paralelo com a simulação, desde que as mudanças no runtime e no protocolo tenham fronteiras acordadas.

| Tarefa | Entrega mínima | Dependências | Pontos a tocar e verificação |
| --- | --- | --- | --- |
| T5-09 · S | Fechar mapa, ação, término, reinício e valores de referência | Nenhuma | Especificação, cena e roteiro nesta pasta. Inspecionar a cena pelo esquema atual e conferir o oráculo aritmético |
| T5-10 · M | Edição atômica de cena parada com revisão esperada. Alterar uma cópia, validar o lote e trocar só após sucesso | T5-02/03 e revisão da estabilização | Runtime e sessão. Provar conflito, erro na última operação, mudança válida e rejeição durante execução. Usar a fixture genérica da engine para a edição |
| T5-11 · M | Expor edição e recuperação no SDK, com consulta após resposta perdida | T5-10 | Adaptador, testes MCP e documentação. Testar duas, uma e zero referências, além de edição inválida |
| T5-12 · M | Estado puro da partida, passos fixos, agenda de entradas e rota de replay local | T5-09 | Runtime, CLI e testes. Comparar passo, posição e estado nas cadências simuladas, com pausa e atraso. Preservar Orbit |
| T5-13 · M | Atualizar a transformação do objeto móvel com câmera fixa. Marcar chão, borda, barreira e meta de forma legível | T5-07/12 | Renderer, cena e ensaio gráfico. Comparar transformação, captura e contadores. Aceitar invalidação do uniforme se for suficiente, sem reenviar malhas estáticas. Confirmar o caso de quadro parado |
| T5-14 · M | Mapear teclado para direção e reinício, limpar entradas em perda de foco e soltar tecla | T5-09/12/13 | Janela e runtime. Comparar a entrada de teclado à agenda por passo. Verificar prioridades, opostos e ausência de movimento residual |
| T5-15 · M | Limites, colisão, passagem lateral, meta e reinício determinístico | T5-14 | Runtime e cenas de teste. Executar a sequência até a vitória e repetir os casos de contato, limiar e reset |
| T5-16 · M | Expor consulta, lotes de passos, reset e modo de controle no protocolo e no adaptador | T5-11/15 | Sessão e SDK. Roteiro válido, pedido inválido, comando antigo e resposta perdida. Estado inválido ou obsoleto preserva posição, passo e rodada |
| T5-17 · M | Demonstrar localmente e pelo SDK a partida inteira, a captura e a nova rodada | T5-06/08/16 | Testes de integração e relatório com Windows, Wayland e X11. Preservar T4.2 e registrar ambientes sem cobertura |

## Proposta de contrato para T5-16

Os nomes seguintes são provisórios e precisam ser ajustados ao estilo da sessão antes de implementar. A versão atual ainda não expõe essas operações.

| Operação proposta | Entrada mínima | Verificação |
| --- | --- | --- |
| `game.state` | ID da execução | Retorna ID da rodada, passo atual, posição XZ, status e modo de controle |
| `game.step` | ID da execução, ID da rodada, passo esperado, direção e quantidade de 1 a 120 | Validar tudo antes de executar. Retornar quantos passos ocorreram e interromper o lote na vitória |
| `game.reset` | ID da execução, ID da rodada e passo esperado | Retornar nova rodada, passo 0, posição inicial e estado em jogo |

Distinguir ausência de entrada de direção inválida. Definir a direção neutra como valor válido. Bloquear passos após vitória e permitir reset. Se a resposta a um mutador se perder, ler o estado antes de tentar outra ação. Uma vez que um lote avançou o contador, repetir o passo esperado anterior deve falhar. Após reset, a rodada anterior deve falhar mesmo quando o contador coincidir.

A CLI de replay precisa conseguir executar sem criar janela ou dispositivo gráfico. O SDK pode usar uma janela em modo comandado durante a demonstração da T5-17. A rota sem GPU é requisito local do jogo. Qualquer modo adicional de MCP sem janela deve ser planejado como extensão se exigir mudar a inicialização da sessão.

## Pontos de controle

1. **Cenário e protocolo de edição · T5-09/10/11.** O oráculo fecha a rota. Uma edição inválida preserva a cena. O cliente consegue consultar a revisão atual.
2. **Movimento visível · T5-12/13/14.** Mover e parar o cubo com teclado. Comparar com a agenda sem janela e verificar que o piso e a barreira preservam suas posições.
3. **Partida e agente · T5-15/16/17.** Esbarrar, contornar, vencer e reiniciar nas duas rotas. Verificar a matriz de plataformas e registrar lacunas antes de declarar a partida pronta.
