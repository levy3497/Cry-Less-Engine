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

**Conclusão:** um jogo 3D pequeno pode ser construído e executado. O primeiro jogo de validação, **It Was Right There**, tem implementação e evidências no [PR #3](https://github.com/levy3497/Cry-Less-Engine/pull/3).

## Fase 6 — Evolução audiovisual e eficiência verificável

Frentes propostas para discussão e medição. Use o primeiro jogo de validação como cenário de referência quando a mudança afetar a apresentação.

| Frente | Critério proposto |
| --- | --- |
| Resolução e redimensionamento | Variar o espaço da janela sem distorcer a câmera ou interromper a partida. Conferir dimensões e enquadramento da captura. |
| Sombras | Comparar a legibilidade da cena e o custo gráfico em um conjunto de condições reproduzíveis. |
| Efeitos visuais | Acrescentar feedback de jogo e verificar sua consistência nas capturas e seu custo em tempo de quadro. |
| Áudio | Tocar sinais de jogo em eventos definidos e verificar o comportamento durante pausa, vitória e reinício. |
| Profiling e recursos | Registrar ambiente, carga, tempo de quadro e uso de recursos. Usar os resultados para priorizar limites e streaming. |

Abra uma issue por frente quando houver um caso concreto de implementação. O [plano de execução](../tasks/plan.md#fase-6--evolução-audiovisual-e-eficiência-verificável) registra os critérios de conclusão.

## Fase 7 — Validação generalista

Construir casos de validação de diferentes gêneros, incluindo voxel, plataforma 3D e personagens animados.

**Conclusão:** os cenários usam o mesmo núcleo sem reescrever a arquitetura para cada um.

A ordem pode mudar por evidência técnica; mudanças relevantes devem atualizar este documento e, quando necessário, um ADR.
