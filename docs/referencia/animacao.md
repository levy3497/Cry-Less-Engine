# Animação

A engine importa GLB com um skin e até 16 clipes. Cada clipe aceita até 64 canais LINEAR de rotação ou translação e até 4096 chaves por canal, dentro do teto de 8192 chaves por rig. O motor avalia a pose na CPU e envia os vértices deformados aos passes de cor e profundidade.

## Seleção por entidade

`asset_inspect` lista os clipes disponíveis em `animation.clips`. Em `state.playback`, cada entidade seleciona o clipe por índice iniciado em zero ou pelo nome exato. Este trecho configura a entrada de uma entidade com malha skinned.

```json
{
  "actor": {
    "clip": "turn",
    "phase_ticks": 0,
    "rate": 1,
    "mode": "once"
  }
}
```

| Modo | Comportamento |
| --- | --- |
| `once` | Avança uma vez e conserva a última pose. |
| `loop` | Volta ao início a cada ciclo. |
| `ping_pong` | Alterna o sentido. É o modo padrão. |
| `rest` | Usa a pose de repouso sem amostrar o clipe. |

O tempo vem dos ticks do run. A taxa zero conserva a fase inicial e o reset restaura essa fase. Uma execução de projeto que permanece no tick zero mostra a pose inicial. A ausência de uma entrada de playback seleciona o clipe zero, com taxa padrão zero para cenas compostas e um para modelos legados.

## Provas e limites

O [projeto Clips](../../examples/projects/clips/README.md) coloca duas entidades no mesmo rig. A esquerda mantém a última pose e a direita repete. A prova em Vulkan compara as duas poses e o reset.

O importador rejeita canais de escala, interpolação não LINEAR, alvos de morfologia e mais de um skin. Ações podem trocar o clipe de uma entidade com `playback`, com transição de 1 a 600 ticks e até quatro camadas ([ADR 0038](../decisoes/0038-clip-transitions.md)). IK e retargeting continuam fora do contrato atual. O [ADR 0020](../decisoes/0020-animation-clips.md) registra o contrato e o orçamento. A [referência MCP](mcp.md) descreve o uso na sessão.
