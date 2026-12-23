# Seleção de bibliotecas de janela e desenho

> Registro histórico do ciclo indicado. Os comandos e limites refletem aquela revisão; consulte o [roadmap atual](../projeto/roadmap.md) para o estado da engine.

Este documento registra uma decisão de arquitetura, não a situação atual do produto. A escolha está registrada no [ADR 0002](../decisoes/0002-mvp-platform.md).

O protótipo avaliou uma biblioteca integrada de janela e desenho e a combinação de winit com wgpu. A segunda opção separa eventos e renderização, favorece a seleção de backend por plataforma e permite transformar falhas de inicialização e shader em diagnósticos estruturados. Em contrapartida, requer controle explícito de superfície, dispositivo e leitura de captura.

O [experimento winit/wgpu](prototipos/wgpu-window/README.md) é independente do runtime. Para testar a engine atual, use o [guia de desenvolvimento](../guias/desenvolvimento.md).
