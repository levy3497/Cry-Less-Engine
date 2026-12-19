# Roadmap da Cry Less Engine

A engine está em alfa inicial. O [checklist](../tasks/todo.md) registra as entregas verificadas. Os [pull requests abertos](https://github.com/levy3497/Cry-Less-Engine/pulls) mostram o trabalho em revisão e as [issues](https://github.com/levy3497/Cry-Less-Engine/issues) são o lugar para propostas e problemas. A fundação passou na [CI do PR #1](https://github.com/levy3497/Cry-Less-Engine/actions/runs/50391570616). O [guia para agentes](GETTING_STARTED.md) explica a instalação e a conexão com uma sessão local.

## Fase 1 — Fundação

Estabelecer workspace, tratamento de erros, logging, configuração e compilação para Windows e Linux.

**Conclusão:** projeto mínimo compila e executa nos dois alvos; contratos iniciais documentados.

## Fase 2 — Renderização mínima

Prototipar janela, inicialização gráfica, câmera, geometria, textura e materiais básicos.

**Conclusão:** cena 3D mínima executa e expõe métricas de CPU/GPU e memória.

## Fase 3 — Runtime, ECS e cenas

Implementar entidades, componentes, sistemas, transformações, cenas e eventos.

**Conclusão:** cena com objetos e sistemas funciona sem depender do editor.

## Fase 4 — Operação por agentes

Adicionar interface estruturada, CLI, inspeção, execução automatizada e diagnósticos.

**Conclusão:** um agente consegue criar, executar e inspecionar uma cena sem edição manual de arquivos internos.

## Fase 5 — Capacidades de jogo

A [entrega inicial de malhas](T5.md) cobre importação inline, compartilhamento, inspeção e descarregamento por cena. O [primeiro controle P0](T5.md#controle-p0) cobre continuidade da edição e limites de transporte. O [segundo controle](T5.md#controle-de-consultas-e-diagnósticos) validou resumo, histórico e gráficos em Windows e Linux virtualizado. A validação em GPU física Linux segue pendente.

Integrar assets, física, animação, áudio, iluminação e scripting conforme requisitos e decisões aprovadas.

**Estado do marco jogável:** [It Was Right There](games/it-was-right-there/README.md) foi implementado e verificado na branch de jogo. A integração na `main` está no [PR #3](https://github.com/levy3497/Cry-Less-Engine/pull/3). As investigações de [T5-18 a T5-23](T5.md#t5-18--malha-indexada-e-uvs) foram concluídas. A validação complementar em hardware adicional segue aberta. A T6 está em planejamento.

## Fase 6 — Evolução audiovisual e eficiência verificável

A [T5 Nightly](T5_NIGHTLY.md) antecede a primeira entrega da T6. Ela mede e otimiza o marco jogável atual, corrige regressões reproduzíveis e prepara a base de comparação. A validação externa da T5 continua aberta.

A primeira entrega técnica proposta configura a resolução de abertura e mantém janela, projeção e captura coerentes. O redimensionamento em execução, o DPI e a retomada entram na entrega seguinte. O [plano técnico](T6.md) define a matriz de aceite com It Was Right There e os controles de desempenho.

| Frente | Critério proposto |
| --- | --- |
| Resolução e redimensionamento | Variar o espaço da janela sem distorcer a câmera ou interromper a partida. Conferir dimensões e enquadramento da captura. |
| Sombras | Comparar a legibilidade da cena e o custo gráfico em um conjunto de condições reproduzíveis. |
| Iluminação e materiais | Melhorar o contraste da abertura e distinguir as superfícies de jogo com custo medido. |
| Efeitos visuais | Acrescentar feedback de jogo e verificar sua consistência nas capturas e seu custo em tempo de quadro. |
| Áudio | Tocar sinais de jogo em eventos definidos e verificar o comportamento durante pausa, vitória e reinício. |
| Profiling e recursos | Registrar ambiente, carga, tempo de quadro e uso de recursos. Usar os resultados para priorizar limites e streaming. |

A [validação por agente](AGENT_VALIDATION.md) é uma frente experimental. Ela avalia se um agente consegue descobrir, reproduzir e corrigir um defeito que recebeu apenas pelo sintoma. Use as etapas e as dependências do [plano da T6](../tasks/plan.md#sequência-proposta-para-a-t6) para ordenar o trabalho.

Abra uma issue por frente quando houver um caso concreto de implementação. O [plano de execução](../tasks/plan.md#fase-6--evolução-audiovisual-e-eficiência-verificável) registra os critérios de conclusão.

## Fase 7 — Validação generalista

Construir casos de validação de diferentes gêneros, incluindo voxel, plataforma 3D e personagens animados.

**Conclusão:** os cenários usam o mesmo núcleo sem reescrever a arquitetura para cada um.

A ordem pode mudar por evidência técnica; mudanças relevantes devem atualizar este documento e, quando necessário, um ADR.
