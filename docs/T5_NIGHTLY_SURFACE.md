# T5N-04 · Experimento de cópia da superfície

A configuração padrão mantém o segundo passe. Para experimentar, defina `CRYLESS_CAPTURE_MODE` antes de iniciar o processo.

| Valor | Comportamento |
| --- | --- |
| direct | Solicita COPY_SRC e copia a superfície antes da apresentação, quando suportado |
| surface-second | Solicita COPY_SRC quando suportado e força o segundo passe |
| ausente ou outro | Mantém o caminho padrão |

Sem suporte anunciado a COPY_SRC, ambos os modos voltam ao segundo passe. A configuração da superfície é feita na criação do renderizador. Os formatos, a conversão PPM, o prazo e a publicação permanecem os mesmos.

Com `CRYLESS_STAGE_PROFILE=1`, os registros incluem `capture_mode` nas capturas concluídas e `surface_copy_src` para a configuração efetiva. O campo `passes` conta os passes percorridos. A bancada deve verificar imagens e medir os três modos no mesmo ambiente antes de qualquer decisão de adoção.

## Rodada exploratória no Windows

Binário release SHA-256 `43250a78ef3fa6c19ffef82b5124c3cc0091655d11748261b618153b1f2b5857`, origem `e909287` com alterações locais. Em Vulkan e D3D12 na GPU integrada disponível, Orbit, Pair e os seis PPMs da partida (início, contato, passagem, 191, 192 e reset) foram idênticos byte a byte entre os três modos. O SDK passou em cada combinação. Em capturas Orbit com perfil habilitado, os registros apontam cópia direta e um passe nos dois backends. Os artefatos locais estão em `target/evidence/t5-surface-check/` e `target/evidence/t5-surface-game-<backend>-<modo>/`.

Foram medidas, também de forma exploratória, cinco séries por modo e backend, com cinco ciclos de sessão reiniciada e uma captura em cada ciclo, carga de 512 triângulos. A ordem foi alternada: padrão, superfície com segundo passe, direta; depois direta, superfície com segundo passe, padrão. Cada valor abaixo é `100 × (mediana do modo / mediana do padrão − 1)` para cada conjunto. Valores negativos indicam menor latência da chamada naquela série.

| Backend | Segundo passe com COPY_SRC (%) | Cópia direta (%) |
| --- | --- | --- |
| Vulkan | −2,7; +4,3; −9,0; −8,3; +26,7 | −3,8; −2,8; −22,1; +0,8; −10,9 |
| D3D12 | −12,2; +6,7; +6,7; +4,9; +3,8 | −22,6; −14,4; −0,9; −6,7; −4,3 |

Os dados estão em `target/evidence/t5-surface-exploratory/`. Foram gerados por `node tools/mcp/bench.mjs target/release/cryless.exe direct capture <backend> shared32 5`, com `CRYLESS_CAPTURE_MODE` ausente, `surface-second` ou `direct`, respectivamente, em processos sequenciais. O perfil estava desligado nessa rodada; a capacidade e o modo efetivo foram confirmados separadamente nas capturas Orbit, não em cada amostra da bancada.

### Carga de 32768 triângulos

A mesma sequência exploratória, cinco conjuntos de três séries com cinco ciclos, foi repetida para `shared-max`, com o mesmo binário release identificado acima. Diferenças entre medianas em relação ao padrão, por conjunto:

| Backend | Segundo passe com COPY_SRC (%) | Cópia direta (%) |
| --- | --- | --- |
| Vulkan | −15,2; −0,6; −18,9; −2,2; −10,4 | −22,6; −7,1; −15,9; −20,1; −3,7 |
| D3D12 | +15,7; +17,1; −5,3; +11,0; −6,6 | −17,5; −35,4; −22,6; −8,0; +25,2 |

Os dados estão em `target/evidence/t5-surface-high/`; o comando é o mesmo da rodada anterior, substituindo `shared32` por `shared-max`. O perfil ficou desligado e o modo efetivo foi verificado em testes separados, não em cada amostra. Os JSONs não registram hash, perfil ou modo: a associação depende dos nomes dos arquivos e do registro da execução. A diferença positiva de D3D12 no último conjunto mostra a variação entre execuções. O Astra recalculou os percentuais e verificou que o hash do binário presente após a coleta coincide com o acima.

Os resultados são inconclusivos: faltam limite de regressão previamente validado, quadro comum, formatos e cenários adicionais. A auditoria independente do Astra não encontrou bloqueio para o A/B exploratório e confirmou a ordem da cópia e a equivalência dos PPMs registrados; ela apontou lacunas na identificação do modo efetivo, tratadas nos coletores para futuras rodadas. A coleta tem amostra pequena e não isola o tempo GPU. O caminho padrão continua sendo o segundo passe; T5N-04 permanece aberta.
