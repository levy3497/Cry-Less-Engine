# Plataformas

## Alvos

O [ADR 0002](../decisoes/0002-mvp-platform.md) define Windows e Linux com Vulkan, além de D3D12 no Windows. Validar Wayland nativo e X11 separadamente no Linux. Em sessão mista, conferir se a conexão efetiva é Wayland.

A [CI](../../.github/workflows/ci.yml) verifica build e testes em Windows e Linux. A cobertura gráfica em Linux usa software e não equivale a certificar GPUs físicas.

## Requisitos de portabilidade

- Isolar chamadas específicas de sistema operacional atrás de interfaces de plataforma.
- Documentar recursos gráficos e de hardware necessários.
- Manter configuração e jogos salvos independentes do sistema sempre que possível.
- Validar build e execução em ambos os alvos antes de declarar suporte.
- Distinguir suporte ao ambiente de desenvolvimento do suporte ao runtime distribuído.

A janela do jogo não liga a validação da placa, também na compilação de desenvolvimento; `WGPU_VALIDATION=1` liga. O desenho sem janela (`shot`, testes) continua validando.

## Pendências

- Versões mínimas de Windows e toolchain.
- Distribuições e bibliotecas de sistema Linux.
- Versões de drivers e recuperação de falhas de backend.
- Distribuição em ambientes independentes e validação física do pacote que `cle pack` gera.

## Falhas no jogo publicado

Na compilação de entrega, o primeiro erro ou pânico fica em `crash-<executável>.log`, na pasta de dados (`CryLessEngine` em `%LOCALAPPDATA%` no Windows, `cryless` em `$XDG_DATA_HOME` ou `~/.local/share` no Linux; `CRYLESS_DATA_DIR` troca). No Windows sem console, uma janela também o mostra. Sob `CLE_AGENT` e na compilação de desenvolvimento, nada muda.

A placa é pedida com os limites padrão do `wgpu`, ou com os dela quando são menores, e na janela se prefere a de alto desempenho. Textura maior do que a placa aceita entra reduzida.
