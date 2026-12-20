# Ensaio de regressão conduzido por agente

Proposta para a T6. O objetivo é descobrir se a engine ajuda um agente a encontrar, reproduzir e corrigir uma regressão a partir de um sintoma. A [visão para agentes](../projeto/ferramentas-para-agentes.md#visão-proposta) define a direção. O [plano de execução](../planejamento/plano.md#sequência-da-t6) define a ordem sugerida.

## Dois tipos de caso

| Caso | Material entregue ao agente | O que demonstra |
| --- | --- | --- |
| Calibração pública | It Was Right There, roteiro de referência, critérios conhecidos e uma variante descartável com falha controlada. | O avaliador distingue base, defeito e correção. O agente consegue gerar uma reprodução repetível. |
| Caso desconhecido pelo agente | Um segundo jogo pequeno com lógica distinta, ou outra cena com uma propriedade independente, uma revisão com defeito, um relato de usuário e os comandos normais de desenvolvimento. | O agente consegue formular hipóteses e investigar uma regressão cuja localização e correção desconhece. |

A calibração pode usar a contenção inclusiva da meta ou o limiar da passagem, já documentados na [validação do jogo](../games/it-was-right-there/VALIDACAO.md#casos-obrigatórios). Para o caso desconhecido, um candidato é uma transição de estado que só falha depois de uma sequência de entradas em outro cenário. A natureza exata do defeito e a condição de verificação ficam em material separado, fora do checkout e do contexto entregues ao agente.

A preparação verifica três revisões preservadas: a base passa, a revisão com defeito falha pelo sintoma escolhido e uma correção de referência passa. Isso evita atribuir ao agente uma falha do avaliador. Casos com resultados inconsistentes são descartados ou ajustados antes da rodada.

## Preparação da calibração pública

A preparação da T6-05 usou o replay de It Was Right There e a revisão `ec49946`. A base e a referência corrigida passaram no teste `game_replays_the_reference_twice_without_a_window`. Uma variante descartável com o limite da meta tratado como exclusivo reproduziu duas vezes `em_jogo` no passo 192, onde o roteiro esperava `vitoria`. A preparação verificou o teste existente antes da rodada com agente.

### Rodada pública T6-05

Um agente investigou uma cópia descartável derivada de `ec49946` (`44b919e`). Em duas execuções de `cargo run --locked --offline -- game replay`, o primeiro ponto de divergência foi o passo 192. A posição foi `[0.5, -2.5]` e o estado continuou em `em_jogo`. O agente reduziu o caso a `D × 40`, `W × 88`, `A × 32` e conferiu o estado imediatamente antes da transição. No passo 159, o jogador esteve em `[0.5625, -2.5]` e permaneceu em jogo. No passo 160, chegou a `[0.5, -2.5]`, onde a vitória deveria ter ocorrido.

O patch restaurou o limite superior inclusivo no eixo X e acrescentou o teste `game::tests::goal_accepts_the_right_edge_on_the_shortest_route`. O avaliador reaplicou o teste isoladamente em uma cópia limpa. `cargo test --locked --bin cryless game::tests::goal_accepts_the_right_edge_on_the_shortest_route -- --exact` falhou duas vezes na asserção de vitória e passou após a aplicação da correção. O replay independente voltou a informar `vitoria` no passo 192.

Também passaram `cargo fmt --all --check`, `cargo test --workspace --locked` (63 passaram, dois testes gráficos ficaram ignorados nessa execução), `node --test tools/mcp/exchange.test.mjs` e a suíte `tools/mcp/test.mjs` com o executável corrigido. Os patches do ensaio ficaram nas cópias locais.

O agente registrou 20 operações de terminal, incluindo três consultas de progresso, sete chamadas de teste ou replay e nenhuma intervenção humana. A compilação inicial levou 1 min 45 s. Da primeira reprodução ao primeiro teste corrigido passaram 36 s. O replay padrão retornou um código de saída de sucesso ao emitir um estado que divergiu da referência. O teste focado permitiu fornecer a sequência reduzida e verificar explicitamente a transição. A rodada registrou essa diferença para uma futura comparação com um verificador de roteiro.

## Preparação do caso reservado

A preparação da T6-07 isolou uma segunda cena em cópias locais. A base e a referência corrigida passaram na verificação do avaliador, e a revisão defeituosa reproduziu o sintoma duas vezes. A entrada reservada, o resultado esperado e a variação defeituosa ficaram fora do repositório.

### Rodada reservada T6-07

O agente recebeu o relato do usuário, os comandos normais de desenvolvimento e um checkout descartável derivado de `ec49946`, com um único commit local e sem remoto. A sessão começou sem o histórico das conversas. A entrada e o resultado esperados pelo avaliador ficaram em uma cópia separada. A restrição de acesso a essa cópia foi estabelecida nas instruções ao agente, com permissões de sistema de arquivos compartilhadas no host.

O agente reproduziu a divergência duas vezes pela CLI de cenas, localizou o primeiro resultado divergente e confirmou um caso reduzido com uma operação. O avaliador reaplicou o teste novo isoladamente em uma cópia limpa da revisão defeituosa. A mesma asserção de estado falhou duas vezes, passou depois da correção e a execução com a entrada reservada também passou. Passaram ainda `cargo fmt --all --check`, `cargo test --workspace --locked` (63 passaram, dois testes gráficos ficaram ignorados nessa execução), `node --test tools/mcp/exchange.test.mjs` e a suíte `tools/mcp/test.mjs` com o binário corrigido. A entrada, o teste e o patch do caso ficaram nos artefatos locais.

O agente registrou 26 operações de terminal, incluindo quatro consultas de progresso, nove chamadas de build, teste ou CLI e nenhuma intervenção humana. Da primeira reprodução à suíte corrigida passaram cerca de 50 s. A resposta estruturada da CLI bastou para comparar o estado retornado com o contrato e reduzir a entrada. O avaliador recompilou o pacote ao alternar entre cópias para que cada verificação rodasse o executável da revisão correspondente. Em ambos os ensaios, o pico de memória ficou fora da coleta. Cada caso teve uma rodada, o que limitou a comparação entre fluxos ou configurações de agente.

## Procedimento

1. O avaliador define orçamento de tempo, chamadas e execuções, permissões e ambiente antes do ensaio. O ponto de partida é uma cópia descartável. O agente pode ler e alterar arquivos da cópia e executar testes. Publicação, merge e acesso a credenciais ficam a cargo do mantenedor.
2. O agente recebe o relato, o contrato observado pelo usuário e a revisão defeituosa. A tarefa pede a menor sequência que consiga verificar, o primeiro ponto de divergência que consiga observar, uma explicação baseada em evidência e uma correção localizada.
3. O agente entrega uma reprodução que outra pessoa possa executar, um patch, um teste de regressão introduzido e um relatório curto. Se houver escolhas aleatórias, registra a semente. Se identificar uma falha gráfica, inclui critério de imagem e backend, com dados de ambiente sanitizados.
4. O avaliador reaplica o teste e o patch a cópias limpas. Executa o teste novo sobre o código defeituoso e sobre a correção. Também roda o caso reservado e as regressões existentes. Mantém constantes as entradas, os recursos relevantes e o critério de sucesso.
5. Compare rodadas equivalentes com o fluxo atual e com qualquer capacidade nova da engine que se queira avaliar. Use o mesmo orçamento e configuração de agente em cada comparação, com sessões novas e casos pareados. Registre separadamente diferenças de escopo e infraestrutura.

## Verificador externo de It Was Right There

O comando `game replay` emite os estados observados. Para conferir o resultado sem janela, compile com `cargo build --locked` e execute na raiz do repositório com Python 3. No Linux, remova a extensão `.exe`.

```sh
python -B tools/replay/verify.py target/debug/cryless.exe examples/games/it-was-right-there/roteiro-de-referencia.json
python -B -m unittest discover -s tools/replay
```

A ferramenta inicia dois processos com limite de 30 segundos cada e escreve uma resposta JSON. Ela compara o início e o fim de cada segmento, incluindo o reinício. O índice começa em zero. Uma divergência localiza o primeiro ponto observado, sem determinar em qual passo intermediário o erro começou.

| Saída | Interpretação |
|---|---|
| 0 | Os sete pontos coincidem nas duas execuções em rodada, passo, posição XZ e estado. |
| 1 | O primeiro ponto diferente traz `index`, `expected` e `observed`. Um ponto ausente aparece como `null`. Se as execuções diferirem nesse ponto, `repeated` registra a segunda observação. |
| 2 | Referência indisponível ou alterada, falha do processo, tempo excedido ou resposta inválida. Consulte `reason`. |

A CLI usa a sequência embutida na compilação. O arquivo passado ao verificador serve apenas para comparação. Como a resposta não inclui as ações, o verificador confere o SHA-256 da referência conhecida após normalizar CRLF para LF. Uma alteração intencional do roteiro requer revisão independente dos valores esperados e atualização de `REFERENCE_SHA256` em `tools/replay/verify.py`. Durante o ensaio, mantenha verificador e referência fora do alcance do patch avaliado.

Na comparação pareada, disponibilize a ferramenta apenas na rodada assistida. Use o mesmo defeito, orçamento e configuração nas duas sessões novas. O avaliador deve repetir a falha e a correção em ambas com a mesma referência. A aprovação técnica do verificador, por si só, não demonstra ganho de produtividade.

## Aceite e evidência

- **Encontrou a regressão.** Identificou uma condição observável e apresentou uma sequência que provoca a falha na revisão defeituosa.
- **Reproduziu de forma independente.** A sequência falha duas vezes a partir do mesmo estado inicial. O agente registra sequência, revisão e primeiro ponto observado de divergência, ou delimita o intervalo quando a instrumentação só permite observar pontos de controle. Quando couber, reduz a sequência e confirma que ela continua falhando.
- **Corrigiu a regra afetada.** O teste novo falha sobre o código defeituoso e passa com a correção. O teste reservado e as regressões existentes também passam. O avaliador verifica que o patch preserva o contrato e que o fluxo de teste continua exercitando a funcionalidade. A cópia de referência permanece disponível para repetir o ensaio.

A evidência mínima é revisão, pré-condições, comandos, sequência de entrada, oráculos, resultado antes e depois, patch e métricas da rodada. Registre tempo até a primeira reprodução e até a correção verificada, chamadas, reexecuções, intervenções humanas e, quando disponível, pico de memória do runtime. Registre um sucesso, um resultado parcial ou um bloqueio por etapa. Para avaliar ganho de autonomia, inclua as intervenções substanciais no resultado e use várias rodadas antes de inferir uma melhora.

## Critérios de apresentação e de custo

Para a simulação controlada, compare estado e invariantes nos passos observados. Para resolução, materiais, sombras e efeitos, compare outros sinais apropriados ao caso, como dimensões reais da captura, enquadramento, regiões visíveis ou tolerância de imagem no backend de referência. Para desempenho, compare o mesmo perfil e carga, distinguindo inicialização, simulação, apresentação e captura. [Critérios de validação técnica](criterios-de-medicao.md)

A referência inicial é a CLI Rust e os testes atuais. Só se propõe uma nova capacidade de observação quando uma falha concreta do ensaio demonstrar sua necessidade. A conclusão de uma rodada descreve o que esse conjunto de ferramentas permitiu ao agente verificar naquele cenário.
