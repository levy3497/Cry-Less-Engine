# 0020 — Clips de animação por rig

> **Estado da implementação:** Integrada. Trocas de clipe e transições em execução foram acrescentadas pelo [0038](0038-clip-transitions.md).

Decisão de 2026-12-21.

## Contrato

Um GLB com skin pode declarar de 1 a 16 clips. Cada clip oferece até 64 canais LINEAR de rotação ou translação local, com até 4096 chaves por canal e 8192 por rig. Os tempos são finitos, crescentes e limitados a uma hora. Um canal só pode escrever uma propriedade de um joint. Uma animação pode usar uma chave constante, e canais menores mantêm sua última chave. Nomes, quando presentes, devem ser únicos e ter até 64 bytes. Escala animada, outros interpoladores, alvos de morfologia e múltiplas skins são rejeitados.

`playback` seleciona clip por índice existente ou nome e um modo por entidade. O índice zero e ping-pong preservam os projetos anteriores. Há também reprodução única, repetição e pose de repouso. O relógio é o tick fixo do run. Uma rodada nova retoma a fase inicial.

## Implementação e alternativas

O decodificador continua no worker WASM. O host valida pesos, chaves, hierarquia, ligações e transformações. A hierarquia se avalia em ordem de pais, com rotação por slerp e translação por interpolação linear. As instâncias compartilham dados de clips e mantêm seleção e fase próprias. Cor e depth usam os mesmos vértices deformados. O teto de 250 mil vértices deformados na cena é separado da cota de triângulos estáticos.

Ozz-animation-rs (MPL-2.0) foi referência para separar amostragem e propagação de pose. Blade (MIT) foi referência para validar hierarquia. A ampliação do avaliador atual preserva o worker, o cache de primitivas e o lockfile. Nenhum código de terceiros foi incorporado. Mistura de clips, GPU skinning e compressão ficam para ciclos com perfil de custo.

## Verificação

A fixture Clips usa três triângulos sintéticos, um primeiro canal de rotação e outro clip com duas translações na cadeia. Os testes exercitam resolução no worker, referência inválida, transformação de pose no CPU, duas instâncias do mesmo rig e comparação de pixels em Vulkan no avanço e reset.
