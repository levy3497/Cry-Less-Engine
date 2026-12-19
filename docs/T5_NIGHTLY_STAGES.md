# T5N-02 · Instrumentação CPU experimental

Ative com `CRYLESS_STAGE_PROFILE=1` antes de iniciar o processo. Qualquer valor presente ativa a coleta. Sem a variável, a saída pública permanece igual. A saída opt-in usa JSON por linha em stderr, separado do protocolo em stdout.

Cada registro identifica `run`, `frame` após apresentação e `passes` efetivamente percorridos. `stages_ns` contém intervalos consecutivos de relógio monotônico na CPU, em nanossegundos.

| Estágio | Intervalo medido |
| --- | --- |
| acquire | Verificação inicial e aquisição da superfície |
| prepare | Criação do encoder, recursos de captura, upload e gravação dos passes e cópia |
| submit | Finalização do encoder e envio à fila |
| present | Chamada de apresentação |
| readback_wait | Verificação após apresentação, mapeamento e espera pela leitura |
| convert | Conversão dos pixels mapeados para PPM |
| publish | Escrita e publicação do arquivo |

Os três últimos estágios só aparecem em capturas concluídas. Falhas e tentativas sem superfície não produzem registros. Os intervalos incluem custos de instrumentação e chamadas de driver. O tempo de envio CPU não representa duração GPU. `timestamp_supported` informa a capacidade anunciada pelo adaptador, enquanto `gpu_timestamps` permanece null. Não foram habilitadas consultas GPU.

Uma fila limitada entrega registros a um worker compartilhado no processo. O renderizador não espera por stderr. `dropped_before` conta falhas de enfileiramento anteriores ao registro entregue. Falhas de escrita, encerramento e registros finais pendentes podem causar perdas sem contador final. Verifique a continuidade por execução e trate coletas incompletas como inválidas. Drene stderr continuamente.

## Ensaio local

`cargo build --release --locked`

`node tools/t5/stages.mjs target/release/cryless.exe vulkan`

`node tools/t5/stages.mjs target/release/cryless.exe dx12`

O ensaio alterna processos com e sem instrumentação, executa duas sessões de renderização por processo e captura em ambas. Verifica identificação, primeiro e último quadro, continuidade, captura, etapas, capacidade e encerramento normal. Registra hash SHA-256 do binário e lockfile, revisão, estado da árvore e backend efetivo. Evidências locais em target/evidence/t5-stages-vulkan.json e target/evidence/t5-stages-dx12.json.

| Backend | Quadros sem instrumentação | Quadros com instrumentação | Janela aproximada |
| --- | --- | --- | --- |
| Vulkan | 91, 91 | 91, 91 | 1,52 s |
| D3D12 | 90, 90 | 91, 91 | 1,50–1,52 s |

O custo observado é limitado pela cadência de apresentação e pela amostra pequena. Não permite estimar sobrecarga de CPU com precisão. Nenhum descarte de fila foi observado nos registros recebidos. T5N-02 permanece aberto para timestamps GPU e medição de interferência com cargas e repetições suficientes.

## Repetição com a variante de superfície

O coletor foi repetido em Vulkan e D3D12 com o binário SHA-256 `43250a78ef3fa6c19ffef82b5124c3cc0091655d11748261b618153b1f2b5857`, com o modo padrão e com `CRYLESS_CAPTURE_MODE=direct`. Os quatro ensaios passaram, cada um com dois processos instrumentados e duas execuções por processo. Em ambos os backends, o modo direto foi efetivamente usado, com um passe; o padrão usou segundo passe. O coletor conferiu os quadros de captura e parada, continuidade e ausência de descartes declarados. Os resultados estão em `target/evidence/t5-stages-current/`. As janelas curtas não estabelecem interferência ou benefício de desempenho.
