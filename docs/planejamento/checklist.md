# Checklist do projeto

O estado de trabalho fica nas [issues](https://github.com/levy3497/Cry-Less-Engine/issues); as prioridades estão no [roadmap](../projeto/roadmap.md).

Para as capacidades já publicadas, consulte o [estado da branch principal](../projeto/roadmap.md#disponível-na-branch-principal).

## T6 · ciclo concluído

- [x] T6-01 · Linha de base de Orbit, Pair, demo MCP e replay.
- [x] T6-02 · Projeção e captura derivadas da dimensão efetiva, com regressões de alinhamento e formato.
- [x] T6-03 · CLI, sessão JSON e MCP com resolução de abertura e validação na matriz disponível.
- [x] A primeira entrega foi revisada e integrada à main após a CI.
- [x] Conferir o ajuste de tamanho pelo compositor e inspecionar visualmente a passagem nas três resoluções.
- [x] T6-04 · Redimensionamento e retomada foram implementados e ensaiados no Windows, Wayland e X11.
- [x] Tela cheia sem bordas foi implementada localmente e ensaiada em Windows, Wayland e X11. Os ensaios verificaram estado da partida, tamanho da janela ao sair e dimensões das capturas.
- [x] O ensaio inicial da engine foi documentado com critérios de tela cheia, retomada, vitória e reset.
- [x] T6-05 · A preparação do caso público verificou base, falha repetida e referência corrigida.
- [x] A calibração pública reproduziu a falha de vitória. O avaliador reaplicou o teste e o patch separadamente e validou o replay corrigido.
- [x] T6-06a · O jogador recebeu um losango claro na vitória. O teste confirmou sua presença no 192 e a ausência antes da vitória e após o reset.
- [x] T6-06b · A meta deixou de escurecer o piso. Os ensaios compararam início, contato e passagem, com medição em duas cargas.
- [x] T6-06c · A abertura da barreira recebeu iluminação de preenchimento. Os ensaios preservaram a leitura da meta e as capturas de Orbit e Pair.
- [x] T6-06d · O esquema passou a aceitar materiais por objeto, com padrões compatíveis e regressão de captura e de recursos.
- [x] T6-06f · O sinal de vitória foi ligado à transição da rodada e verificado com saída em memória.
- [x] T6-06e · A avaliação da solução estática distinguiu o jogador da meta. A proposta de animação ficou condicionada a uma lacuna observável.
- [x] T6-07 · A preparação verificou base, defeito reproduzível e referência corrigida em uma segunda cena.
- [x] O ensaio reservado entregou apenas o relato e a cópia defeituosa ao agente. O avaliador verificou o teste antes e depois da correção e confirmou a entrada reservada.
- [x] T6-08 · A coleta exploratória distinguiu desenho, cópia, espera, conversão e publicação em duas cargas.
- [x] O coletor local gerou e comparou amostras em release. O [tutorial](../guias/analytics.md) registrou o procedimento para repetir as medições.

## Validações transferidas ao próximo ciclo

- [ ] Ampliar a [matriz de aceite](../historico/t6-apresentacao.md#evidência-da-primeira-entrega) com Linux em GPU física.
- [ ] Ampliar a cobertura de janela com troca física entre monitores e proporções extremas.
- [ ] Medir latência e custo do sinal em um dispositivo real.
- [ ] Repetir a coleta em release e hardware de referência antes de propor uma otimização da captura.

## Em aberto

- [ ] Consolidar contratos da base e cobertura de regressões.
- [ ] Distinguir cobertura gráfica por software de validação em hardware físico.
- [ ] Definir contratos de persistência e conteúdo antes de ampliar o runtime.
