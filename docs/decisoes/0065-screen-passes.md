# ADR 0065 — Passes de tela em cadeia

> **Estado da implementação:** Integrada.

## Contexto

`World::effect` era um só efeito, lia apenas a cor final e só mudava trocando o código.

## Decisão

- `World::effect` sai, sem compatibilidade. No lugar, `World::passes: Vec<ScreenPass>`, na ordem da lista.
- Cada passe define `fn effect(uv) -> vec3f` e lê `color`, `depth`, `place`, `normal`, `motion`, `time`, `size` e `value`.
- `before_tone` roda depois de TAA e do borrão de movimento e antes da exposição, do brilho e da curva de filme. Os demais, depois do SMAA.
- `values` leva quatro números por passe, sem recompilar. `set` e `describe` usam `passes`; o aviso segue `bad_effect`, agora com `pass`.

## Consequências

Cada passe é uma tela cheia a mais, e cadeias pedem até quatro imagens a mais. A normal sai da profundidade. O movimento é uma imagem a mais, feita só quando um passe chama `motion`: a câmera pela profundidade e, por cima, os objetos opacos que mudaram de lugar. Poses de animação, `displace`, partículas e o que é meio transparente não têm movimento próprio.
