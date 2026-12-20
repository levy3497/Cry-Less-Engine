# Validação da partida

A [cena](cena-de-referencia.json) fornece a geometria da partida. O [roteiro JSON](roteiro-de-referencia.json) é a entrada do replay local e o oráculo dos testes SDK.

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

| Rota | Evidência a guardar |
| --- | --- |
| Replay local sem janela e sem Node | Entrada, estado estruturado nos pontos de controle e comando executado. Verificar o mesmo roteiro duas vezes |
| Teclado no Windows | Capturas ou clipe curto de contato, passagem, vitória e reset, junto ao estado consultado quando disponível |
| SDK no Windows | Resultado da sequência e captura em Vulkan e D3D12, com backend, IDs da execução e da rodada |
| SDK em Wayland e X11 | Sequência, captura e reinício, com compositor, backend e tipo de ambiente |
| Regressões da engine | Suite Rust, testes MCP, Orbit e demonstração T4.2 continuam passando |

Imagens servem para identificar jogador, barreira, meta e feedback. Igualdade de partida é conferida por posição, passo e estado. Um hash PPM idêntico entre máquinas não é critério.

## Verificado no planejamento

- O binário local foi usado em modo de inspeção para ler os três objetos e a câmera do JSON, sem abrir janela.
- Um oráculo aritmético isolado em unidades de 1/16 confirmou o roteiro de 192 passos, os dois valores limiares da passagem e o reset. O oráculo verifica a especificação e não substitui os testes do futuro runtime.
- Auditoria de código e contratos com GPT‑6.3 Astra. Nenhum caso de partida completa foi executado nesta etapa.

## Execução

As rotas explícitas produziram a sequência de passos `0, 48, 96, 152, 191, 192, 0`. A vitória ocorreu em XZ `[0.5, -2.5]`. O reset mudou a rodada de 1 para 2 e restaurou XZ `[0, 3]`. A posição e o passo permaneceram iguais durante as consultas e capturas em modo comandado.

| Critério | Evidência reproduzível |
| --- | --- |
| T5-10 | `cargo test --test session stopped_edit_is_atomic_and_revision_checked` verifica falha na última operação, referência ausente, preservação integral e conflito de revisão. O teste SDK com `--live` rejeita edição durante execução e abre a cena já editada. |
| T5-11 | `node tools/mcp/test.mjs target/debug/cryless.exe` descarta a resposta de edição, consulta a revisão, rejeita reenvio e verifica retenção da malha com duas, uma e zero referências. |
| T5-12 | `cargo test game::tests` compara agendas a 30, 60 e 120 Hz simulados e verifica o teto de oito passos com preservação da fração. `cargo test --test cli game_replays_the_reference_twice_without_a_window` executa duas vezes o binário sem Node e compara todos os estados com o roteiro. |
| T5-13 | `cargo test incremental_uniforms_match_a_fresh_upload` compara os bytes incrementais e completos ao mover um objeto e alterar o alvo, com um quadro parado e restauração. O SDK captura início, contato, passagem, vitória e reset com câmera fixa. No contato, os contadores sobem uma escrita e 48 bytes de uniforme. A geometria permanece com o mesmo contador e capturas de quadros parados não acrescentam escritas. |
| T5-14 | `cargo test keyboard_opposites_aliases_release_focus_and_reset` cobre opostos, prioridade, setas e WASD simultâneos, soltura, perda de foco, repetição e R. No Windows, mensagens de tecla enviadas à janela real exercitaram W, as setas direita e cima, A e R. O ensaio registrou a vitória em [0,5, −3] e o reset com W ainda pressionado. O tempo real de teclado inclui passos neutros entre pressões. |
| T5-15 | `cargo test game::tests` verifica contato dos dois lados da barreira, bordas do pátio, tangência e passagem em X = 2,5 com bloqueio em X = 2,4375. O teste mantém a partida em jogo no 191 e confirma vitória e congelamento no 192, mesmo pedindo 120 passos no último lote. |
| T5-16 | `cargo test --test session -- --ignored` e o SDK com `--live` validam argumentos, execução, rodada e passo. O SDK descarta respostas reais de passo e reset e consulta antes do reenvio. A sessão direta também verifica lote abreviado pela vitória. |
| T5-17 | Replay local, SDK com capturas e regressões no quadro de ambientes abaixo. |

### Comandos

No PowerShell, a partir da raiz, com os [pré-requisitos do Windows](../../GETTING_STARTED.md#1-preparar-o-computador) instalados:

```powershell
cargo build --locked
cargo test --workspace --locked
cargo test --test session -- --ignored
cargo fmt --all --check
cargo clippy --workspace --all-targets --locked -- -D warnings
npm ci --prefix tools/mcp --ignore-scripts
node --test tools/mcp/exchange.test.mjs
node tools/mcp/test.mjs target/debug/cryless.exe
node tools/mcp/demo.mjs

$dir = 'target/evidence/it-was-right-there'
New-Item -ItemType Directory -Force $dir | Out-Null
& target/debug/cryless.exe game replay > "$dir/replay-1.json"
& target/debug/cryless.exe game replay > "$dir/replay-2.json"
(Get-FileHash "$dir/replay-1.json").Hash -eq (Get-FileHash "$dir/replay-2.json").Hash

$env:EXPECT_DISPLAY = 'windows'
foreach ($backend in 'vulkan', 'dx12') {
    $env:EXPECT_BACKEND = $backend
    $env:CRYLESS_GAME_EVIDENCE = "$dir/windows-$backend"
    node tools/mcp/test.mjs target/debug/cryless.exe --live
    if ($LASTEXITCODE -ne 0) { throw "Falha SDK em $backend" }
}
```

A janela de teclado é reproduzível com `cargo run --locked -- game play --backend vulkan`. Segure W até encostar, use a seta direita para alcançar o corredor, a seta para cima até alinhar com a meta e A para entrar nela. Pressione R e aguarde com a entrada anterior ainda pressionada. Feche a janela para receber o estado final em JSON. Os testes simulados cobrem a pausa e a perda de foco com controle exato da entrada e do tempo.

No Linux, após preparar as [dependências gráficas](../../DEVELOPMENT.md#integração-contínua), use `sh ci/display.sh wayland` e `sh ci/display.sh x11`. Cada script verifica Orbit e Pair, sessão com janela, SDK com a partida e demonstração T4.2. Em emulação TCG, use `CRYLESS_SDK_TEST_TIMEOUT=300` antes do comando do shell para ajustar o prazo total do teste SDK. `CRYLESS_GAME_EVIDENCE` preserva os PPMs e o `result.json` do SDK. Use um diretório diferente em cada execução.

### Ambientes

| Ambiente | Evidência desta implementação |
| --- | --- |
| Windows · Vulkan e D3D12 | A suíte Rust teve 46 testes automáticos e duas regressões gráficas executadas à parte. rustfmt, Clippy, cinco testes Node de transporte, SDK sem janela, SDK gráfico nos dois backends e demonstração T4.2 passaram. O ensaio de teclado foi feito em Vulkan. |
| Wayland · Weston 10 · Vulkan por software | Passaram Orbit, Pair, as duas regressões de sessão com janela, a partida completa pelo SDK com capturas e a demonstração T4.2. |
| X11 · Xvfb · Vulkan por software | Passaram Orbit, Pair, as duas regressões de sessão com janela e a partida completa pelo SDK com capturas e a demonstração T4.2. |

Os ensaios Linux usam Debian 12 em QEMU por emulação TCG, CPU virtual Nehalem e Mesa llvmpipe (LLVM 15.0.6, 128 bits). O binário Linux foi compilado no Windows e executado no kernel 6.1.0-59-amd64. Passaram 47 testes Rust automáticos, incluindo a ausência de display, cinco testes Node de transporte e o SDK sem janela. As duas saídas do replay local foram idênticas em cada sistema.

A primeira rodada Linux esgotou os 90 segundos do teste SDK na VM. A repetição usou 300 segundos por servidor gráfico. O prazo padrão do script para os demais ambientes continua em 90 segundos.

Na [CI hospedada do PR #3](https://github.com/levy3497/Cry-Less-Engine/actions/runs/50514583762), passaram os jobs Rust em Windows e Ubuntu e os jobs gráficos em Wayland e X11 com Vulkan por software. Na revalidação da T5, o roteiro comandado passou também em Vulkan e D3D12 no Windows. As lacunas de cobertura incluem Linux nativo com GPU física, teclado em janela Linux e teclado no backend D3D12. Os testes de temporização e foco exercitam a lógica de teclado com tempo simulado.

Os artefatos locais ficam em `target/evidence/it-was-right-there`. Os diretórios `windows-vulkan`, `windows-dx12`, `linux-qemu/wayland` e `linux-qemu/x11` contêm as capturas e o `result.json` com os IDs da execução e da rodada. `windows-keyboard` guarda as capturas e os relatórios de fechamento. `linux-qemu/matrix.log` registra o ciclo no convidado.
