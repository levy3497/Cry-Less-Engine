# Validação da partida

A cena é uma entrada do esquema atual. O [roteiro JSON](roteiro-de-referencia.json) descreve expectativas futuras. Verificar separadamente o resultado da simulação, a apresentação pela janela e o transporte MCP.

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
| SDK em Wayland e X11 | Sequência, captura e reinício, com compositor, backend, hardware ou informação de virtualização |
| Regressões da engine | Suite Rust, testes MCP, Orbit e demonstração T4.2 continuam passando |

Imagens servem para identificar jogador, barreira, meta e feedback. Igualdade de partida é conferida por posição, passo e estado. Um hash PPM idêntico entre máquinas não é critério.

## Verificado no planejamento

- O binário local foi usado em modo de inspeção para ler os três objetos e a câmera do JSON, sem abrir janela.
- Um oráculo aritmético isolado em unidades de 1/16 confirmou o roteiro de 192 passos, os dois valores limiares da passagem e o reset. O oráculo verifica a especificação e não substitui os testes do futuro runtime.
- Auditoria de código e contratos com GPT‑6.3 Astra. Nenhum caso de partida completa foi executado nesta etapa.
