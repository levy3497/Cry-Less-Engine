# Roadmap proposto

O [checklist](../tasks/todo.md) registra o estado verificado de cada entrega. A fundação passou na [CI do PR #1](https://github.com/levy3497/Cry-Less-Engine/actions/runs/50391570616). O [guia para agentes](GETTING_STARTED.md) explica a instalação e a conexão com uma sessão local.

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

A [entrega inicial de malhas](T5.md) cobre importação inline, compartilhamento, inspeção e descarregamento por cena. O [primeiro controle P0](T5.md#controle-p0) cobre continuidade da edição e limites de transporte. O [segundo controle](T5.md#controle-de-consultas-e-diagnósticos) validou resumo, histórico e gráficos em Windows e Linux virtualizado. Faltam GPU física Linux e CI desta revisão.

Integrar assets, física, animação, áudio, iluminação e scripting conforme requisitos e decisões aprovadas.

**Conclusão:** um jogo 3D pequeno pode ser construído e executado. O cenário escolhido é [It Was Right There](games/it-was-right-there/README.md).

## Fase 6 — Eficiência verificável

Adicionar profiling, benchmarks reproduzíveis, limites de recursos, streaming e testes de regressão.

**Conclusão:** custos por subsistema são observáveis e regressões podem ser detectadas.

## Fase 7 — Validação generalista

Construir casos de validação de diferentes gêneros, incluindo voxel, plataforma 3D e personagens animados.

**Conclusão:** os cenários usam o mesmo núcleo sem reescrever a arquitetura para cada um.

A ordem pode mudar por evidência técnica; mudanças relevantes devem atualizar este documento e, quando necessário, um ADR.
