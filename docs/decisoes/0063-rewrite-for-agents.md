# ADR 0063 — Jogo em Rust, programado por agentes

> **Estado da implementação:** Primeira fatia da reescrita; direção escolhida pelo mantenedor em 2026-12-23.

- Substitui, à medida que as fatias chegarem, o [ADR 0024](0024-project-package.md), o [ADR 0049](0049-game-logic.md) e os demais contratos de cena em JSON.

## Contexto

Quem programa o jogo é um agente; não há desenvolvedor humano. As regras em JSON cresceram até virar uma linguagem sem compilador e sem erros úteis.

## Decisão

- O jogo é um programa Rust que usa a engine como biblioteca. Não há JSON de cena, script nem editor.
- A ferramenta `cle` fica de pé como servidor MCP. Compila o jogo, roda-o como processo filho e, depois de uma mudança, recompila e repete a entrada gravada. Erro de compilação mantém o jogo anterior.
- O julgamento de um teste fica fora do jogo.
- O código Rust da engine antiga é portado quando serve, sem os módulos de cena em JSON.
- Bibliotecas prontas antes de código próprio; nenhuma que exija o Bevy.
- O código novo nasce ao lado do antigo, em `crates/`. O antigo sai quando uma fatia o substituir. `cle` passa a se chamar `cryless` quando o binário antigo sair.

## Dependências novas

| Crate | Papel | Licença | Custo de substituir |
| --- | --- | --- | --- |
| `hecs` | entidades e componentes, sem agenda nem framework | MIT ou Apache-2.0 | baixo: fica atrás de `World` |
| `rmcp` | protocolo MCP; substitui a ponte em Node | Apache-2.0 | baixo: só em `crates/tool` |
| `gltf` | lê modelos GLB e suas texturas (via `image`) | MIT ou Apache-2.0 | baixo: só em `model.rs` |
| `font8x8` | letras do texto na tela, já usada pela engine antiga | MIT | baixo: só em `text.rs` |
| `postcard` | grava o estado salvo em bytes, a partir do `serde` | MIT ou Apache-2.0 | baixo: só em `save.rs`; trocar invalida os arquivos salvos |
| `crc32fast` | acusa arquivo salvo danificado; já vinha com `png` | MIT ou Apache-2.0 | baixo: só em `save.rs` |
| `rand_chacha` | gerador do sorteio, com estado que pode ser salvo | MIT ou Apache-2.0 | baixo: só em `random.rs`; trocar muda as sequências |
| `rand` | faixas, chance e escolha sobre o gerador, sem os recursos padrão | MIT ou Apache-2.0 | junto com `rand_chacha` |
| `tokio` | exigido por `rmcp` | MIT | junto com `rmcp` |

Todas são mantidas e rodam em Windows e Linux. Só `rmcp` e `tokio` ficam fora do executável do jogo.

## Alternativas consideradas

- Construir sobre o Bevy: recusado pelo mantenedor.
- WASM ou script por jogo: mais uma fronteira e menos verificação do compilador.
- Manter o JSON só como mapa: recusado; o agente escreve Rust.

## Limites conhecidos

- O render desenha caixas, esferas e modelos GLB embutidos no executável, com um sol e sombra numa área fixa em volta do alvo da câmera. Há texto na tela, com a fonte embutida de 8x8; ainda não há áudio nem menus na engine nova.
- Os modelos usam só a cor e a textura base. A pose é calculada na CPU; a troca gradual mistura dois clipes; não há morph targets.
- A física usa o `rapier3d` fixado no [ADR 0017](0017-entity-colliders.md). Os colisores saem de `Shape` e `Pos` com `Solid`, `Body`, `Walker` ou `Sensor`.
- A repetição é a mesma entre execuções do mesmo binário; entre sistemas diferentes ainda não foi comparada.
- Só componentes registrados aparecem na consulta.
- `describe` diz em texto o que a câmera vê e ignora oclusão: um objeto atrás de outro conta como visível.
- A repetição da ferramenta refaz a entrada desde o início; ela não parte de um jogo salvo.
- O jogo salvo guarda os objetos com seus componentes registrados, o próximo id, o passo, a câmera e o sorteio. A física é refeita: um `Body` volta parado, sem a velocidade que tinha. Os modelos ficam pela ordem de carga.
- Um arquivo salvo danificado, grande demais, de outro jogo ou de outra versão é recusado com erro e nunca é sobrescrito. Não há migração: mudar um componente invalida os arquivos salvos, e a troca de dois campos do mesmo tipo não é percebida.
- Com a ferramenta e nos testes, os jogos salvos ficam só em memória.
- Toda mudança compila. O tempo do ciclo com a engine completa não está provado.

## Reavaliar

Se, com física e render, uma mudança de uma linha demorar demais para o ciclo do agente.
