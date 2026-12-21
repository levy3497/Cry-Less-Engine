# Tutorial de análise de desempenho e validação

Use este roteiro para responder a uma pergunta sobre a engine, coletar uma referência e repetir a mesma coleta após uma alteração. O coletor foi colocado em `tools/benchmarks` e executou a CLI local. O relatório reuniu as medições em JSON para comparação e planilhas.

## 1. Escolha a pergunta e a medida

| Pergunta | Coleta |
| --- | --- |
| A cena passou a demorar mais para iniciar e encerrar? | Compare `process_ms` com o mesmo cenário, número de quadros e backend. |
| Em que etapa aumentou o custo de um quadro? | Compare as métricas `steady.cpu.*` e, quando disponíveis, `steady.gpu.*`. |
| O custo apareceu na captura? | Use `--capture` e compare as métricas `capture.*` nas duas versões. |
| A partida ou a sessão mudou de comportamento? | Execute o replay, os testes Rust e o roteiro de integração MCP. Compare estados e passos esperados. |
| A alteração aumentou memória ou latência de áudio? | Faça uma coleta separada no ambiente de referência com os critérios de memória e áudio indicados ao final. |

## 2. Prepare as ferramentas e escolha uma configuração

1. Siga a [instalação da engine](instalacao.md) e instale Python 3.11 ou superior. Abra um terminal na raiz do projeto, onde está `Cargo.toml`.
2. Abra a sessão gráfica usada na comparação. Use `dx12` no Windows ou `vulkan` no Linux. No Windows também é possível escolher `vulkan` se a instalação tiver suporte.
3. Registre localmente a revisão com `git rev-parse --short HEAD` e a condição do ensaio, como resolução, alimentação e sessão gráfica. Compare as duas versões na mesma máquina e com a mesma configuração.
4. Compile em modo `release` antes de iniciar. Deixe o terminal executar a coleta sem mover, redimensionar ou minimizar a janela.

```sh
cargo build --release --locked
```

## 3. Faça a coleta de referência

Comece com Orbit a 768 × 512, um aquecimento e sete processos medidos de 60 quadros. O relatório ficará em `target/analytics/`.

**Windows (PowerShell)**

```powershell
python tools/benchmarks/analytics.py collect --binary target/release/cryless.exe --backend dx12 --scenario orbit --frames 60 --warmup 1 --runs 7 --output target/analytics/base-orbit.json
```

**Linux**

```sh
python3 tools/benchmarks/analytics.py collect --binary target/release/cryless --backend vulkan --scenario orbit --frames 60 --warmup 1 --runs 7 --output target/analytics/base-orbit.json
```

Para um teste rápido do procedimento, use `--frames 4 --runs 2 --warmup 0`. Os cenários `pair` e `pyramids` carregaram as cenas JSON de exemplo. Para o jogo de referência com captura, use `--scenario game --capture` e outro nome de arquivo, como `base-jogo-captura.json`. O PPM foi validado pelo cabeçalho e pelo tamanho e ficou somente na pasta temporária da execução. Para medir desenho e cópia na GPU, acrescente `--gpu-timestamps` nas duas coletas. Para medir outra resolução, informe `--width` e `--height` nas duas coletas e confira `effective` no JSON. A área solicitada teve o limite de 2.073.600 pixels.

## 4. Colete a versão candidata e compare

Com a alteração aplicada, recompile em `release`. Repita exatamente o comando anterior com `candidate-orbit.json` no fim. Compare os dois relatórios. No Linux, use `python3`.

```sh
python tools/benchmarks/analytics.py compare target/analytics/base-orbit.json target/analytics/candidate-orbit.json > target/analytics/comparacao-orbit.json
```

O comparador exigiu a mesma configuração, dimensões efetivas, tipo de dispositivo, sessão gráfica e número de execuções. Confira também se as duas coletas usaram o mesmo computador. Para copiar os dados para uma planilha, use uma linha por métrica e colunas para `n`, p50 e p95 de cada versão e variação percentual do p50. O JSON da comparação trouxe esses campos. Se a variação for parecida com a dispersão, repita alternando qual versão roda primeiro.

## 5. Interprete o relatório

| Campo | Leitura |
| --- | --- |
| `binary_sha256` | Identificou o executável medido. A revisão anotada junto da coleta associou esse binário ao código. |
| `configuration` e `effective` | Mostraram o cenário pedido e a configuração gráfica efetiva. O compositor pôde ajustar o tamanho. |
| `runs` | Reuniu os tempos por processo e as amostras em nanossegundos por quadro. O aquecimento ficou fora da série. |
| `summary_ms` | Reuniu contagem `n`, mediana (p50) e p95 em milissegundos. O p95 usou a posição `ceil(0,95 × n)` na série ordenada. Com poucas amostras, ficou perto do valor máximo. |
| `process_ms` | Incluiu inicialização, execução e encerramento do processo. |
| `first.*`, `steady.*`, `capture.*` | Separaram o primeiro quadro, os quadros intermediários e o quadro de captura. Os tempos de CPU incluíram esperas do backend. GPU e CPU puderam se sobrepor. Consulte as séries individualmente. |
| `capture.cpu.readback_wait_ms`, `convert_ms`, `publish_ms` | Separaram a espera de leitura, a conversão para RGB e a gravação. Compare com a mesma resolução e condições de armazenamento. |
| `gpu_status` | Indicou coleta desligada, indisponível, parcial ou completa. O valor `null` no campo de variação indicou uma comparação indisponível, como nos casos de amostras incompletas ou referência de zero. |

Use a mediana para comparar o comportamento típico e o p95 para investigar os valores mais altos. A quantidade de quadros foi a contagem de apresentações submetidas. Para chegar a uma conclusão sobre fluidez, examine também a cadência e a influência da sincronização com o display. Uma execução com Vulkan por software serviu para verificar o fluxo funcional e ficou em uma série separada das medições em GPU física.

## 6. Confira o comportamento e registre o resultado

```sh
cargo test --workspace --locked
cargo run --release --locked -- game replay
```

No replay do jogo de referência, confira `em_jogo` no passo 191, `vitoria` no 192 e o reset no passo 0. Para validar sessão, entrada, redimensionamento e captura, siga o [roteiro funcional](testes-funcionais.md) e a [validação da partida](../games/it-was-right-there/VALIDACAO.md). Para uso de memória, siga [memória e recursos](../validacao/memoria-e-recursos.md). Para latência de áudio, use uma saída física e meça o intervalo entre a transição de vitória e o começo do sinal na saída. Registre o método junto do resultado.

Guarde os relatórios e arquivos de trabalho em `target/analytics/`. Em uma revisão pública, descreva a pergunta, o cenário, o comando reproduzível, a verificação funcional e o limite da conclusão. Veja os [critérios de medição](../validacao/criterios-de-medicao.md).

## Se a coleta parar

| Sintoma | O que conferir |
| --- | --- |
| O processo da engine terminou com erro | Rode `target/release/cryless scene --backend vulkan --frames 4` no Linux ou `target/release/cryless.exe scene --backend dx12 --frames 4` no Windows. O retorno da CLI indicou a causa. |
| O coletor excedeu o tempo | Abra uma sessão gráfica ativa, confira o backend e mantenha a janela visível. Para um ensaio longo, ajuste `--timeout` em segundos. |
| Faltaram amostras da GPU | Confira `gpu_status`. Use os tempos de CPU e repita com a mesma configuração em um dispositivo que ofereça timestamps para comparar GPU. |
| A comparação recusou os relatórios | Confira cenário, backend, modo de captura, contagem de quadros e execuções, dimensões efetivas e tipo de dispositivo. |
| O arquivo de destino já existia | Use outro nome de relatório. |


## Escala por fase

Execute a partir da raiz. Redirecione as linhas JSON para um arquivo privado.

```sh
python -B tools/benchmarks/scene_scale.py target/release/cryless vulkan 1000 10000 100000
python -B tools/benchmarks/scene_scale.py target/release/cryless vulkan 1000 10000 100000 --shared
python -B tools/benchmarks/scene_scale.py target/release/cryless vulkan 1000 10000 100000 --shared --rig-project examples/projects/clips
python -B tools/benchmarks/scene_scale.py target/release/cryless vulkan 1000 10000 100000 --shared --shadows --rig-project examples/projects/clips
```

A prova separa admissão de lotes, validação ao reabrir e tempo até o primeiro quadro. Depois compara a mesma cena dentro e fora do frustum. O p95 do passo com rig é tempo total da operação, incluindo o tick e a atualização de pose. A telemetria cobre a duração de cada execução, separa os enquadramentos e os quadros de captura e descarta amostras GPU sem quadro CPU correspondente. Execute os cenários com `--rig-project` após incluir o suporte a clips. A preparação inclui os subintervalos de culling e uniforms. `cull` registra o recálculo do frustum e `cull_reuse` registra a verificação quando o resultado é reaproveitado. Tempos GPU representam passes de cor e cópia quando o backend fornece timestamps. Compare rodadas com e sem sombra para observar o custo total da configuração de sombra. Os tamanhos de upload não medem residência. No Windows, contadores de processo expõem memória GPU dedicada e compartilhada quando disponíveis. Valores ausentes ficam nulos.

A contagem de cubos ou malhas compartilhadas mede instâncias estáticas. A variante de rig acrescenta dois atores e não projeta resultados para milhares de rigs. Nenhum resultado local substitui a matriz de CI ou representa outro dispositivo.
