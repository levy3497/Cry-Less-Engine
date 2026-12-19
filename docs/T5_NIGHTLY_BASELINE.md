# T5N-01 · Linha de base local parcial

Revisão `e9092870322afe05054f136583249957aaadcfcb`. Hash Git de Cargo.lock `fcd71104281f7f7d359fdb40e6d44ef882add46a`. Windows, GPU integrada, resolução 768 × 512. O coletor valida o backend efetivo. Perfil release com dependências bloqueadas.

```powershell
cargo build --release --locked
$dir = 'target/evidence/t5-nightly'
New-Item -ItemType Directory -Force $dir | Out-Null
python tools/t5/closeout.py target/release/cryless.exe --backend vulkan dx12 --pairs 5 | Set-Content "$dir/closeout.jsonl"
foreach ($backend in 'vulkan','dx12') {
  foreach ($rep in 1,2) {
    foreach ($load in 'shared32','shared-max') {
      node tools/mcp/bench.mjs target/release/cryless.exe direct capture $backend $load 10 | Set-Content "$dir/$backend-$rep-$load.json"
      if ($LASTEXITCODE -ne 0) { throw "Falha na coleta $backend $rep $load" }
    }
  }
}
python tools/t5/nightly-summary.py
```

Dados locais em `target/evidence/t5-nightly/`. As coletas foram iniciadas sequencialmente; não há registro independente de outros processos ativos, e não se pode excluir sobreposição de testes com o closeout inicial. As cargas têm 32 instâncias e 512 ou 32.768 triângulos por passe. A tabela apresenta milissegundos de chamadas de captura, com dez ciclos por série. P95 usa o elemento de ordem teto(0,95 × n), que para dez amostras é o máximo.

| Backend | Triângulos | Série | Mediana | P95 | Desvio padrão |
| --- | ---: | ---: | ---: | ---: | ---: |
| Vulkan | 512 | 1 | 55,0 | 72,7 | 13,5 |
| Vulkan | 512 | 2 | 53,4 | 86,8 | 13,5 |
| Vulkan | 32768 | 1 | 113,8 | 156,9 | 19,0 |
| Vulkan | 32768 | 2 | 138,6 | 250,1 | 55,0 |
| D3D12 | 512 | 1 | 61,1 | 76,3 | 13,2 |
| D3D12 | 512 | 2 | 58,0 | 71,3 | 6,3 |
| D3D12 | 32768 | 1 | 102,0 | 133,6 | 13,7 |
| D3D12 | 32768 | 2 | 96,9 | 121,0 | 18,3 |

O resumo inclui também duração do ciclo, início e parada, mínimo, máximo e dispersão. A bancada reinicia a cena a cada ciclo. Não mede quadros contínuos, captura isolada versus repetida na mesma execução, tempos de GPU ou aquisição separadamente. O closeout compara processos de 30 quadros com e sem captura final, cinco pares por backend, incluindo inicialização e publicação. Verifica igualdade das imagens nesse ensaio, mas guarda apenas agregados. A partida comandada em release passou em ambos os backends, com evidências locais em `target/evidence/nightly-vulkan` e `target/evidence/nightly-dx12`; os demais oráculos permanecem pendentes.

As duas séries A/A fornecem apenas uma diferença entre medianas por condição, insuficiente para estabelecer um limite de regressão. Antes de comparar variantes, repetir pares A/A, alternando a ordem, e registrar a dispersão das diferenças para definir limites por métrica. O ruído observado, especialmente em Vulkan com carga alta, exige replicação. Não há limite validado para captura, quadro comum ou cadência. T5N-01 permanece parcial.

## Pares adicionais A/A

Após a correção local do prazo de captura, foram coletados cinco pares por condição, com cinco ciclos por série e o mesmo executável release nos lados A e B. A ordem alternou AB/BA. SHA-256 do executável: `8a178c8713bae51abe24e3aa2259de91f83d8dc4304116f7e8b58017c73d51ab`; o código parte de `e909287` com alterações locais, incluindo a correção de prazo. As 200 observações brutas estão em `target/evidence/t5-nightly-aa/`.

Cada diferença abaixo é `100 × (mediana B / mediana A − 1)` da latência de `run.capture`. Cada ciclo reinicia a execução. São cinco diferenças por condição, não uma estimativa confiável de P95 nem um limite validado; seus máximos descrevem apenas esta amostra.

| Backend | Triângulos | Diferenças pareadas (%) |
| --- | ---: | --- |
| Vulkan | 512 | −7,5; +1,6; −13,9; −5,9; +20,6 |
| Vulkan | 32768 | −18,0; +6,5; +2,5; +18,8; +0,8 |
| D3D12 | 512 | +9,6; −7,2; +16,3; +15,6; +10,7 |
| D3D12 | 32768 | −13,3; −2,7; +9,6; −5,4; +1,0 |

Reprodução: para cada backend `vulkan`, `dx12` e carga `shared32`, `shared-max`, executar cinco pares de `node tools/mcp/bench.mjs target/release/cryless.exe direct capture <backend> <carga> 5`, alternando a ordem dos rótulos A/B e salvando cada JSON como `<backend>-<carga>-<par>-<a|b>.json` no diretório acima. Executar `python tools/t5/aa-summary.py` para validar e resumir os arquivos. Estes resultados não medem a cadência de apresentação nem isolam tempo de GPU.

## Cadência contínua sem captura

Uma execução por condição, com o mesmo executável dos pares A/A, aqueceu por três segundos e registrou 21 consultas do contador de quadros, produzindo 20 janelas de aproximadamente um segundo. A média por janela divide o intervalo entre pontos médios das consultas pelo avanço do contador. A tabela está em milissegundos por quadro e o P95 é das **médias das janelas**, não dos quadros individuais.

O script foi posteriormente ajustado para exigir pelo menos três segundos e 120 quadros; portanto os comandos abaixo reproduzem o método corrigido, não exatamente essa rodada exploratória. Os arquivos antigos não registram hash nem a variável de perfil: sua identificação depende do registro da coleta.

| Backend | Triângulos | Quadros nas janelas | Mediana | P95 das janelas | Desvio amostral |
| --- | ---: | ---: | ---: | ---: | ---: |
| Vulkan | 512 | 1219 | 16,69 | 16,76 | 0,04 |
| Vulkan | 32768 | 1030 | 19,80 | 21,28 | 1,09 |
| D3D12 | 512 | 1217 | 16,68 | 16,78 | 0,06 |
| D3D12 | 32768 | 1154 | 16,97 | 22,25 | 1,92 |

A latência máxima de consulta foi 21,69 ms. Os contadores indicam apresentações solicitadas pelo motor, sem demonstrar tempo de GPU nem apresentação física. Uma execução por condição não permite estabelecer limite de regressão ou comparar desempenho entre backends. Dados brutos e latências estão em `target/evidence/t5-nightly-cadence/`.

```powershell
$dir = 'target/evidence/t5-nightly-cadence'
New-Item -ItemType Directory -Force $dir | Out-Null
foreach ($backend in 'vulkan','dx12') {
  foreach ($load in 'shared32','shared-max') {
    node tools/t5/cadence.mjs target/release/cryless.exe $backend $load | Set-Content -Encoding utf8 "$dir/$backend-$load.json"
    if ($LASTEXITCODE -ne 0) { throw "Falha de cadência: $backend $load" }
  }
}
python tools/t5/cadence-summary.py
```

## Captura isolada e repetida na mesma execução

Após as 20 janelas de cadência e sem parar a execução, foi medida uma primeira captura e depois 20 capturas consecutivas. Cada arquivo foi validado pelo tamanho PPM. Uma única primeira captura por condição não permite calcular sua dispersão. A tabela mostra milissegundos; para as repetidas o P95 é a 19ª das 20 observações ordenadas.

Na coleta Vulkan de 32768 triângulos, o primeiro ponto de medição seguiu apenas 102 quadros de aquecimento, abaixo dos 120 do protocolo A/B; as capturas ocorreram depois de mais 20 janelas.

| Backend | Triângulos | Primeira | Mediana repetidas | P95 repetidas | Desvio repetidas |
| --- | ---: | ---: | ---: | ---: | ---: |
| Vulkan | 512 | 57,3 | 33,0 | 35,4 | 5,0 |
| Vulkan | 32768 | 74,1 | 67,3 | 119,3 | 24,1 |
| D3D12 | 512 | 61,9 | 32,8 | 34,6 | 3,1 |
| D3D12 | 32768 | 150,4 | 58,4 | 65,9 | 4,8 |

O executável tem SHA-256 `e2bc5f2ba86808f046567af4bfa48e76517ff43959d734bc3f3975f6b3d429cb` e inclui instrumentação experimental desligada, além da correção local de prazo. Dados brutos estão em `target/evidence/t5-nightly-continuous-capture/`. Não se deve compará-los diretamente com as séries de sessões reiniciadas, que usam outro binário e procedimento.

Reproduzir para cada backend e carga com `node tools/t5/cadence.mjs target/release/cryless.exe <backend> <carga> capture`, salvando stdout em arquivo JSON distinto. O modo usa o mesmo aquecimento e amostragem contínua descritos acima, depois executa 21 capturas.
