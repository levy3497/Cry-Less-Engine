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
| `rerecast` | gera o chão andável a partir dos sólidos, com o método do Recast | MIT ou Apache-2.0 | baixo: só em `navigation.rs` |
| `kira` | mistura e toca os sons, lê WAV e OGG (via `cpal` e `symphonia`) | MIT ou Apache-2.0; `symphonia` e `triple_buffer` são MPL-2.0 | baixo: só em `audio.rs` |
| `tokio` | exigido por `rmcp` | MIT | junto com `rmcp` |

Todas são mantidas e rodam em Windows e Linux. Só `hecs`, `gltf`, `font8x8`, `rerecast` e `kira` entram no executável do jogo.

## Alternativas consideradas

- Construir sobre o Bevy: recusado pelo mantenedor.
- `polyanya` para achar o caminho: recusado depois de testado em centenas de mapas aleatórios. Algumas rotas saíam da malha e ida e volta davam comprimentos diferentes; traz cerca de 20 pacotes e a integração pronta só aceita uma versão antiga do `rerecast`. A busca exata pelas quinas visíveis, escrita em `navigation.rs`, passou nos mesmos mapas.
- A* entre polígonos com funil: recusado; o caminho nem sempre é o mais curto, e quem refaz a rota a cada passo às vezes ficava indo e voltando.
- WASM ou script por jogo: mais uma fronteira e menos verificação do compilador.
- Manter o JSON só como mapa: recusado; o agente escreve Rust.

## Limites conhecidos

- O render desenha caixas, esferas e modelos GLB embutidos no executável, com um sol e sombra numa área fixa em volta do alvo da câmera. Há texto na tela, com a fonte embutida de 8x8; ainda não há menus na engine nova.
- O jogo só registra os sons no `World`; quem toca é a janela. Sem janela, `describe` lista o que toca e os últimos que acabaram. A distância até a câmera reduz o volume pela metade em 10 m, valor fixo. Cada som é decodificado inteiro ao carregar, então música longa custa memória e tempo de início. Mais de 128 sons ao mesmo tempo: os mais novos não são ouvidos.
- Os modelos usam só a cor e a textura base. A pose é calculada na CPU; a troca gradual mistura dois clipes; não há morph targets.
- A física usa o `rapier3d` fixado no [ADR 0017](0017-entity-colliders.md). Os colisores saem de `Shape` e `Pos` com `Solid`, `Body`, `Walker` ou `Sensor`.
- A repetição é a mesma entre execuções do mesmo binário; entre sistemas diferentes ainda não foi comparada.
- O chão andável é refeito inteiro quando um `Solid` muda: um sólido que se move sempre custa uma malha por passo. O perfil `dev` da raiz otimiza o `rerecast`; um jogo em workspace próprio precisa repetir essa linha, ou a malha demora muito mais. Num mundo com mais de cerca de 340 raios do agente de lado, as células crescem e passagens estreitas fecham.
- O `rerecast` é novo e mantido quase só por uma pessoa. Ele entra em pânico num mundo menor que uma célula, caso barrado antes de chamá-lo; qualquer outro pânico ou erro vira "sem caminho", com aviso no terminal. Nenhum tipo dele aparece na API, então pode ser trocado sem mexer nos jogos.
- `Follow` contorna só `Solid`; não desvia de corpos nem de outros personagens.
- Só componentes registrados aparecem na consulta.
- `describe` diz em texto o que a câmera vê e ignora oclusão: um objeto atrás de outro conta como visível.
- A repetição refaz a entrada desde o início; não há ponto de salvamento.
- Janela e ferramenta `input` alimentam o mesmo código de teclas e mouse. Movimento, roda e `just_pressed` valem um passo. Prender o cursor e a tela cheia de verdade só existem com janela; sem ela, a consulta mostra só o que foi pedido.
- Toda mudança compila. O tempo do ciclo com a engine completa não está provado.

## Reavaliar

Se, com física e render, uma mudança de uma linha demorar demais para o ciclo do agente.
