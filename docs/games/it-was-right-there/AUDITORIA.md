# Auditoria do plano

Análise do GPT‑6.3 Astra e conferência local dos contratos da Cry Less Engine. Os achados são lacunas e riscos de integração para a partida proposta. Esta tabela registra o estado anterior à implementação. Os resultados posteriores estão na [validação](VALIDACAO.md#execução).

| Prioridade | Evidência ou limite atual | Risco para o jogo | Critério para fechar |
| --- | --- | --- | --- |
| P1 · Tempo e controle | Orbit prepara a posição da câmera pelo índice do quadro. Os eventos de janela atuais servem à execução gráfica | Velocidade dependente da cadência, entrada residual após pausa ou perda de foco | Testar teclado, cancelamento de opostos, foco, atraso longo, pausa e cadências de 30, 60 e 120 Hz com a mesma sequência por passo |
| P1 · Atualização gráfica | O renderer observa alterações da câmera e inicializa os objetos no primeiro upload | A simulação avança e o cubo continua parado na imagem ou a geometria estática é reenviada a cada passo | Mover o jogador com câmera fixa. Comparar transformação consultada, pixels e contadores de upload |
| P1 · Colisão | O piso em Y = −1 resolve oclusão visual. A engine ainda não aplica colisão de jogo | Atravessar a barreira, prender-se no canto ou vencer antes da contenção | Exercitar lados e cantos, contato tangencial, passagem limiar, saturação de movimento e vitória com a base inteira |
| P1 · Comandos e reconexão | MCP opera execução, cena, diagnóstico e captura. Há revisionamento da cena e IDs de execução, sem ID de rodada e passo esperado | Repetição de um passo ou reset após timeout, comando antigo aplicado à rodada errada | Simular resposta perdida; consultar antes de reenviar; rejeitar passo, rodada e execução antigos sem progresso |
| P1 · Execução sem janela | `run.start` abre janela. A inspeção sem GPU lê a cena sem executar regras | Demonstrar só inspeção estática como se fosse uma partida | Ter uma rota de replay com resultado estruturado, compartilhando a simulação com as outras rotas |
| P2 · Marcadores | O cubo padrão usa painel compartilhado. Cor por objeto ainda precisa de suporte | Meta pouco legível e vitória observável só por captura ou log | Verificar área verde e contorno ou marca, feedback de fim e campo de vitória estruturado |
| P2 · Plataforma | Esta árvore já tem evidência anterior de Vulkan, D3D12, Wayland e X11 para cenas da T5 | Reutilizar evidência antiga como validação da partida | Executar T5-17 especificamente para o jogo. Identificar hardware, compositor e se Linux foi virtualizado |

## Limites do contrato de cena

`project.open` abre o manifesto. Em sessão, `scene.create` recebe `state` e as operações em lote pertencem à rota CLI existente. Por isso o cenário de referência traz todos os objetos em `state`. Regras de partida e comandos futuros ficam fora desse envelope até a engine oferecer contrato próprio. A cena usa três cubos e uma câmera oblíqua dentro dos limites atuais.

## Auditoria da implementação

O GPT‑6.3 Astra revisou o ponto de controle T5-10 a T5-16. A revisão encontrou dois casos de teclado. A simulação local agora aguarda uma nova direção após reset ou retorno de foco, sem avançar o contador. O fechamento da janela sincroniza o objeto com a simulação antes de devolver o relatório.

## Escolhas revisadas

O Astra identificou a necessidade de coordenadas exatas, proteção contra replay obsoleto e teste próprio de Linux. O mapa final tem passagem única em +X, de modo que o teste de desvio e seu resultado sejam inequívocos. A primeira versão usa movimento de um eixo por passo para reduzir ambiguidade em cantos. Um modo de movimento diagonal pode ser avaliado depois com testes próprios de normalização e deslizamento.
