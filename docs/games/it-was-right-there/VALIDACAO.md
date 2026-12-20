# Validação da partida

A [cena](../../../examples/games/it-was-right-there/cena-de-referencia.json) fornece a geometria da partida. O [roteiro JSON](../../../examples/games/it-was-right-there/roteiro-de-referencia.json) é a entrada do replay local e o oráculo dos testes SDK.

## Roteiro principal

Cada linha de movimento mantém a direção pelo número indicado de passos. O estado esperado usa posição central em XZ. Todos os valores de posição abaixo são múltiplos de 1/16.

| Entrada | Passo acumulado | X, Z | Estado |
| --- | ---: | --- | --- |
| Início | 0 | (0, 3) | Em jogo |
| W × 48 | 48 | (0, 1) | Em jogo. Encosta após 32 passos e fica bloqueado nos 16 seguintes |
| D × 48 | 96 | (3, 1) | Em jogo. Percorre a borda e chega à abertura |
| W × 56 | 152 | (3, −2,5) | Em jogo. Ultrapassa a barreira |
| A × 39 | 191 | (0,5625, −2,5) | Em jogo. A base ainda ultrapassa a meta |
| A × 1 | 192 | (0,5, −2,5) | Vitória. A base está inteiramente na meta |
| R | 0 | (0, 3) | Em jogo, nova rodada |

O passo conta pulsos válidos de simulação, inclusive quando o movimento do pulso encontra obstáculo. Após vitória, a posição e o passo permanecem fixos até reiniciar. Um lote comandado termina no primeiro passo vitorioso, mesmo se tiver pedido mais passos.

## Casos obrigatórios

| Caso | Oráculo |
| --- | --- |
| Borda externa | Após insistir contra cada limite do pátio, o centro para em X ou Z igual a ±4,5 |
| Contato e tangência | A barreira bloqueia em Z = 1 vindo do sul e Z = −1 vindo do norte. Após contato, a direção tangencial continua válida |
| Limiar da abertura | Em X = 2,4375, mover para −Z a partir de Z = 1 continua bloqueado. Em X = 2,5, a passagem é permitida |
| Opostos e canto | W com S se anulam. A com D se anulam. W com D usa +X. Movimentos em cantos deixam o cubo sem sobreposição |
| Vitória limiar | Passo 191 continua em jogo. O passo 192 vence por contenção inclusiva da base. A posição fica fixa até R |
| Temporização | Repartir a mesma agenda por passo entre 30, 60 e 120 Hz simulados. Conferir estado exatamente igual após os mesmos 192 passos. Inserir pausa e atraso acima do teto e verificar que o excesso não vira um salto |
| Foco e reset | Perder foco com W pressionado, recuperar foco, soltar tecla, reiniciar. Nenhum comando antigo movimenta a rodada nova |
| Reenvio MCP | Aplicar um lote e reenviar com passo esperado antigo. Repetir após reset com a rodada antiga. Consultar e conferir que as rejeições preservam posição e passo |
| Captura e consulta | Em modo comandado, capturar e consultar entre dois lotes. A posição, a rodada e o passo permanecem iguais |
| Proteção do protocolo | Comando inválido falha antes de qualquer passo. Conflito de revisão preserva cena e geometria antes de uma partida nova |

## Matriz de aceite

| Rota | O que verificar |
| --- | --- |
| Replay sem janela | Duas execuções da mesma revisão reproduzem os estados do roteiro. |
| Teclado | Contato, passagem, vitória e reinício respeitam as regras. |
| Sessão MCP | Passo, rodada e posição permanecem estáveis durante consultas e capturas. |
| Regressões | A suíte Rust e os testes MCP preservam a execução das cenas de referência. |

O estado da partida é comparado por posição, passo e resultado. Comparar capturas não exige arquivos idênticos entre drivers.

## Ensaio inicial da engine

A partida de referência foi usada para verificar janela, apresentação, entrada e som numa mesma execução. O roteiro abaixo reuniu os casos já ensaiados e permite repeti-los numa sessão gráfica.

Da raiz do repositório, abra a partida em tela cheia.

```sh
cargo run --locked -- game play --fullscreen
```

| Ação | Resultado esperado |
| --- | --- |
| Pressione **F11**, redimensione a janela e pressione **F11** duas vezes. | A janela recupera o tamanho anterior ao sair da tela cheia. A imagem acompanha a área disponível e o cubo preserva a posição. |
| Use **WASD** ou as **setas** e contorne a barreira pela direita. | O piso da abertura aparece mais iluminado. A meta verde e o jogador continuam distinguíveis. |
| Minimize enquanto se move, solte a tecla e restaure. | A partida retoma da posição em que parou, sem aplicar movimento acumulado. |
| Coloque toda a base do cubo dentro da meta. | O jogador fica roxo com um losango rosa claro. O sinal de vitória toca uma vez, quando houver saída de áudio. |
| Pressione **R** e vença de novo. | O jogador volta à posição inicial, o losango desaparece e a próxima vitória dispara um novo sinal. |

O roteiro MCP abaixo também verificou o limiar da vitória por captura. O losango esteve ausente no passo 191, apareceu no 192 e desapareceu após o reset. A captura e a consulta preservaram posição, passo e rodada. A validação do sinal usou também amostras em memória e uma saída ALSA de teste.

## Execução

Da raiz do repositório, execute:

```sh
cargo test --workspace --locked
cargo run --locked -- game replay
```

Para rodar com teclado, use `cargo run --locked -- game play` em uma sessão gráfica. Para o teste MCP, primeiro instale o SDK com `npm ci --prefix tools/mcp --ignore-scripts`. Em seguida:

```sh
cargo build --locked
node tools/mcp/test.mjs target/debug/cryless --live
```

No Windows, use `target/debug/cryless.exe`. Para Wayland e X11, siga a [preparação de testes gráficos](../../guias/desenvolvimento.md#integração-contínua). O [workflow](../../../.github/workflows/ci.yml) informa quais verificações são automatizadas. Uma execução com software não valida GPU física.

Para relatar falhas, use revisão, passo, resultado esperado e resultado observado. Não publique capturas, logs ou relatórios brutos da sessão.
