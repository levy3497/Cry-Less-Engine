# 0029 — Texto na tela

> **Estado da implementação:** Integrada. O texto pode usar progresso salvo ([0036](0036-saved-progress.md)) e contadores ([0044](0044-counters-and-conditions.md)).

Estado original: Proposta, 2026-12-22. Complementa 0018 e 0026.

## Contexto

Um projeto nao tinha como mostrar instrucao, aviso ou resultado dentro do quadro. So o titulo da janela mudava, e a captura e o pacote nao o levam.

## Decisao

`program.texts` e uma lista de linhas com posicao, tamanho, cor e condicoes (`from`, `until`, `signal`, `outcome`). O contrato esta em [cenas](https://github.com/levy3497/Cry-Less-Engine/blob/c6b7a188f6f1cc2894898bb3f2c9d9bbd5ca97ab/docs/referencia/cenas.md#texto-na-tela).

- O texto e desenhado no mesmo passe da cena, por cima dela. Janela, captura, offscreen e pacote compartilham o caminho.
- A fonte e a 8x8 do crate `font8x8` 0.3.1 (MIT, dados de dominio publico, sem dependencias), embutida no binario. Cobre ASCII e Latin-1. As minusculas acentuadas do portugues sao compostas em `src/text.rs`, porque o crate as desenha com tracos retos.
- Uma linha sem `outcome` some quando a rodada termina. Isso separa as telas de jogo, vitoria e derrota sem um campo de estado.
- Caractere sem glifo e linha longa demais sao recusados na abertura, com o campo.

## Compatibilidade

Campo opcional e omitido quando vazio: cenas existentes nao mudam e os pixels sem texto tambem nao. Versoes anteriores recusam uma cena que o use. Surge o codigo de erro `invalid_text`.

## Alternativas consideradas

- Renderizar TTF com `fontdue` ou `ab_glyph`: melhor tipografia, mas pede escolher, licenciar e distribuir um arquivo de fonte, alem de rasterizar e manter um atlas. Vale quando um projeto precisar de fonte propria.
- Desenhar uma fonte propria: trabalho manual sem ganho sobre `font8x8`.
- Titulo da janela: nao aparece em tela cheia nem em captura.

## Limites

Uma linha por item, sem quebra automatica, alinhamento, fundo, imagem ou fonte do projeto. O `font8x8` nao recebe versoes novas; a troca fica restrita a `src/text.rs`.
