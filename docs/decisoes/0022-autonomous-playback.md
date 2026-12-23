# 0022 — Reproducao autonoma

> **Estado da implementação:** Integrada. O [0026](0026-timeline-camera.md) acrescentou timeline/câmera interpolada e o [0046](0046-scene-change.md) acrescentou troca de cena; os limites abaixo são os da primeira fatia.

Estado original: Proposta, 2026-12-22. Complementa 0018 e 0020.

## Decisao

`cryless game auto --project DIR [--headless | --backend vulkan|dx12]` abre o projeto, inicia a cena de startup no mesmo caminho de `run.start` comandado e deixa o relogio fixo de 60Hz ser o unico cliente. A execucao termina quando o programa atinge outcome, hoje por `program.duration`, e o processo retorna um resultado JSON. Nao ha schema novo nem comando de sessao novo.

Cena de startup sem `program.duration` e recusada, para a execucao nao ficar sem fim. Sem physics, o programa avanca ticks sem aplicar acao e sem publicar InputAction. Com physics, a direcao e neutra. Recupera-se no maximo o mesmo numero de ticks atrasados do modo com teclado. O tempo continua com a janela oculta, para a execucao sempre terminar.

## Alternativas consideradas

Um cliente externo que envie `game.action` por stdin nao muda o runtime, mas depende de um processo a mais e de ritmo controlado por fora. Um `control` novo em `run.start` manteria a sessao esperando comandos e ainda exigiria um deles para comecar.

## Limites

Nao ha timeline, roteiro de acoes ou deslocamento do ator por dados. O movimento da prova vem dos clipes. `--headless` nao espera o relogio e nao valida imagem.
