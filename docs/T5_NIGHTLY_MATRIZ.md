# T5N-06 · Matriz local parcial

A revisão de origem é `e9092870322afe05054f136583249957aaadcfcb`, com alterações locais de captura e testes. O executável release usado na coleta de memória tem SHA-256 `8a178c8713bae51abe24e3aa2259de91f83d8dc4304116f7e8b58017c73d51ab`. As células de referência usam Windows e uma GPU física AMD integrada. A cópia direta ainda não foi implementada nem medida.

| Ambiente | Estado |
| --- | --- |
| Windows, AMD integrada, Vulkan | Parcial: partida comandada e captura passaram; amostras de memória disponíveis. Orbit, Pair, T4.2 e reabertura ainda devem ser consolidados nesta rodada. |
| Windows, AMD integrada, D3D12 | Parcial: partida comandada e captura passaram; amostras de memória disponíveis. Orbit, Pair, T4.2 e reabertura ainda devem ser consolidados nesta rodada. |
| Windows, Intel ou NVIDIA física | Não disponível nesta máquina. |
| Ubuntu 26.04 em WSL 2, Vulkan por software, Wayland | Passou Orbit, Pair, sessão, SDK com jogo e T4.2 na árvore local derivada de `e909287`. |
| Ubuntu 26.04 em WSL 2, Vulkan por software, X11 | Passou Orbit, Pair, sessão, SDK com jogo e T4.2 na mesma árvore local. |
| Linux com GPU física | Não verificado; WSL e CI por software não substituem essa célula. |

Os dados locais `target/evidence/t5-nightly-memory/` foram coletados com `tools/mcp/bench.mjs` em release, dez ciclos por backend e carga, com contadores de GPU, motor e memória do sistema habilitados. Houve amostras de processo antes, nos ciclos 1 e 10 ativos, e após cada um desses ciclos. Cada ciclo recria a execução; as amostras não são uma série temporal contínua. Os contadores podem incluir driver e outros recursos carregados no processo.

Na árvore local atual, `cargo test --locked --test session -- --ignored` passou os dois testes gráficos de sessão, incluindo reinício comandado; `node tools/mcp/demo.mjs` passou a demonstração T4.2 no Windows. A demonstração usa o binário de desenvolvimento, e os relatórios de célula permanecem parciais até consolidar todos os oráculos na mesma configuração e revisão de candidata.

No Ubuntu 26.04 em WSL 2, `cargo build --locked` e `cargo test --workspace --locked` passaram em uma cópia da árvore local com alterações, perfil dev. `sh ci/display.sh wayland` e `sh ci/display.sh x11` passaram com Vulkan llvmpipe (CPU, LLVM 22.1.2); ambos exercitaram Orbit, Pair, dois testes de sessão com reinício, SDK com os pontos 191/192/reset e a demonstração T4.2. O X11 precisou de um namespace privado de montagem com tmpfs em `/tmp/.X11-unix`, pois o diretório do WSLg estava montado somente para leitura. Esses resultados não medem GPU física nem completam a matriz de pressão de memória.

As cenas de 512 e 32768 triângulos usam respectivamente 768 e 49152 bytes lógicos de malha enviada, além de 1568 bytes de uniformes reportados. Esses números não são VRAM. Nos pontos ativos, o conjunto de trabalho do processo variou de aproximadamente 406 a 603 MiB; os contadores WDDM de memória gráfica compartilhada variaram de aproximadamente 292 a 373 MiB, e os dedicados de 3 a 21 MiB. Após encerrar, as amostras WDDM compartilhadas variaram de zero a 90 MiB. Esses valores são instantâneos, não máximos garantidos e não demonstram vazamento.

A memória disponível do sistema chegou a aproximadamente 670 MiB durante a coleta e a taxa de paginação oscilou. Isso indica condições de pressão observadas, sem atribuir causa ao motor; não se deve comparar estes tempos com os ensaios sem os contadores. Os resultados de outras GPUs e ambientes permanecem pendentes.

```powershell
$dir = 'target/evidence/t5-nightly-memory'
New-Item -ItemType Directory -Force $dir | Out-Null
$env:CRYLESS_BENCH_GPU_COUNTERS = '1'
$env:CRYLESS_BENCH_GPU_ENGINES = '1'
$env:CRYLESS_BENCH_SYSTEM_MEMORY = '1'
foreach ($backend in 'vulkan','dx12') {
  foreach ($load in 'shared32','shared-max') {
    node tools/mcp/bench.mjs target/release/cryless.exe direct capture $backend $load 10 | Set-Content -Encoding utf8 "$dir/$backend-$load.json"
    if ($LASTEXITCODE -ne 0) { throw "Falha: $backend $load" }
  }
}
```
