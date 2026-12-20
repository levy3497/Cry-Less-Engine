# It Was Right There

A meta verde está logo ali, do outro lado da parede. Contorne a parede pela direita e coloque toda a base do cubo na meta.

| Arquivo | Conteúdo |
| --- | --- |
| [Design](DESIGN.md) | Regras, controles e mapa em planta |
| [Plano de execução](planejamento/plano.md) | Entregas da T5-09 à T5-17, dependências e pontos de controle |
| [Checklist](planejamento/checklist.md) | Critérios e evidências por tarefa |
| [Critérios de revisão](AUDITORIA.md) | Contratos que o jogo exercita |
| [Validação](VALIDACAO.md) | Ensaio inicial da engine, roteiro de referência e matriz de ambiente |
| [Cena de referência](../../../examples/games/it-was-right-there/cena-de-referencia.json) | Geometria e câmera da partida |
| [Roteiro de referência](../../../examples/games/it-was-right-there/roteiro-de-referencia.json) | Entradas e pontos de controle usados pelos testes |

## Jogar

Na raiz do repositório, abra a janela com o comando abaixo. Use WASD ou as setas para mover e R para reiniciar.

```sh
cargo run --locked -- game play
```

Para ajustar a janela de abertura, acrescente `--width 1280 --height 720` ao comando `game play`. O [contrato de resolução](../../guias/desenvolvimento.md#cena-orbit) também vale para a partida.

A opção `--fullscreen` foi acrescentada para abrir a partida em tela cheia. Use **F11** para alternar entre os modos.

A partida recebeu um sinal sonoro curto ao vencer, tanto com teclado quanto em modo comandado. O sinal foi cancelado ao suspender a apresentação ou reiniciar a rodada. Na ausência de saída de áudio, a partida pôde continuar.

Para reproduzir o roteiro e obter os sete estados em JSON, execute o replay sem janela.

```sh
cargo run --locked -- game replay
```

Para conduzir a partida passo a passo com uma janela observadora, use o [contrato MCP](../../referencia/mcp.md#partida-comandada).
