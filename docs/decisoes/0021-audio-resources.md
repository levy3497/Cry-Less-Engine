# 0021 — Cues com áudio do catálogo

> **Estado da implementação:** Integrada. O som de passo foi generalizado no [0035](0035-walk-step-cue.md).

Decisão de 2026-12-21.

O manifesto associa o nome de um cue a um ativo PCM WAV mono com volume opcional. O catálogo valida caminhos, arquivo estável, versão e tamanho antes de decodificar no worker WASM. O host relê e valida os limites da saída. Reutilizações do mesmo ativo compartilham as amostras. Sem catálogo de cues, jogos anteriores conservam o pulso de ação sintetizado.

A abertura do dispositivo ocorre na thread de áudio apenas depois de um cue em uma execução gráfica. A apresentação usa o tick para consumir o cue uma vez. O mixer lê amostras pré-decodificadas e um comando atômico em cada callback, com uma voz que toca o cue mais recente. Cues anteriores podem ser substituídos antes de tocar sob carga. A fila lógica preserva todos os eventos retidos independentemente dessa política. Pausa, reset e parada silenciam e liberam o stream. Sem dispositivo, a operação de jogo continua.

Kira e Rodio oferecem mixers mais completos. Para um único canal de efeitos já compatível com a saída CPAL, o recorte preserva as dependências. Uma fila SPSC como rtrb torna-se pertinente se o contrato passar a exigir múltiplas vozes ou reprodução de cada efeito enfileirado. Este recorte não introduz áudio espacial.

A prova offline verifica dois sinais distintos, silêncio, deduplicação e falha sem dispositivo. A prova de sessão carrega os recursos no worker, testa áudio inválido, enumera cues, impede publicar uma cena com cue desconhecido e verifica os eventos sem janela.
