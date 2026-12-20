# Checklist do projeto

O estado de trabalho fica nas [issues](https://github.com/levy3497/Cry-Less-Engine/issues); as prioridades estão no [roadmap](../docs/ROADMAP.md).

Para as capacidades já publicadas, consulte o [estado da branch principal](../docs/ROADMAP.md#disponível-na-branch-principal).

## T6

- [x] T6-01 · Linha de base de Orbit, Pair, demo MCP e replay.
- [x] T6-02 · Projeção e captura derivadas da dimensão efetiva, com regressões de alinhamento e formato.
- [x] T6-03 · CLI, sessão JSON e MCP com resolução de abertura e validação na matriz disponível.
- [ ] Revisar a primeira entrega e concluir a integração com a main após a CI.
- [x] Conferir o ajuste de tamanho pelo compositor e inspecionar visualmente a passagem nas três resoluções.
- [ ] Ampliar a [matriz de aceite](../docs/T6.md#evidência-da-primeira-entrega) com Linux em GPU física.
- [ ] T6-04 · Redimensionamento, DPI e retomada em PR separado após T6-02–03.
- [ ] T6-05 · Calibração pública independente.
- [ ] T6-06a–d e T6-06f · Avaliar cada entrega por critério independente; considerar 06e somente se 06a demonstrar necessidade.
- [ ] T6-07 · Ensaio reservado com avaliador independente e revisões de base, defeito e correção verificadas.
- [ ] T6-08 · Medição exploratória condicionada a hipótese e carga reproduzível. Consulte a [especificação](../docs/T6.md).

## Em aberto

- [ ] Consolidar contratos da base e cobertura de regressões.
- [ ] Distinguir cobertura gráfica por software de validação em hardware físico.
- [ ] Definir contratos de persistência e conteúdo antes de ampliar o runtime.
