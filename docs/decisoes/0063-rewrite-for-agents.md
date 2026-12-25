# ADR 0063 — Jogo em Rust, programado por agentes

> **Estado da implementação:** Integrada; direção escolhida pelo mantenedor em 2026-12-23. A engine anterior saiu do repositório e continua no [último commit que a tinha](https://github.com/levy3497/Cry-Less-Engine/tree/c6b7a188f6f1cc2894898bb3f2c9d9bbd5ca97ab).

- Substitui o [ADR 0024](0024-project-package.md), o [ADR 0049](0049-game-logic.md) e os demais contratos de cena em JSON.

## Contexto

Quem programa o jogo é um agente; não há desenvolvedor humano. As regras em JSON cresceram até virar uma linguagem sem compilador e sem erros úteis.

## Decisão

- O jogo é um programa Rust que usa a engine como biblioteca. Não há JSON de cena, script nem editor.
- A ferramenta `cle` fica de pé como servidor MCP. Compila o jogo, roda-o como processo filho e, depois de uma mudança, recompila e repete a entrada gravada. Erro de compilação mantém o jogo anterior.
- O teste de um jogo é Rust, no próprio jogo: `cryless::play` roda o roteiro duas vezes, no mesmo processo, para provar a repetição, e `cle test` chama o `cargo test`. Substitui os casos em TOML, que só repetiam teclas em tempos fixos; não há compatibilidade. "Ande até" e "mire em" são de cada jogo.
- `cle new` cria um jogo mínimo, e `cle pack` gera a pasta e o .zip do jogador com as licenças e sem caminhos do computador que compilou.
- O código Rust da engine anterior foi portado quando servia, sem os módulos de cena em JSON.
- Bibliotecas prontas antes de código próprio; nenhuma que exija o Bevy.
- O código fica em `crates/`. Falta renomear `cle` para `cryless`, nome que o binário anterior deixou livre.

## Dependências novas

| Crate | Papel | Licença | Custo de substituir |
| --- | --- | --- | --- |
| `hecs` | entidades e componentes, sem agenda nem framework | MIT ou Apache-2.0 | baixo: fica atrás de `World` |
| `rmcp` | protocolo MCP; substitui a ponte em Node | Apache-2.0 | baixo: só em `crates/tool` |
| `gltf` | lê modelos GLB e suas texturas (via `image`) | MIT ou Apache-2.0 | baixo: só em `model.rs` |
| `meshopt` | faz as versões dos modelos com menos triângulos, com o meshoptimizer | MIT ou Apache-2.0; o código C++ embutido é MIT | baixo: só em `lod.rs` |
| `rerecast` | gera o chão andável a partir dos sólidos, com o método do Recast | MIT ou Apache-2.0 | baixo: só em `navigation.rs` |
| `ciborium` | grava o estado salvo em CBOR, com nome de campo, para o arquivo antigo carregar no jogo novo | MIT ou Apache-2.0 | baixo: só em `save.rs`; trocar invalida os arquivos salvos |
| `crc32fast` | acusa arquivo salvo danificado; já vinha com `png` | MIT ou Apache-2.0 | baixo: só em `save.rs` |
| `rand_chacha` | gerador do sorteio, com estado que pode ser salvo | MIT ou Apache-2.0 | baixo: só em `random.rs`; trocar muda as sequências |
| `rand` | faixas, chance e escolha sobre o gerador, sem os recursos padrão | MIT ou Apache-2.0 | junto com `rand_chacha` |
| `kira` | mistura e toca os sons, lê WAV e OGG (via `cpal` e `symphonia`) | MIT ou Apache-2.0; `symphonia` e `triple_buffer` são MPL-2.0 | baixo: só em `audio.rs` |
| `noise-functions` | ruído do terreno gerado | MIT ou Apache-2.0 | baixo: só numa função de `terrain.rs`; trocar muda os terrenos |
| `egui` | menus: botões, campos, barras e janelas, com a fonte padrão e a árvore do AccessKit | MIT ou Apache-2.0; as fontes são OFL-1.1, UFL-1.0 e MIT | médio: os jogos usam os widgets dele direto, sem camada nossa |
| `egui-wgpu` | desenha os menus sobre a cena, com o mesmo `wgpu`, sem os recursos padrão | MIT ou Apache-2.0 | baixo: só em `render/menus.rs`; prende a versão do `wgpu` |
| `tokio` | exigido por `rmcp` | MIT | junto com `rmcp` |
| `toml` | lê o manifesto | MIT ou Apache-2.0 | baixo: só em `crates/tool` |
| `zip` | grava o pacote; usa o `flate2`, que já estava no lockfile | MIT | baixo: só em `pack.rs` |

Todas são mantidas e rodam em Windows e Linux. Só `rmcp`, `tokio`, `toml` e `zip` ficam fora do executável do jogo.

## Alternativas consideradas

- Construir sobre o Bevy: recusado pelo mantenedor.
- `polyanya` para achar o caminho: recusado depois de testado em centenas de mapas aleatórios. Algumas rotas saíam da malha e ida e volta davam comprimentos diferentes; traz cerca de 20 pacotes e a integração pronta só aceita uma versão antiga do `rerecast`. A busca exata pelas quinas visíveis, escrita em `navigation.rs`, passou nos mesmos mapas.
- A* entre polígonos com funil: recusado; o caminho nem sempre é o mais curto, e quem refaz a rota a cada passo às vezes ficava indo e voltando.
- WASM ou script por jogo: mais uma fronteira e menos verificação do compilador.
- Manter o JSON só como mapa: recusado; o agente escreve Rust.

## Limites conhecidos

- O render desenha caixas, esferas e modelos GLB embutidos no executável, com um sol, luz ambiente e fundo em `World::sky` e luzes pontuais (`Light`). Só o sol faz sombra, até 160 m do olho, ou um quarto além do alvo da câmera se ele estiver mais longe. São três mapas de 2048 por 2048, cada um para uma faixa mais distante e com menos detalhe; `describe` diz em `shadow_casters` quantos objetos cada um desenha. Há texto na tela, desenhado pelo `egui` com a fonte dele, numa passada separada da dos menus, que vale antes do primeiro passo. A câmera pode ser reta (`Camera::orthographic`). Os menus do `egui` ficam por cima de tudo, na janela e no `shot`.
- As cores são somadas como estão escritas. `Sky::linear` soma a luz como luz, o que clareia os meios-tons; é opcional porque muda a aparência de todo jogo. O filtro das texturas ainda mistura os valores escritos, e valores acima de 1 são cortados.
- `Material` dá brilho, cor que emite luz e dois padrões, xadrez e grade ou listras. Os outros padrões da engine anterior serviam a uma cena e não foram portados; não há metal nem mapa de normais. A cor que emite não ilumina os vizinhos.
- O que está fora da câmera não é desenhado, mas continua fazendo sombra se estiver até 1000 m do que a câmera vê, na direção do sol. Um modelo é medido na pose atual.
- Um modelo com menos de 200, 80 e 30 pixels na tela, medidos pela esfera em volta dele, usa versões com cada vez menos triângulos, feitas ao carregar e limitadas a cerca de um pixel de erro. A versão é a mesma na imagem e na sombra. `describe` conta em `model_triangles` os triângulos desenhados por versão; retângulos e `bounds` usam sempre o modelo inteiro. O erro é medido na pose do arquivo: uma animação que estica muito o modelo pode mostrá-lo.
- `meshopt` compila C++: no Linux o jogo precisa do `g++` para compilar e da `libstdc++` para rodar; no Windows bastam as ferramentas do Visual Studio que o Rust já pede. Do `meshopt` só se usam `VertexDataAdapter::new` e as funções `simplify*`, porque outras têm falhas de memória em aberto.
- O jogo só registra os sons no `World`; quem toca é a janela. Sem janela, `describe` lista o que toca e os últimos que acabaram. A distância até a câmera reduz o volume pela metade em 10 m, valor fixo. Cada som é decodificado inteiro ao carregar, então música longa custa memória e tempo de início. Mais de 128 sons ao mesmo tempo: os mais novos não são ouvidos.
- Os modelos usam só a cor e a textura base, com o modo de repetição, as faces de dois lados e o recorte por transparência do arquivo, que vale também na sombra; não há meia transparência. A pose é calculada na CPU; a troca gradual mistura dois clipes; não há morph targets.
- Núcleos e multidão são escolhas do jogo, desligadas de fábrica: `World::multithread`; a feature `physics-multicore`, que liga o `parallel` da Rapier (o resultado não muda com o número de núcleos, e o ADR 0017 fica superado neste ponto); e `World::light_crowd`, em que os `Walker` se afastam como círculos em pé, sem subir uns nos outros, e as varreduras veem só o resto.
- A física usa o `rapier3d` fixado no [ADR 0017](0017-entity-colliders.md). Os colisores saem de `Shape` e `Pos` com `Solid`, `Body`, `Walker` ou `Sensor`; `Terrain` já é sólido. Um `Walker` sobe degraus de até 0,3 m, e as rotas de `Follow` contam com isso.
- O terreno é um quadrado de até 256 células por lado, sem rotação nem cavernas. As alturas são sorteadas ou dadas pelo jogo em `Terrain::map`, com as cores; o mapa vai inteiro no jogo salvo e na consulta. É desenhado em blocos de 32 por 32 células, e a câmera deixa de fora os que não vê. Um bloco a mais de dois blocos de distância perde detalhe, em passos de 2, 4 e 8 células, sem transição suave; ali um objeto apoiado pode parecer flutuar ou afundar um pouco; a física continua com um colisor só. Dois terrenos vizinhos não se encaixam. O caminho passa por ele e evita ladeira acima de 40°; num terreno de centenas de metros a grade do caminho fica grossa, e um ponto no alto de um morro pode não ser achado.
- `Groups` diz quem colide com quem, em até 32 grupos, e vale também para raios; as rotas de `Follow` o ignoram e contornam todo `Solid`. `World::contacts` dá quem começou a tocar um objeto no último passo e com que impulso. Não aparece na consulta, e o golpe de um `Solid` movido pelo jogo conta a velocidade dele. Personagens se bloqueiam sem se empurrar, e um em cima do outro não é levado junto. Ao carregar um jogo salvo, o que já se tocava conta como novo.
- A repetição é a mesma entre execuções do mesmo binário; entre sistemas diferentes ainda não foi comparada.
- O chão andável é feito em ladrilhos de 64 células, e só os que estão em volta de um `Solid` ou `Terrain` que mudou são refeitos. O `rerecast` corta cada ladrilho; `navigation.rs` liga as bordas onde se sobrepõem na mesma altura. Num mundo com mais de cerca de 340 raios de lado, um sólido que aumenta ou diminui o tamanho do mundo ainda refaz tudo, e um ladrilho com terreno gera de novo todos os triângulos desse terreno. O perfil `dev` da raiz otimiza o `rerecast`; um jogo em workspace próprio precisa repetir essa linha, ou a malha demora muito mais. Num mundo com mais de cerca de 340 raios do agente de lado, as células crescem e passagens estreitas fecham.
- O `rerecast` é novo e mantido quase só por uma pessoa. Ele entra em pânico num mundo menor que uma célula, caso barrado antes de chamá-lo; qualquer outro pânico ou erro deixa só aquele ladrilho sem chão, com aviso no terminal. Nenhum tipo dele aparece na API, então pode ser trocado sem mexer nos jogos.
- `Follow` contorna só `Solid`; não desvia de corpos nem de outros personagens. Ele guarda a rota, que faz parte do jogo salvo, e só procura outra quando o objetivo muda mais de um décimo da distância que falta, o chão muda ou o personagem sai dela; por garantia, também a cada 30 passos. Um atalho que se abre longe da rota, ou um personagem levado só para cima ou para baixo, pode levar esse meio segundo para ser notado.
- Só componentes e globais registrados aparecem na consulta. Mudanças só são seguidas nos tipos pedidos com `Game::watch` e valem um passo; `set` conta mesmo com valor igual. Não há aviso imediato nem observadores, e um global não tem mudança.
- O pacote é feito para o sistema em que `cle pack` roda; não há compilação cruzada nem assinatura.
- `describe` diz em texto o que a câmera vê e ignora oclusão: um objeto atrás de outro conta como visível. Também diz as luzes e quantos objetos e blocos de terreno foram desenhados e cortados, com os blocos e triângulos de cada nível de detalhe. Mede o terreno pelas caixas dos blocos, então o retângulo dele pode ser um pouco maior que o desenho.
- `step` conta as batidas, as entradas e saídas de `Sensor` e o que o jogo disser com `World::tell`, só dos passos daquele pedido e no máximo os 64 mais novos. O objeto que some dentro de um sensor também conta como saída.
- A repetição da ferramenta refaz a entrada desde o início; ela não parte de um jogo salvo.
- O jogo salvo guarda os objetos com seus componentes registrados, os globais, as mudanças pendentes, o próximo id, o passo, a câmera, o céu e o sorteio. A física é refeita: um `Body` volta parado, sem a velocidade que tinha. Os modelos e os sons ficam pela ordem de carga.
- Ao carregar, as teclas e o cursor ficam como o jogador está. Os sons que tocavam param; as músicas em repetição do jogo salvo voltam do começo, com o mesmo `Voice`. Um som sem repetição não volta.
- A pausa, o volume geral e a tela cheia são do jogador, não da partida: o jogo salvo não os guarda, carregar não os muda e eles voltam ao padrão quando o jogo é aberto de novo.
- `World::pause` para física, rotas, animação e sons, e o passo continua contando. Um som iniciado na pausa só toca depois dela, então um menu de pausa fica sem som.
- Esc não fecha mais o jogo: é uma tecla comum, que também solta o cursor. Um jogo feito antes disso precisa chamar `World::quit` para sair pelo teclado. O fechamento em si só existe com janela; a CI o prova no Linux com `examples/window.rs`, mas a tecla Esc e a tela cheia na janela não têm teste automático.
- Um arquivo salvo danificado, grande demais, de outro jogo ou de outra versão é recusado com erro e nunca é sobrescrito. Não há migração: mudar um componente invalida os arquivos salvos, e a troca de dois campos do mesmo tipo não é percebida.
- Com a ferramenta e nos testes, os jogos salvos ficam só em memória.
- Janela e ferramenta `input` alimentam o mesmo código de teclas e mouse. Movimento, roda e `just_pressed` valem um passo. Prender o cursor e a tela cheia de verdade só existem com janela; sem ela, a consulta mostra só o que foi pedido.
- O `egui` roda uma passada por passo fixo, também num jogo sem menus. A tela dele tem sempre 540 pontos de altura. O estado dele não é salvo: o foco e a rolagem ficam como estão ao carregar. Não há área de transferência nem IME.
- O menu é medido na proporção da janela, ou de 960x540 sem ela. Um `shot` de outra proporção mostra o mesmo menu na escala da altura, sem refazer a disposição.
- `cle pack` junta os textos de licença ao lado das fontes de cada dependência. O aviso que uma dependência deixa fora do pacote dela entra na tabela `MISSING` de `pack.rs`.
- Toda mudança compila. O tempo do ciclo com a engine completa não está provado.

## Reavaliar

Se, com física e render, uma mudança de uma linha demorar demais para o ciclo do agente.
